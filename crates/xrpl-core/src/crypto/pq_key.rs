//! Post-quantum keys published once in the ledger and then named by a short
//! reference, as XRPLF's `xrplf/quantum` branch of `xrpld` defines them
//! (commit `683bd971f0`, `include/xrpl/protocol/PQPublicKey.h` and
//! `src/libxrpl/protocol/PQPublicKey.cpp`). Needs the `pq` feature.
//!
//! An ML-DSA-44 public key is 1312 bytes, and a signature 2420. A
//! transaction may name its key by a 21-byte **account reference** instead,
//! once the key sits in a `PQPublicKey` ledger entry (published by a
//! `PQKeySet` transaction; see [`transaction::pq_key_set`](crate::transaction::pq_key_set)):
//! 1,291 bytes fewer on the wire and in every ledger that stores it. The
//! three byte forms (`PQPublicKey.h:16-63`):
//!
//! | Form | Bytes | Layout | Where |
//! |---|---|---|---|
//! | key form | [`KEY_FORM_LEN`] (1314) | `F0` ‖ type ‖ key | only in `PQKeySet.PQPublicKey` |
//! | account reference | [`ACCOUNT_REFERENCE_LEN`] (21) | `F1` ‖ key id | any `SigningPubKey`: the transaction's, a `Signers` entry's, `CounterpartySignature`'s, `SponsorSignature`'s, a `BatchSigner`'s and its `Signers`' |
//! | validator reference | [`VALIDATOR_REFERENCE_LEN`] (33) | `F2` ‖ key hash | a proposal's `nodepubkey`, a validation's `SigningPubKey` (never a transaction) |
//!
//! - The type byte is [`ML_DSA_44`] (`0x02`, `ParameterSet::MlDsa44`). `0x01`
//!   belongs to UOV and is never reused; this crate knows no other type.
//! - The **key id** is RIPEMD-160(SHA-256(the 1312-byte key)), without the
//!   `F0 02` prefix (`calcKeyID`, `PQPublicKey.cpp:66-75`): the account ID of
//!   an account whose master key is that key. Such an account signs by
//!   reference with no key change.
//! - The **key hash** is SHA-512Half of the 1314-byte key form
//!   (`makeValidatorReference`, `PQPublicKey.cpp:98-107`).
//! - A Falcon-512 key (the `falcon` feature) has none of these forms: no
//!   branch gives it a type byte (`xrplf/falcon` has no references at all;
//!   AlphaNet's only type is UOV's), so it always travels in full, 897 bytes.
//!   [`key_form`], [`key_id`], [`validator_reference`] and
//!   [`AccountReference::new`] refuse it.
//!
//! # Signing by reference
//!
//! [`AccountReference`] wraps an ML-DSA-44 [`SigningKey`] so that its public
//! key is the 21-byte reference: pass it to any signing function of the
//! crate ([`sign_transaction`](super::sign_transaction),
//! [`sign_for_multisigning`](super::sign_for_multisigning), the `Batch`,
//! counterparty and sponsor signing functions) and `SigningPubKey` is the
//! reference, while the signature is the key's own. A 1312-byte key stays
//! valid everywhere it was (`xrpld` accepts both forms while `Quantum` is
//! enabled, `STTx.cpp:461-490`); a reference is an option, never required.
//!
//! What `xrpld` does with a reference (`STTx.cpp:461-490`,
//! `Transactor.cpp:989-1020`, `PQPublicKey.cpp:50-64`):
//!
//! - It is a signing key only while `Quantum` is enabled; before, it is
//!   refused unverified.
//! - It names the account of its key id, which must be the transaction's
//!   `Account` (master key) or its regular key, or a signer-list entry, by the
//!   ordinary rules.
//! - The key comes from the `PQPublicKey` entry at
//!   [`keylet::pq_public_key`](crate::hashes::keylet::pq_public_key)(key id),
//!   read from the **open** ledger for `sign`, `submit` and relayed
//!   transactions. The entry must hold type 2 and 1312 bytes whose key id is
//!   the reference's (the ledger is not trusted).
//! - With no entry, the signature is not checked: a relayed transaction is
//!   neither applied nor relayed, and one that reaches a ledger gets
//!   `terNO_PQ_KEY` (−80). A signature that fails is `tefBAD_SIGNATURE`.
//! - The key form is never a `SigningPubKey` (`temBAD_SIGNATURE`), and
//!   neither is a validator reference (it names no account).
//!
//! The entry is keyed by the key id, not by its owner, so any account may
//! sign with a reference to an entry another account published, and only
//! its owner may delete it. An account should publish its own key: once the
//! owner deletes an entry, every account that signs with that reference gets
//! `terNO_PQ_KEY` until someone publishes the key again.
//!
//! ```
//! use xrpl_core::crypto::pq_key::{self, AccountReference};
//! use xrpl_core::crypto::{sign_transaction, KeyType, Keypair, Seed};
//!
//! let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Dilithium))?;
//! // The key id is the account's own ID, so it signs by reference as it is.
//! assert_eq!(pq_key::key_id(keys.public_key())?, *keys.account_id().as_bytes());
//! let by_reference = AccountReference::new(keys.clone())?;
//! let tx = serde_json::json!({"TransactionType": "AccountSet",
//!     "Account": keys.classic_address(), "Fee": "10", "Sequence": 1});
//! let signed = sign_transaction(&tx, &by_reference)?;
//! let key = hex::decode(signed["SigningPubKey"].as_str().unwrap_or_default())?;
//! assert_eq!(key.len(), 21);
//! assert_eq!(key[0], 0xF1);
//! assert_eq!(key[1..], *keys.account_id().as_bytes());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use super::dilithium::PUBLIC_KEY_LEN;
use super::signing::{public_key_to_account_id, sha512_half};
use super::SigningKey;
use crate::CoreError;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// The first byte of a key form (`kKeyFormPrefix`, `PQPublicKey.h:35`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::KEY_FORM_PREFIX, 0xF0);
/// ```
pub const KEY_FORM_PREFIX: u8 = 0xF0;

/// The first byte of an account reference (`kAccountReferencePrefix`,
/// `PQPublicKey.h:40`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::ACCOUNT_REFERENCE_PREFIX, 0xF1);
/// ```
pub const ACCOUNT_REFERENCE_PREFIX: u8 = 0xF1;

/// The first byte of a validator reference (`kValidatorReferencePrefix`,
/// `PQPublicKey.h:45`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::VALIDATOR_REFERENCE_PREFIX, 0xF2);
/// ```
pub const VALIDATOR_REFERENCE_PREFIX: u8 = 0xF2;

/// The type byte of ML-DSA-44 in a key form and in a `PQPublicKey` entry's
/// `PQPublicKeyType` (`ParameterSet::MlDsa44`, `PQPublicKey.h:51-53`). Type
/// values are never reused; `0x01` belongs to UOV.
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::ML_DSA_44, 0x02);
/// ```
pub const ML_DSA_44: u8 = 0x02;

/// The length of an ML-DSA-44 key form: `F0`, the type byte and the
/// 1312-byte key. Its length prefix in a transaction is `C5 61`.
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::KEY_FORM_LEN, 1314);
/// ```
pub const KEY_FORM_LEN: usize = 2 + PUBLIC_KEY_LEN;

/// The length of an account reference: `F1` and the 20-byte key id
/// (`kAccountReferenceBytes`, `PQPublicKey.h:58`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::ACCOUNT_REFERENCE_LEN, 21);
/// ```
pub const ACCOUNT_REFERENCE_LEN: usize = 21;

/// The length of a validator reference: `F2` and the 32-byte key hash
/// (`kValidatorReferenceBytes`, `PQPublicKey.h:63`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::pq_key::VALIDATOR_REFERENCE_LEN, 33);
/// ```
pub const VALIDATOR_REFERENCE_LEN: usize = 33;

/// The amendment that lets ML-DSA-44 keys sign, and with them `PQKeySet` and
/// account references (`pq::isEnabled`, `PQPublicKey.cpp:17-21`). Its ID
/// ([`amendment_id`](crate::hashes::amendment_id)) is what a ledger's
/// `Amendments` entry lists once it is enabled.
///
/// ```
/// use xrpl_core::crypto::pq_key::QUANTUM;
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id(QUANTUM).to_string(),
///     "8BDE7A46A94C208C968B694659D99F89D5552A1F89F1879B7315AF2ADB3F390B");
/// ```
pub const QUANTUM: &str = "Quantum";

/// The amendment of `SetManifest` and the `Manifest` ledger entry
/// (`features.macro:19` at `683bd971f0`; `DefaultNo`).
///
/// ```
/// use xrpl_core::crypto::pq_key::ON_CHAIN_MANIFESTS;
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id(ON_CHAIN_MANIFESTS).to_string(),
///     "68348F3451254D4AB206603B962241ADCFC1B22E945B59B5474F5DFBE3A5DE7C");
/// ```
pub const ON_CHAIN_MANIFESTS: &str = "OnChainManifests";

/// The 1314-byte key form of an ML-DSA-44 public key: `F0 02` ‖ the key
/// (`makeKeyForm`, `PQPublicKey.cpp:77-86`). Only a `PQKeySet`'s
/// `PQPublicKey` field carries it.
///
/// ```
/// use xrpl_core::crypto::pq_key;
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Dilithium))?;
/// let form = pq_key::key_form(keys.public_key())?;
/// assert_eq!(form.len(), 1314);
/// assert_eq!(form[..2], [0xF0, 0x02]);
/// assert_eq!(pq_key::key_form_public_key(&form), Some(keys.public_key()));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `public_key` is 1312 bytes.
pub fn key_form(public_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    let public_key = ml_dsa_44_key(public_key)?;
    let mut form = Vec::with_capacity(KEY_FORM_LEN);
    form.push(KEY_FORM_PREFIX);
    form.push(ML_DSA_44);
    form.extend_from_slice(public_key);
    Ok(form)
}

/// The 1312-byte public key of a well-formed key form: `F0`, the type byte
/// `02` and exactly 1312 bytes after them (`keyFormParameterSet` and
/// `rawKey`, `PQPublicKey.cpp:23-30`, `PQPublicKey.h:193-197`); `None` for
/// anything else (another prefix, type `01` or any other, another length,
/// or a bare key).
///
/// ```
/// use xrpl_core::crypto::pq_key::key_form_public_key;
///
/// let mut form = vec![0xF0, 0x02];
/// form.extend([9u8; 1312]);
/// assert_eq!(key_form_public_key(&form), Some(&[9u8; 1312][..]));
/// form[1] = 0x01; // UOV's type: not ML-DSA-44
/// assert_eq!(key_form_public_key(&form), None);
/// assert_eq!(key_form_public_key(&[9u8; 1312]), None); // a bare key is not a key form
/// ```
#[must_use]
pub fn key_form_public_key(key_form: &[u8]) -> Option<&[u8]> {
    match key_form {
        [KEY_FORM_PREFIX, ML_DSA_44, key @ ..] if key.len() == PUBLIC_KEY_LEN => Some(key),
        _ => None,
    }
}

/// The key id of an ML-DSA-44 public key: RIPEMD-160(SHA-256(the 1312
/// bytes)), without the key form's prefix (`calcKeyID`,
/// `PQPublicKey.cpp:66-75`). It is the account ID of an account whose master
/// key is that key, and the `PQPublicKey` entry of the key is keyed by it
/// ([`keylet::pq_public_key`](crate::hashes::keylet::pq_public_key)).
///
/// ```
/// use xrpl_core::crypto::pq_key;
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Dilithium))?;
/// assert_eq!(pq_key::key_id(keys.public_key())?, *keys.account_id().as_bytes());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `public_key` is 1312 bytes.
pub fn key_id(public_key: &[u8]) -> Result<[u8; 20], CoreError> {
    Ok(public_key_to_account_id(ml_dsa_44_key(public_key)?))
}

/// The 21-byte account reference to the key whose key id is `key_id`:
/// `F1` ‖ key id (`makeAccountReference`, `PQPublicKey.cpp:88-96`).
///
/// ```
/// use xrpl_core::crypto::pq_key::{account_reference, account_reference_key_id};
///
/// let reference = account_reference(&[0xAB; 20]);
/// assert_eq!(reference[0], 0xF1);
/// assert_eq!(account_reference_key_id(&reference), Some([0xAB; 20]));
/// ```
#[must_use]
pub fn account_reference(key_id: &[u8; 20]) -> [u8; ACCOUNT_REFERENCE_LEN] {
    let mut reference = [ACCOUNT_REFERENCE_PREFIX; ACCOUNT_REFERENCE_LEN];
    if let Some(rest) = reference.get_mut(1..) {
        rest.copy_from_slice(key_id);
    }
    reference
}

/// The key id an account reference carries: `Some` for exactly 21 bytes
/// starting `F1` (`isAccountReference` and `accountReferenceKeyID`,
/// `PQPublicKey.cpp:32-48`), `None` for anything else.
///
/// ```
/// use xrpl_core::crypto::pq_key::account_reference_key_id;
///
/// let mut reference = [0xF1; 21];
/// reference[1..].copy_from_slice(&[7; 20]);
/// assert_eq!(account_reference_key_id(&reference), Some([7; 20]));
/// assert_eq!(account_reference_key_id(&reference[..20]), None); // short
/// reference[0] = 0xF2;
/// assert_eq!(account_reference_key_id(&reference), None); // another prefix
/// ```
#[must_use]
pub fn account_reference_key_id(reference: &[u8]) -> Option<[u8; 20]> {
    match reference {
        [ACCOUNT_REFERENCE_PREFIX, id @ ..] => id.try_into().ok(),
        _ => None,
    }
}

/// The 33-byte validator reference to an ML-DSA-44 key: `F2` ‖
/// SHA-512Half(its 1314-byte key form) (`makeValidatorReference`,
/// `PQPublicKey.cpp:98-107`). A validator writes it in place of its signing
/// key in proposals and validations once its manifest is on the ledger
/// (`OnChainManifests.cpp:61-87`); a transaction never carries one.
///
/// ```
/// use xrpl_core::crypto::{pq_key, sha512_half};
///
/// let key = [5u8; 1312];
/// let reference = pq_key::validator_reference(&key)?;
/// assert_eq!(reference[0], 0xF2);
/// assert_eq!(reference[1..], sha512_half(&pq_key::key_form(&key)?));
/// assert!(pq_key::is_validator_reference(&reference));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `public_key` is 1312 bytes.
pub fn validator_reference(public_key: &[u8]) -> Result<[u8; VALIDATOR_REFERENCE_LEN], CoreError> {
    let hash = sha512_half(&key_form(public_key)?);
    let mut reference = [VALIDATOR_REFERENCE_PREFIX; VALIDATOR_REFERENCE_LEN];
    if let Some(rest) = reference.get_mut(1..) {
        rest.copy_from_slice(&hash);
    }
    Ok(reference)
}

/// Whether `bytes` is a validator reference: exactly 33 bytes starting `F2`
/// (`isValidatorReference`, `PQPublicKey.cpp:38-42`).
///
/// ```
/// use xrpl_core::crypto::pq_key::is_validator_reference;
///
/// assert!(is_validator_reference(&[0xF2; 33]));
/// assert!(!is_validator_reference(&[0xF1; 33]));
/// assert!(!is_validator_reference(&[0xF2; 21]));
/// ```
#[must_use]
pub fn is_validator_reference(bytes: &[u8]) -> bool {
    bytes.len() == VALIDATOR_REFERENCE_LEN && bytes.first() == Some(&VALIDATOR_REFERENCE_PREFIX)
}

/// The account a transaction's signing key names, as `xrpld` reads it while
/// `Quantum` is enabled (`signingKeyAccountID`, `PQPublicKey.cpp:56-64`):
/// the key id of an account reference, or the account ID of a key the
/// ledger takes (33 bytes starting `ED`, `02` or `03`, or 1312 bytes; with
/// the `falcon` feature, also 897 bytes starting `09`, as AlphaNet's
/// `signingKeyAccountID` takes any key its `publicKeyType` knows). Any
/// other bytes, a key form and a validator reference among them, name no
/// account.
///
/// ```
/// use xrpl_core::crypto::pq_key::{account_reference, signing_key_account_id};
/// use xrpl_core::crypto::signing::public_key_to_account_id;
///
/// assert_eq!(signing_key_account_id(&account_reference(&[3; 20])), Some([3; 20]));
/// let ed25519 = hex::decode("ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A")?;
/// assert_eq!(signing_key_account_id(&ed25519), Some(public_key_to_account_id(&ed25519)));
/// assert_eq!(signing_key_account_id(&[0xF2; 33]), None); // a validator reference
/// # Ok::<(), hex::FromHexError>(())
/// ```
#[must_use]
pub fn signing_key_account_id(signing_key: &[u8]) -> Option<[u8; 20]> {
    if let Some(id) = account_reference_key_id(signing_key) {
        return Some(id);
    }
    match signing_key {
        [0xED | 0x02 | 0x03, ..] if signing_key.len() == 33 => {
            Some(public_key_to_account_id(signing_key))
        }
        _ if signing_key.len() == PUBLIC_KEY_LEN => Some(public_key_to_account_id(signing_key)),
        #[cfg(feature = "falcon")]
        _ if super::falcon::is_public_key(signing_key) => {
            Some(public_key_to_account_id(signing_key))
        }
        _ => None,
    }
}

/// What a `PQPublicKey` ledger entry holds for its key: the type byte
/// (`PQPublicKeyType`, 2 for ML-DSA-44) and the key bytes (`PQPublicKeyData`,
/// the raw 1312 bytes; `ledger_entries.macro:671-678`). The entry sits at
/// [`keylet::pq_public_key`](crate::hashes::keylet::pq_public_key)(key id).
///
/// ```
/// use xrpl_core::crypto::pq_key::{key_id, PqPublicKeyEntry};
///
/// let key = vec![4u8; 1312];
/// let entry = PqPublicKeyEntry::ml_dsa_44(key.clone());
/// assert_eq!(entry.key_for(&key_id(&key)?), Some(&key[..]));
/// // Another key id does not name this key.
/// assert_eq!(entry.key_for(&[0; 20]), None);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PqPublicKeyEntry {
    /// `PQPublicKeyType`: the key's type byte ([`ML_DSA_44`]).
    pub key_type: u8,
    /// `PQPublicKeyData`: the key's bytes, without the key form's prefix.
    pub key: Vec<u8>,
}

impl PqPublicKeyEntry {
    /// The entry of an ML-DSA-44 key (type [`ML_DSA_44`]).
    #[must_use]
    pub fn ml_dsa_44(key: Vec<u8>) -> Self {
        Self {
            key_type: ML_DSA_44,
            key,
        }
    }

    /// The entry from `xrpld`'s JSON of a `PQPublicKey` ledger entry (the
    /// `node` of `ledger_entry`): its `PQPublicKeyType` and `PQPublicKeyData`.
    ///
    /// ```
    /// use xrpl_core::crypto::pq_key::PqPublicKeyEntry;
    ///
    /// let node = serde_json::json!({"LedgerEntryType": "PQPublicKey", "PQPublicKeyType": 2,
    ///     "PQPublicKeyData": "AB".repeat(1312), "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh"});
    /// let entry = PqPublicKeyEntry::from_json(&node)?;
    /// assert_eq!((entry.key_type, entry.key.len()), (2, 1312));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] for a node that is not a `PQPublicKey`
    /// entry or lacks either field; [`CoreError::InvalidHex`] for key bytes
    /// that are not hex.
    #[cfg(feature = "std")]
    pub fn from_json(node: &serde_json::Value) -> Result<Self, CoreError> {
        let invalid = |m: &str| CoreError::ValidationError(format!("PQPublicKey entry: {m}"));
        if node.get("LedgerEntryType").and_then(serde_json::Value::as_str) != Some("PQPublicKey")
        {
            return Err(invalid("LedgerEntryType is not PQPublicKey"));
        }
        let key_type = node
            .get("PQPublicKeyType")
            .and_then(serde_json::Value::as_u64)
            .and_then(|t| u8::try_from(t).ok())
            .ok_or_else(|| invalid("no PQPublicKeyType that fits a byte"))?;
        let data = node
            .get("PQPublicKeyData")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| invalid("no PQPublicKeyData"))?;
        let key = hex::decode(data).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
        Ok(Self { key_type, key })
    }

    /// The key, if this entry is the one `key_id` names: type
    /// [`ML_DSA_44`], 1312 bytes, and a key whose [`key_id`] is `key_id`
    /// (`STTx.cpp:484-488`). `xrpld` checks this because whoever answered
    /// the lookup is not trusted; a signature by reference to an entry that
    /// fails it is invalid.
    #[must_use]
    pub fn key_for(&self, key_id: &[u8; 20]) -> Option<&[u8]> {
        (self.key_type == ML_DSA_44
            && self.key.len() == PUBLIC_KEY_LEN
            && public_key_to_account_id(&self.key) == *key_id)
            .then_some(self.key.as_slice())
    }
}

/// Where a signature by account reference finds its key: the `PQPublicKey`
/// entry for a key id, as `xrpld` reads it from the open ledger at ingress
/// (`STTx::PqKeyLookup`, `PeerImp.cpp:3196`). Implemented for closures
/// (`Fn(&[u8; 20]) -> Option<PqPublicKeyEntry>`, for instance one that asks
/// a server with `ledger_entry`) and for [`PqKeys`], a set of keys you hold.
///
/// ```
/// use xrpl_core::crypto::pq_key::{PqKeyLookup, PqPublicKeyEntry};
///
/// let none = |_: &[u8; 20]| -> Option<PqPublicKeyEntry> { None };
/// assert!(none.pq_public_key(&[0; 20]).is_none());
/// ```
pub trait PqKeyLookup {
    /// The `PQPublicKey` entry at the key id `key_id`, if there is one.
    fn pq_public_key(&self, key_id: &[u8; 20]) -> Option<PqPublicKeyEntry>;
}

impl<F: Fn(&[u8; 20]) -> Option<PqPublicKeyEntry>> PqKeyLookup for F {
    fn pq_public_key(&self, key_id: &[u8; 20]) -> Option<PqPublicKeyEntry> {
        self(key_id)
    }
}

/// ML-DSA-44 keys you hold, as a [`PqKeyLookup`]: each answers for its own
/// key id, as its `PQPublicKey` entry would.
///
/// ```
/// use xrpl_core::crypto::pq_key::{key_id, PqKeyLookup, PqKeys};
///
/// let key = vec![6u8; 1312];
/// let keys = PqKeys::new([key.clone()]);
/// assert_eq!(keys.pq_public_key(&key_id(&key)?).map(|e| e.key), Some(key));
/// assert!(keys.pq_public_key(&[0; 20]).is_none());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct PqKeys {
    keys: Vec<([u8; 20], Vec<u8>)>,
}

impl PqKeys {
    /// The 1312-byte keys in `keys`; a key of another length is left out.
    pub fn new(keys: impl IntoIterator<Item = Vec<u8>>) -> Self {
        Self {
            keys: keys
                .into_iter()
                .filter_map(|key| Some((key_id(&key).ok()?, key)))
                .collect(),
        }
    }
}

impl PqKeyLookup for PqKeys {
    fn pq_public_key(&self, key_id: &[u8; 20]) -> Option<PqPublicKeyEntry> {
        self.keys
            .iter()
            .find(|(id, _)| id == key_id)
            .map(|(_, key)| PqPublicKeyEntry::ml_dsa_44(key.clone()))
    }
}

/// `public_key` if it is 1312 bytes (an ML-DSA-44 key).
fn ml_dsa_44_key(public_key: &[u8]) -> Result<&[u8], CoreError> {
    if public_key.len() == PUBLIC_KEY_LEN {
        Ok(public_key)
    } else {
        Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        })
    }
}

/// An ML-DSA-44 [`SigningKey`] that signs **by reference**: its
/// [`public_key`](SigningKey::public_key) is the 21-byte account reference
/// `F1` ‖ key id, which every signing function of the crate writes as the
/// `SigningPubKey`; its signatures are the wrapped key's own, and
/// [`verifying_key`](SigningKey::verifying_key) is the wrapped key's 1312
/// bytes. See the [module documentation](self) for the rules.
///
/// The key must be published first, in a `PQPublicKey` entry
/// ([`transaction::pq_key_set`](crate::transaction::pq_key_set)); until then
/// `xrpld` refuses a transaction signed with its reference (`terNO_PQ_KEY`),
/// except the `PQKeySet` that publishes the key, which may sign by reference
/// to the key it carries (proof (a)).
///
/// A remote key (an [`AsyncSigningKey`](super::AsyncSigningKey)) signs by
/// reference the same way: its `public_key` is the reference and its
/// `verifying_key` the 1312-byte key.
///
/// ```
/// use xrpl_core::crypto::pq_key::AccountReference;
/// use xrpl_core::crypto::{sign_for_multisigning, KeyType, Keypair, Seed, SigningKey};
///
/// let signer = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Dilithium))?;
/// let by_reference = AccountReference::new(signer.clone())?;
/// assert_eq!(by_reference.public_key().len(), 21);
/// assert_eq!(by_reference.verifying_key(), signer.public_key());
/// // As one of a transaction's multi-signers.
/// let tx = serde_json::json!({"TransactionType": "AccountSet",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "20", "Sequence": 1,
///     "SigningPubKey": ""});
/// let entry = sign_for_multisigning(&tx, &signer.classic_address(), &by_reference)?;
/// assert_eq!(entry.signing_pub_key, hex::encode_upper(by_reference.reference()));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone)]
pub struct AccountReference<K> {
    key: K,
    reference: [u8; ACCOUNT_REFERENCE_LEN],
}

impl<K: SigningKey> AccountReference<K> {
    /// `key`, signing by the reference to its own public key.
    ///
    /// ```
    /// use xrpl_core::crypto::pq_key::AccountReference;
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Dilithium))?;
    /// assert_eq!(AccountReference::new(keys.clone())?.key_id(), *keys.account_id().as_bytes());
    /// // Only an ML-DSA-44 key has a reference.
    /// let ed25519 = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Ed25519))?;
    /// assert!(AccountReference::new(ed25519).is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidKeyLength`] unless `key`'s public key is 1312
    /// bytes (ML-DSA-44).
    pub fn new(key: K) -> Result<Self, CoreError> {
        let id = key_id(key.public_key())?;
        Ok(Self {
            key,
            reference: account_reference(&id),
        })
    }

    /// The 21-byte reference: `F1` ‖ [`key_id`](Self::key_id).
    #[must_use]
    pub fn reference(&self) -> &[u8; ACCOUNT_REFERENCE_LEN] {
        &self.reference
    }

    /// The key id: the account ID of the wrapped key.
    #[must_use]
    pub fn key_id(&self) -> [u8; 20] {
        account_reference_key_id(&self.reference).unwrap_or_default()
    }

    /// The wrapped key.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// The wrapped key, unwrapped.
    pub fn into_key(self) -> K {
        self.key
    }
}

impl<K: SigningKey> SigningKey for AccountReference<K> {
    fn public_key(&self) -> &[u8] {
        &self.reference
    }

    fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.key.sign_signing_data(data)
    }

    fn verifying_key(&self) -> &[u8] {
        self.key.public_key()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_round_trips_its_key_id() {
        for id in [[0u8; 20], [0xFF; 20], [0x5A; 20]] {
            assert_eq!(account_reference_key_id(&account_reference(&id)), Some(id));
        }
        assert_eq!(account_reference_key_id(&[]), None);
        assert_eq!(account_reference_key_id(&[0xF1]), None);
        assert_eq!(account_reference_key_id(&[0xF1; 22]), None);
    }

    #[test]
    fn keys_of_the_wrong_length_have_no_form_id_or_reference() {
        for bad in [&[0u8; 1311][..], &[0u8; 1313], &[0u8; 33], &[]] {
            assert!(key_form(bad).is_err());
            assert!(key_id(bad).is_err());
            assert!(validator_reference(bad).is_err());
        }
    }
}
