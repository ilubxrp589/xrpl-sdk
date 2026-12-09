//! The post-quantum transactions of XRPLF's `xrpld` branches, typed. They
//! are not in `rippled` 3.5.0's definitions, which `formats.rs` is generated
//! from, so they are written here by hand, in the same style:
//!
//! - [`PQKeySet`]: publish a post-quantum public key in the ledger, or delete
//!   it (`xrplf/quantum` @`683bd971f0`, 96, ML-DSA-44; AlphaNet's
//!   `xrplf/alphanet-uov-falcon` @`8b755aec22`, 242, UOV);
//! - [`PublicKeySet`]: the same transaction under `xrplf/uov`'s names
//!   (@`666fc1d9d2`, 96, UOV);
//! - [`SetManifest`]: put a validator manifest ([`SignedManifest`]) in the
//!   ledger (the `OnChainManifests` amendment; 97, or 253 on AlphaNet).
//!
//! The JSON of a transaction names its fields, not their numbers, so one
//! struct serves every numbering that uses its names; the numbers come from
//! the active definitions when it is encoded
//! ([`Definitions::scope`](crate::codec::Definitions::scope)). Where a rule
//! differs between numberings, [`TxModel::validate`] and the fee helpers
//! follow the active definitions' [`Profile`].

use super::*;
use crate::codec::definitions::{Definitions, Profile};
use crate::types::Hash160;

/// What a key form of one algorithm looks like: `F0` ‖ its type byte ‖ the
/// key, and how long the proof-of-possession signature is.
#[derive(Debug, Clone, Copy)]
struct KeyFormRule {
    /// The type byte after `F0`.
    key_type: u8,
    /// The key's length, without the two-byte prefix.
    key_len: usize,
    /// The length of a `PQKeySignature` by this key.
    signature_len: usize,
    /// The algorithm, for messages.
    name: &'static str,
}

/// ML-DSA-44: `F0 02` ‖ 1312 bytes, 2420-byte signatures
/// (`PQPublicKey.h:16-63` at `683bd971f0`).
const ML_DSA_44_FORM: KeyFormRule = KeyFormRule {
    key_type: 0x02,
    key_len: 1312,
    signature_len: 2420,
    name: "ML-DSA-44",
};

/// UOV (OV-Ip, compressed public key): `F0 01` ‖ 46,591 bytes, 135-byte
/// signatures (`PQPublicKey.h:79-80` at `8b755aec22`; `UOVKey.h:58` at
/// `666fc1d9d2`).
const UOV_FORM: KeyFormRule = KeyFormRule {
    key_type: 0x01,
    key_len: 46_591,
    signature_len: 135,
    name: "UOV",
};

fn invalid(tx: &str, message: impl core::fmt::Display) -> CoreError {
    CoreError::ValidationError(format!("{tx}: {message}"))
}

/// Refuse a model whose transaction type the active definitions do not
/// have (a `PublicKeySet` under develop's or AlphaNet's numbers, a
/// `PQKeySet` under `xrplf/uov`'s): it could not be encoded.
fn check_defined(kind: &str) -> Result<(), CoreError> {
    let definitions = Definitions::active();
    if definitions.transaction_type_code(kind).is_ok() {
        return Ok(());
    }
    let hint = definitions
        .profile()
        .map(|p| p.key_publishing().transaction)
        .filter(|name| *name != kind)
        .map(|name| format!("; they name the key-publishing transaction {name}"))
        .unwrap_or_default();
    Err(invalid(
        kind,
        format!(
            "the active definitions ({}) have no {kind} transaction{hint}",
            definitions.name()
        ),
    ))
}

/// The rules of `PQKeySet::preflight` / `PublicKeySet::preflight` that need
/// neither the ledger nor the signature (`temMALFORMED` in `xrpld`), for a
/// transaction whose fields are named `fields` (key form, key id, proof).
fn check_key_publishing(
    kind: &str,
    fields: (&str, &str, &str),
    key_form: Option<&str>,
    key_id: Option<&Hash160>,
    signature: Option<&str>,
) -> Result<(), CoreError> {
    check_defined(kind)?;
    let (key_field, id_field, signature_field) = fields;
    let malformed = |m: String| Err(invalid(kind, format!("{m} (temMALFORMED)")));
    if key_form.is_some() == key_id.is_some() {
        return malformed(format!("exactly one of {key_field} and {id_field}"));
    }
    let Some(key_form) = key_form else {
        if signature.is_some() {
            return malformed(format!(
                "{signature_field} only with {key_field} (publishing)"
            ));
        }
        return Ok(());
    };
    let form =
        hex::decode(key_form).map_err(|_| invalid(kind, format!("{key_field} must be hex")))?;
    // The type a profile publishes (Profile::published_key_type); either,
    // under definitions that have no key-publishing transaction of their own.
    let rules: &[KeyFormRule] = match Profile::active() {
        Some(Profile::Quantum) => &[ML_DSA_44_FORM],
        Some(_) => &[UOV_FORM],
        None => &[ML_DSA_44_FORM, UOV_FORM],
    };
    let Some(rule) = rules
        .iter()
        .find(|r| form.len() == 2 + r.key_len && form.starts_with(&[0xF0, r.key_type]))
    else {
        let wanted: Vec<String> = rules
            .iter()
            .map(|r| {
                format!(
                    "F0 {:02X} and a {}-byte {} key",
                    r.key_type, r.key_len, r.name
                )
            })
            .collect();
        return malformed(format!(
            "{key_field} is not a key form this network publishes ({})",
            wanted.join(", or ")
        ));
    };
    if let Some(signature) = signature {
        let bytes = hex::decode(signature)
            .map_err(|_| invalid(kind, format!("{signature_field} must be hex")))?;
        if bytes.len() != rule.signature_len {
            return malformed(format!(
                "{signature_field} is a {}-byte {} signature, not {} bytes",
                rule.signature_len,
                rule.name,
                bytes.len()
            ));
        }
    }
    Ok(())
}

/// The bytes of a hex key form field, for its fee.
fn key_form_len(kind: &str, field: &str, key_form: Option<&str>) -> Result<usize, CoreError> {
    match key_form {
        None => Ok(0),
        Some(hex_form) => hex::decode(hex_form)
            .map(|b| b.len())
            .map_err(|_| invalid(kind, format!("{field} must be hex"))),
    }
}

/// [`PQKeySet`](https://github.com/XRPLF/rippled/blob/683bd971f065dd5781a2090e8bd04bc4d09b654b/include/xrpl/protocol/detail/transactions.macro#L1090)
/// transaction (XRPLF's post-quantum branches of `xrpld`): publish a
/// post-quantum public key in a `PQPublicKey` ledger entry, so that any
/// `SigningPubKey` can then name it by its 21-byte account reference
/// (`F1` ‖ key id), or delete such an entry.
///
/// Exactly one of `PQPublicKey` (publish) and `PQKeyID` (delete);
/// `PQKeySignature` only with `PQPublicKey`. Under the develop numbers
/// (`xrplf/quantum` @`683bd971f0`, transaction 96, the `Quantum` amendment)
/// it publishes ML-DSA-44 keys; under AlphaNet's (`xrplf/alphanet-uov-falcon`
/// @`8b755aec22`, transaction 242, `QuantumUOV`), UOV keys:
///
/// | | develop (`Profile::Quantum`) | AlphaNet (`Profile::AlphaNet`) |
/// |---|---|---|
/// | type | 96, `12 00 60` | 242, `12 00 F2` |
/// | `PQPublicKey` | Blob 52, `F0 02` ‖ 1312 bytes | Blob 246, `F0 01` ‖ 46,591 bytes |
/// | `PQKeyID` | Hash160 5 | Hash160 254 |
/// | `PQKeySignature` (not a signing field) | Blob 53, 2420 bytes | Blob 247, 135 bytes |
/// | key id | RIPEMD-160(SHA-256(the 1312 bytes)) | RIPEMD-160(SHA-256(the key form)) |
/// | fee beyond the base cost | ⌊base × bytes / 10⌋ | bytes (one drop per byte) |
///
/// (`transactions.macro:1090-1096`, `sfields.macro:33, 174, 340-342` and
/// `PQKeySet.cpp:46-111` at both commits.) The key's holder proves it holds
/// the key in one of two ways: (a) the key signs the transaction itself by
/// the reference to the key it carries, or (b) `PQKeySignature`. The
/// `pq_key_set` module (the `pq` feature) signs both, checks the rules that
/// need the signature, and explains them;
/// [`publication_fee_drops`](Self::publication_fee_drops) prices it, and
/// `xrpl-client`'s `autofill` fills the fee in.
///
/// [`TxModel::validate`] checks `PQKeySet::preflight`'s rules that need
/// neither the ledger nor a signature (`temMALFORMED` in `xrpld`), under the
/// active definitions: one of the two fields, the proof only when
/// publishing, a key form of the type the network publishes and a proof of
/// its length.
///
/// ```
/// use xrpl_core::transaction::models::{PQKeySet, Tx, TxModel};
///
/// // An ML-DSA-44 key form: F0 02 and the 1312-byte key.
/// let mut form = vec![0xF0, 0x02];
/// form.extend([7u8; 1312]);
/// let tx = PQKeySet::publish("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &form);
/// tx.validate()?; // the checks xrpld makes before applying it
/// let json = tx.to_json()?;
/// assert_eq!(json["TransactionType"], PQKeySet::TRANSACTION_TYPE); // "PQKeySet"
/// assert!(json["PQPublicKey"].as_str().unwrap_or_default().starts_with("F002"));
/// // 1314 drops beyond the base cost at a 10-drop base fee.
/// assert_eq!(tx.publication_fee_drops(10)?, 1314);
/// // And back from xrpld's JSON, typed.
/// assert!(matches!(Tx::from_value(json)?, Tx::PQKeySet(_)));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PQKeySet {
    /// The fields every transaction has (`Account`, `Fee`, `Sequence`, `Flags`, `Memos`, …).
    #[serde(flatten)]
    pub common: Common,
    /// The key form to publish, hex (`PQPublicKey`: `F0` ‖ the key's type
    /// byte ‖ the key). Publishing only.
    #[serde(
        rename = "PQPublicKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub pq_public_key: Option<String>,
    /// The key id of the entry to delete (`PQKeyID`); the account must own
    /// it. Deleting only.
    #[serde(rename = "PQKeyID", default, skip_serializing_if = "Option::is_none")]
    pub pq_key_id: Option<Hash160>,
    /// Proof (b): the published key's signature over `"SMT\0"` ‖ the
    /// transaction's signed fields ‖ `Account`, hex (`PQKeySignature`; not a
    /// signing field). Publishing only.
    #[serde(
        rename = "PQKeySignature",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub pq_key_signature: Option<String>,
}

impl PQKeySet {
    /// `"PQKeySet"`.
    pub const TRANSACTION_TYPE: &'static str = "PQKeySet";

    /// A `PQKeySet` from `account` with no field of its own set: set one of
    /// `PQPublicKey` ([`with_pq_public_key`](Self::with_pq_public_key)) and
    /// `PQKeyID` ([`with_pq_key_id`](Self::with_pq_key_id)), or start from
    /// [`publish`](Self::publish) or [`delete`](Self::delete).
    ///
    /// ```
    /// use xrpl_core::transaction::models::PQKeySet;
    ///
    /// let tx = PQKeySet::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
    /// assert_eq!(tx.common.account, "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
    /// assert!(tx.pq_public_key.is_none() && tx.pq_key_id.is_none());
    /// ```
    pub fn new(account: impl Into<String>) -> Self {
        Self {
            common: Common::new(account),
            pq_public_key: None,
            pq_key_id: None,
            pq_key_signature: None,
        }
    }

    /// The `PQKeySet` that publishes `key_form` (`F0` ‖ type ‖ key: `F0 02`
    /// ‖ 1312 bytes for ML-DSA-44, `F0 01` ‖ 46,591 bytes for UOV; with the
    /// `pq` feature, `crypto::pq_key::key_form` makes one from a key). The
    /// bytes are written as hex, unchecked: [`TxModel::validate`] checks
    /// them.
    ///
    /// ```
    /// use xrpl_core::transaction::models::PQKeySet;
    ///
    /// let mut form = vec![0xF0, 0x01];
    /// form.extend([3u8; 46_591]); // a UOV key form, as AlphaNet publishes
    /// let tx = PQKeySet::publish("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &form);
    /// assert_eq!(tx.pq_public_key.as_deref().map(str::len), Some(2 * 46_593));
    /// ```
    pub fn publish(account: impl Into<String>, key_form: impl AsRef<[u8]>) -> Self {
        Self::new(account).with_pq_public_key(hex::encode_upper(key_form))
    }

    /// The `PQKeySet` that deletes the `PQPublicKey` entry of `key_id`, which
    /// `account` must own (`tecNO_PERMISSION` otherwise, `tecNO_ENTRY` when
    /// there is none). It pays the normal fee.
    ///
    /// ```
    /// use xrpl_core::transaction::models::{PQKeySet, TxModel};
    ///
    /// let tx = PQKeySet::delete("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", [0xAB; 20]);
    /// tx.validate()?;
    /// assert_eq!(tx.to_json()?["PQKeyID"], "AB".repeat(20));
    /// assert_eq!(tx.publication_fee_drops(10)?, 0);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn delete(account: impl Into<String>, key_id: [u8; 20]) -> Self {
        Self::new(account).with_pq_key_id(Hash160(key_id))
    }

    /// The `PQKeySet` that publishes `key` (an ML-DSA-44 key of 1312 bytes, a
    /// UOV key of 46,591, or the key form of either: what a key pair's
    /// `verifying_key()` returns), as its key form. The `pq` feature.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    /// use xrpl_core::transaction::models::{PQKeySet, TxModel};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Dilithium))?;
    /// let tx = PQKeySet::publish_key(keys.classic_address(), keys.verifying_key())?;
    /// tx.validate()?;
    /// assert_eq!(tx.pq_public_key.as_deref().map(|k| &k[..4]), Some("F002"));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidKeyLength`] for a key of neither algorithm.
    #[cfg(feature = "pq")]
    pub fn publish_key(account: impl Into<String>, key: &[u8]) -> Result<Self, CoreError> {
        Ok(Self::publish(
            account,
            crate::crypto::pq_key::key_form(key)?,
        ))
    }

    /// With `PQPublicKey` set (see [`Self::pq_public_key`]).
    #[must_use]
    pub fn with_pq_public_key(mut self, value: impl Into<String>) -> Self {
        self.pq_public_key = Some(value.into());
        self
    }

    /// With `PQKeyID` set (see [`Self::pq_key_id`]).
    #[must_use]
    pub fn with_pq_key_id(mut self, value: impl Into<Hash160>) -> Self {
        self.pq_key_id = Some(value.into());
        self
    }

    /// With `PQKeySignature` set (see [`Self::pq_key_signature`]). The `pq`
    /// feature's `pq_key_set::add_pq_key_signature` computes it.
    #[must_use]
    pub fn with_pq_key_signature(mut self, value: impl Into<String>) -> Self {
        self.pq_key_signature = Some(value.into());
        self
    }

    /// Whether it publishes a key (it has a `PQPublicKey`) rather than
    /// deleting one.
    ///
    /// ```
    /// use xrpl_core::transaction::models::PQKeySet;
    ///
    /// assert!(!PQKeySet::delete("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", [1; 20]).is_publishing());
    /// ```
    #[must_use]
    pub fn is_publishing(&self) -> bool {
        self.pq_public_key.is_some()
    }

    /// What it pays beyond its base cost, in drops, at a base fee of
    /// `base_fee_drops`, by the rule of the active definitions
    /// ([`Profile::publication_fee_drops`]): ⌊base × the key form's bytes /
    /// 10⌋ under the develop numbers (`PQKeySet.cpp:46-61` at `683bd971f0`;
    /// 1314 drops for an ML-DSA-44 key form at a 10-drop base), one drop per
    /// byte on AlphaNet (`PQKeySet.cpp:51-60` at `8b755aec22`; 46,593 for a
    /// UOV key form, at any base). Nothing for a delete. A server scales the
    /// whole fee by its load, as for any transaction; `autofill` does.
    ///
    /// ```
    /// use xrpl_core::codec::Definitions;
    /// use xrpl_core::transaction::models::PQKeySet;
    ///
    /// let mut form = vec![0xF0, 0x01];
    /// form.extend([3u8; 46_591]);
    /// let tx = PQKeySet::publish("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &form);
    /// // AlphaNet: one drop per byte, whatever the base fee.
    /// assert_eq!(Definitions::alphanet().scope(|| tx.publication_fee_drops(12))?, 46_593);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] for a `PQPublicKey` that is not hex.
    pub fn publication_fee_drops(&self, base_fee_drops: u64) -> Result<u64, CoreError> {
        let len = key_form_len(
            Self::TRANSACTION_TYPE,
            "PQPublicKey",
            self.pq_public_key.as_deref(),
        )?;
        if len == 0 {
            return Ok(0);
        }
        let profile = Profile::active()
            .filter(|p| p.key_publishing().transaction == Self::TRANSACTION_TYPE)
            .unwrap_or(Profile::Quantum);
        Ok(profile.publication_fee_drops(base_fee_drops, len))
    }
}

impl TxModel for PQKeySet {
    const TRANSACTION_TYPE: &'static str = "PQKeySet";
    type Flags = UniversalFlags;
    fn validate(&self) -> Result<(), CoreError> {
        check_key_publishing(
            Self::TRANSACTION_TYPE,
            ("PQPublicKey", "PQKeyID", "PQKeySignature"),
            self.pq_public_key.as_deref(),
            self.pq_key_id.as_ref(),
            self.pq_key_signature.as_deref(),
        )
    }
    fn common(&self) -> &Common {
        &self.common
    }
    fn common_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl From<PQKeySet> for Tx {
    fn from(tx: PQKeySet) -> Self {
        Tx::PQKeySet(tx)
    }
}

/// [`PublicKeySet`](https://github.com/XRPLF/rippled/blob/666fc1d9d2243b81a61c3e318868176ac434c03e/include/xrpl/protocol/detail/transactions.macro#L1090)
/// transaction: XRPLF's `xrplf/uov` branch of `xrpld` (@`666fc1d9d2`, the
/// develop numbers, transaction 96, the `QuantumUOV` amendment) names
/// [`PQKeySet`] so, and its fields `KeyForm` (Blob 52), `KeyID` (Hash160 5)
/// and `KeySignature` (Blob 53, not a signing field). It publishes UOV keys
/// (`F0 01` ‖ 46,591 bytes; 135-byte proofs) in `PublishedKey` entries,
/// for ⌊base × bytes / 10⌋ drops beyond the base cost
/// (`PublicKeySet.cpp:36, 48-115`). Encode it under
/// [`Definitions::uov_develop`](crate::codec::Definitions::uov_develop).
///
/// ```
/// use xrpl_core::codec::Definitions;
/// use xrpl_core::transaction::models::{PublicKeySet, TxModel};
///
/// let mut form = vec![0xF0, 0x01];
/// form.extend([3u8; 46_591]);
/// let tx = PublicKeySet::publish("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &form);
/// Definitions::uov_develop().scope(|| tx.validate())?;
/// assert!(tx.validate().is_err()); // the default numbers have no PublicKeySet
/// let json = tx.to_json()?;
/// assert_eq!(json["TransactionType"], PublicKeySet::TRANSACTION_TYPE); // "PublicKeySet"
/// assert!(json["KeyForm"].as_str().unwrap_or_default().starts_with("F001"));
/// // ⌊12 × 46,593 / 10⌋ at a 12-drop base fee.
/// assert_eq!(tx.publication_fee_drops(12)?, 55_911);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublicKeySet {
    /// The fields every transaction has (`Account`, `Fee`, `Sequence`, `Flags`, `Memos`, …).
    #[serde(flatten)]
    pub common: Common,
    /// The key form to publish, hex (`KeyForm`: `F0 01` ‖ the UOV key).
    /// Publishing only.
    #[serde(rename = "KeyForm", default, skip_serializing_if = "Option::is_none")]
    pub key_form: Option<String>,
    /// The key id of the entry to delete (`KeyID`). Deleting only.
    #[serde(rename = "KeyID", default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<Hash160>,
    /// Proof (b): the key's 135-byte signature, hex (`KeySignature`; not a
    /// signing field). Publishing only.
    #[serde(
        rename = "KeySignature",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub key_signature: Option<String>,
}

impl PublicKeySet {
    /// `"PublicKeySet"`.
    pub const TRANSACTION_TYPE: &'static str = "PublicKeySet";

    /// A `PublicKeySet` from `account` with no field of its own set.
    ///
    /// ```
    /// use xrpl_core::transaction::models::PublicKeySet;
    ///
    /// let tx = PublicKeySet::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
    /// assert!(tx.key_form.is_none() && tx.key_id.is_none());
    /// ```
    pub fn new(account: impl Into<String>) -> Self {
        Self {
            common: Common::new(account),
            key_form: None,
            key_id: None,
            key_signature: None,
        }
    }

    /// The `PublicKeySet` that publishes `key_form` (`F0 01` ‖ a 46,591-byte
    /// UOV key), written as hex, unchecked.
    ///
    /// ```
    /// use xrpl_core::transaction::models::PublicKeySet;
    ///
    /// let mut form = vec![0xF0, 0x01];
    /// form.extend([3u8; 46_591]);
    /// let tx = PublicKeySet::publish("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &form);
    /// assert!(tx.key_form.is_some());
    /// ```
    pub fn publish(account: impl Into<String>, key_form: impl AsRef<[u8]>) -> Self {
        Self::new(account).with_key_form(hex::encode_upper(key_form))
    }

    /// The `PublicKeySet` that deletes the `PublishedKey` entry of `key_id`.
    ///
    /// ```
    /// use xrpl_core::transaction::models::PublicKeySet;
    ///
    /// let tx = PublicKeySet::delete("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", [0xAB; 20]);
    /// assert_eq!(tx.key_id.map(|id| id.to_string()), Some("AB".repeat(20)));
    /// ```
    pub fn delete(account: impl Into<String>, key_id: [u8; 20]) -> Self {
        Self::new(account).with_key_id(Hash160(key_id))
    }

    /// The `PublicKeySet` that publishes the UOV `key` (46,591 bytes, or its
    /// key form) as its key form. The `pq` feature.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    /// use xrpl_core::transaction::models::PublicKeySet;
    ///
    /// let keys = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Uov))?;
    /// let tx = PublicKeySet::publish_key(keys.classic_address(), keys.verifying_key())?;
    /// assert_eq!(tx.key_form.as_deref().map(str::len), Some(2 * 46_593));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidKeyLength`] for a key of neither post-quantum
    /// algorithm.
    #[cfg(feature = "pq")]
    pub fn publish_key(account: impl Into<String>, key: &[u8]) -> Result<Self, CoreError> {
        Ok(Self::publish(
            account,
            crate::crypto::pq_key::key_form(key)?,
        ))
    }

    /// With `KeyForm` set (see [`Self::key_form`]).
    #[must_use]
    pub fn with_key_form(mut self, value: impl Into<String>) -> Self {
        self.key_form = Some(value.into());
        self
    }

    /// With `KeyID` set (see [`Self::key_id`]).
    #[must_use]
    pub fn with_key_id(mut self, value: impl Into<Hash160>) -> Self {
        self.key_id = Some(value.into());
        self
    }

    /// With `KeySignature` set (see [`Self::key_signature`]).
    #[must_use]
    pub fn with_key_signature(mut self, value: impl Into<String>) -> Self {
        self.key_signature = Some(value.into());
        self
    }

    /// Whether it publishes a key (it has a `KeyForm`).
    ///
    /// ```
    /// use xrpl_core::transaction::models::PublicKeySet;
    ///
    /// assert!(!PublicKeySet::delete("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", [1; 20]).is_publishing());
    /// ```
    #[must_use]
    pub fn is_publishing(&self) -> bool {
        self.key_form.is_some()
    }

    /// What it pays beyond its base cost, in drops: ⌊`base_fee_drops` × the
    /// key form's bytes / 10⌋ (`PublicKeySet.cpp:36, 48-60` at
    /// `666fc1d9d2`); nothing for a delete.
    ///
    /// ```
    /// use xrpl_core::transaction::models::PublicKeySet;
    ///
    /// let tx = PublicKeySet::publish("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", vec![0xF0; 46_593]);
    /// assert_eq!(tx.publication_fee_drops(10)?, 46_593);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] for a `KeyForm` that is not hex.
    pub fn publication_fee_drops(&self, base_fee_drops: u64) -> Result<u64, CoreError> {
        let len = key_form_len(Self::TRANSACTION_TYPE, "KeyForm", self.key_form.as_deref())?;
        Ok(if len == 0 {
            0
        } else {
            Profile::UovDevelop.publication_fee_drops(base_fee_drops, len)
        })
    }
}

impl TxModel for PublicKeySet {
    const TRANSACTION_TYPE: &'static str = "PublicKeySet";
    type Flags = UniversalFlags;
    fn validate(&self) -> Result<(), CoreError> {
        check_key_publishing(
            Self::TRANSACTION_TYPE,
            ("KeyForm", "KeyID", "KeySignature"),
            self.key_form.as_deref(),
            self.key_id.as_ref(),
            self.key_signature.as_deref(),
        )
    }
    fn common(&self) -> &Common {
        &self.common
    }
    fn common_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl From<PublicKeySet> for Tx {
    fn from(tx: PublicKeySet) -> Self {
        Tx::PublicKeySet(tx)
    }
}

/// A validator manifest, field by field: the `Manifest` object a
/// [`SetManifest`] carries (STObject 40; 240 on AlphaNet), and the fields
/// the serialized manifest itself holds (`Manifest.cpp:65-234` at
/// `683bd971f0`). Keys, signatures and the domain are hex. A manifest holds
/// full keys, never a reference: a UOV key is its 46,593-byte key form.
///
/// The `manifest` module signs, decodes and verifies manifests as bytes;
/// [`from_bytes`](Self::from_bytes) and [`to_bytes`](Self::to_bytes) go
/// between the two.
///
/// ```
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest::sign_manifest;
/// use xrpl_core::transaction::models::SignedManifest;
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
/// let bytes = sign_manifest(&master, &signing, 7, None)?;
/// let manifest = SignedManifest::from_bytes(&bytes)?;
/// assert_eq!(manifest.sequence, 7);
/// assert_eq!(manifest.public_key, hex::encode_upper(master.public_key()));
/// assert!(manifest.verify()?);
/// assert_eq!(manifest.to_bytes()?, bytes);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SignedManifest {
    /// The master key, hex (`PublicKey`).
    #[serde(rename = "PublicKey")]
    pub public_key: String,
    /// The master key's signature, hex (`MasterSignature`; not a signing field).
    #[serde(rename = "MasterSignature")]
    pub master_signature: String,
    /// The manifest's sequence (`Sequence`); `u32::MAX` revokes the master key.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// The format version (`Version`; 0, the only one `xrpld` reads, when absent).
    #[serde(rename = "Version", default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u16>,
    /// The validator's domain, hex (`Domain`).
    #[serde(rename = "Domain", default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// The signing (ephemeral) key, hex (`SigningPubKey`); absent in a
    /// revocation.
    #[serde(
        rename = "SigningPubKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub signing_pub_key: Option<String>,
    /// The signing key's signature, hex (`Signature`; not a signing field);
    /// absent in a revocation.
    #[serde(rename = "Signature", default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

impl SignedManifest {
    /// The manifest serialized in `bytes` (what `submit {"manifest": …}`
    /// and a validator token carry), field by field, decoded with the
    /// active definitions.
    ///
    /// # Errors
    ///
    /// A codec error for bytes that do not decode;
    /// [`CoreError::CodecError`] for a manifest without `PublicKey`,
    /// `MasterSignature` or `Sequence`, and [`CoreError::UnknownField`] for
    /// one with a field a manifest does not have.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CoreError> {
        let json = crate::manifest::decode_manifest(bytes)?;
        let manifest: Self = serde_json::from_value(json.clone())
            .map_err(|e| CoreError::CodecError(format!("manifest: {e}")))?;
        let back =
            serde_json::to_value(&manifest).map_err(|e| CoreError::CodecError(e.to_string()))?;
        let dropped = dropped_paths(&json, &back);
        if !dropped.is_empty() {
            return Err(CoreError::UnknownField(format!(
                "manifest: {}",
                dropped.join(", ")
            )));
        }
        Ok(manifest)
    }

    /// The manifest serialized canonically: the bytes both keys signed and
    /// `submit {"manifest": …}` takes.
    ///
    /// # Errors
    ///
    /// A codec error for a field that does not encode (a key or signature
    /// that is not hex).
    pub fn to_bytes(&self) -> Result<Vec<u8>, CoreError> {
        let json = serde_json::to_value(self).map_err(|e| CoreError::CodecError(e.to_string()))?;
        crate::codec::encode_transaction_json(&json)
    }

    /// Whether both signatures verify, as `xrpld` checks a manifest
    /// ([`manifest::verify_manifest`](crate::manifest::verify_manifest)).
    ///
    /// # Errors
    ///
    /// As [`to_bytes`](Self::to_bytes) and
    /// [`manifest::verify_manifest`](crate::manifest::verify_manifest).
    pub fn verify(&self) -> Result<bool, CoreError> {
        crate::manifest::verify_manifest(&self.to_bytes()?)
    }

    /// Whether it revokes its master key (sequence `u32::MAX`, no signing
    /// key).
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    /// use xrpl_core::manifest::revoke_master_key;
    /// use xrpl_core::transaction::models::SignedManifest;
    ///
    /// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
    /// let revocation = SignedManifest::from_bytes(&revoke_master_key(&master)?)?;
    /// assert!(revocation.is_revocation() && revocation.signing_pub_key.is_none());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    #[must_use]
    pub fn is_revocation(&self) -> bool {
        self.sequence == crate::manifest::REVOKED_SEQUENCE
    }
}

/// [`SetManifest`](https://github.com/XRPLF/rippled/blob/683bd971f065dd5781a2090e8bd04bc4d09b654b/include/xrpl/protocol/detail/transactions.macro#L1104)
/// transaction (the `OnChainManifests` amendment of XRPLF's post-quantum
/// branches): put a validator manifest in the ledger. `xrpld` stores it in
/// two `Manifest` entries, at the master key and at the signing key, and
/// sets `ManifestID` on the master key's account.
///
/// It carries **no account signature**: the manifest's own two signatures
/// are its authority. So the envelope has exactly one form for each
/// manifest, and `xrpld` refuses any other (`temMALFORMED`,
/// `hasCanonicalSetManifestShape`): `Account` = the account of the master
/// key's name (`manifest::set_manifest_account`; for a UOV master, of its
/// `F2` validator reference), `Sequence`, `NetworkID` only above 1024, `Fee`
/// = base × (100 + 10 × the manifest's bytes) at the voted reference fee
/// (never scaled by load), empty `SigningPubKey` and `TxnSignature`, the
/// `Manifest`, and nothing else (`SetManifest.cpp:65-97, 133-238` at
/// `683bd971f0`). [`envelope`](Self::envelope) builds it.
///
/// | | develop (`xrplf/quantum` @`683bd971f0`, `xrplf/uov` @`666fc1d9d2`) | AlphaNet (`8b755aec22`) |
/// |---|---|---|
/// | type | 97, `12 00 61` | 253, `12 00 FD` |
/// | `Manifest` | STObject 40, `E0 28` | STObject 240 |
/// | `Sequence` | the master account's in the open ledger (0 when it has none) | always 0 |
/// | each `Manifest` entry | holds an owner reserve (`terINSUF_RESERVE`) | no reserve |
///
/// (`SetManifest.cpp:61-79, 723-742` at `666fc1d9d2`; `:64-81, 538-559` at
/// `8b755aec22`.) A fee that is not the canonical one is refused at
/// `submit`, before any ledger (`invalidTransaction`, "Fee is not the
/// canonical SetManifest fee for this server's open ledger";
/// `OnChainManifests.cpp:129-179` at `683bd971f0`), or, met in an open
/// ledger with other fee settings, `telMANIFEST_FEE_MISMATCH`; a manifest
/// whose sequence is not newer
/// `tefPAST_MANIFEST_SEQ`; one for a revoked master `tefREVOKED_MANIFEST`;
/// a key in use by another manifest `tefMANIFEST_KEY_IN_USE`. `submit
/// {"manifest": <hex>}` (`xrpl-client`'s `submit_manifest`) has the server
/// build the same envelope.
///
/// ```
/// use xrpl_core::codec::encode_transaction_json;
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest::sign_manifest;
/// use xrpl_core::transaction::models::{SetManifest, TxModel};
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
/// let manifest = sign_manifest(&master, &signing, 1, None)?;
/// // The master account's next sequence is 5; network 1 (no NetworkID); base fee 10.
/// let tx = SetManifest::envelope(&manifest, 5, 1, 10)?;
/// tx.validate()?;
/// assert_eq!(tx.common.account, master.classic_address());
/// assert_eq!(tx.common.fee, Some((10 * (100 + 10 * manifest.len())).to_string()));
/// assert_eq!(tx.common.signing_pub_key.as_deref(), Some(""));
/// let blob = encode_transaction_json(&tx.to_json()?)?; // what `submit` takes
/// assert_eq!(blob[..3], [0x12, 0x00, 0x61]); // SetManifest, 97
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SetManifest {
    /// The fields every transaction has; here only `Account`, `Fee`,
    /// `Sequence`, `NetworkID` and the empty `SigningPubKey` and
    /// `TxnSignature`.
    #[serde(flatten)]
    pub common: Common,
    /// The manifest (`Manifest`).
    #[serde(rename = "Manifest")]
    pub manifest: SignedManifest,
}

impl SetManifest {
    /// `"SetManifest"`.
    pub const TRANSACTION_TYPE: &'static str = "SetManifest";

    /// A `SetManifest` from `account` carrying `manifest`; everything else
    /// unset. [`envelope`](Self::envelope) builds the one form `xrpld`
    /// accepts.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    /// use xrpl_core::manifest::sign_manifest;
    /// use xrpl_core::transaction::models::{SetManifest, SignedManifest};
    ///
    /// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
    /// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
    /// let manifest = SignedManifest::from_bytes(&sign_manifest(&master, &signing, 1, None)?)?;
    /// let tx = SetManifest::new(master.classic_address(), manifest);
    /// assert!(tx.common.fee.is_none());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn new(account: impl Into<String>, manifest: SignedManifest) -> Self {
        Self {
            common: Common::new(account),
            manifest,
        }
    }

    /// The canonical envelope of the serialized `manifest`
    /// (`canonicalSetManifest`, `SetManifest.cpp:65-97` at `683bd971f0`):
    /// `Account` the master key's account, `Sequence` `sequence`,
    /// `NetworkID` `network_id` if it is above 1024 (networks at or below
    /// 1024 forbid the field), `Fee` the canonical fee at a base fee of
    /// `base_fee_drops` (the voted reference fee, `fee`'s `base_fee`, not the
    /// open-ledger fee), and empty `SigningPubKey` and `TxnSignature`.
    ///
    /// `sequence` is what the network's rule says: on AlphaNet always 0
    /// (`SetManifest.cpp:64-81` at `8b755aec22`); under the develop numbers
    /// the master account's `Sequence` in the open ledger, or 0 when it has
    /// no account (`SetManifest.cpp:676-695` at `683bd971f0`). The envelope
    /// does not consume the sequence. `xrpl-client`'s `autofill` fills a
    /// `SetManifest` in by these rules.
    ///
    /// # Errors
    ///
    /// The errors of [`SignedManifest::from_bytes`] and
    /// `manifest::set_manifest_account`; [`CoreError::ValidationError`] when
    /// there is no canonical fee (a zero base fee, or a fee that overflows:
    /// `manifest::set_manifest_fee_drops`).
    pub fn envelope(
        manifest: &[u8],
        sequence: u32,
        network_id: u32,
        base_fee_drops: u64,
    ) -> Result<Self, CoreError> {
        let signed = SignedManifest::from_bytes(manifest)?;
        // The canonical bytes, which the fee and the account are read from
        // as xrpld reads them from the parsed object.
        let bytes = signed.to_bytes()?;
        let fee = crate::manifest::set_manifest_fee_drops(base_fee_drops, bytes.len()).ok_or_else(
            || {
                invalid(
                    Self::TRANSACTION_TYPE,
                    format!(
                        "no canonical fee for a {}-byte manifest at a base fee of \
                         {base_fee_drops} drops",
                        bytes.len()
                    ),
                )
            },
        )?;
        let account = crate::manifest::set_manifest_account(&bytes)?;
        let mut common = Common::new(account.to_address());
        common.sequence = Some(sequence);
        common.fee = Some(fee.to_string());
        common.network_id = (network_id > 1024).then_some(network_id);
        common.signing_pub_key = Some(String::new());
        common.txn_signature = Some(String::new());
        Ok(Self {
            common,
            manifest: signed,
        })
    }

    /// The canonical fee of this envelope's manifest at a base fee of
    /// `base_fee_drops`: base × (100 + 10 × its bytes)
    /// (`canonicalSetManifestFee`, `SetManifest.cpp:159-189` at
    /// `683bd971f0`; `manifest::set_manifest_fee_drops`), or `None` where
    /// there is none.
    ///
    /// # Errors
    ///
    /// As [`SignedManifest::to_bytes`].
    pub fn canonical_fee_drops(&self, base_fee_drops: u64) -> Result<Option<u64>, CoreError> {
        Ok(crate::manifest::set_manifest_fee_drops(
            base_fee_drops,
            self.manifest.to_bytes()?.len(),
        ))
    }
}

impl TxModel for SetManifest {
    const TRANSACTION_TYPE: &'static str = "SetManifest";
    type Flags = UniversalFlags;
    /// The canonical shape (`SetManifest::preflight`,
    /// `SetManifest.cpp:191-238` at `683bd971f0`), as far as it needs no
    /// ledger: no field beyond the envelope's, empty `SigningPubKey` and
    /// `TxnSignature`, `Account` the master key's, and, on AlphaNet,
    /// `Sequence` 0. The fee needs the ledger's base fee: see
    /// [`SetManifest::canonical_fee_drops`].
    fn validate(&self) -> Result<(), CoreError> {
        let kind = Self::TRANSACTION_TYPE;
        check_defined(kind)?;
        let c = &self.common;
        let extra: Vec<&str> = [
            ("Flags", c.flags.is_some()),
            ("LastLedgerSequence", c.last_ledger_sequence.is_some()),
            ("SourceTag", c.source_tag.is_some()),
            ("TicketSequence", c.ticket_sequence.is_some()),
            ("AccountTxnID", c.account_txn_id.is_some()),
            ("Memos", c.memos.is_some()),
            ("Delegate", c.delegate.is_some()),
            ("Signers", c.signers.is_some()),
            ("PreviousTxnID", c.previous_txn_id.is_some()),
            ("OperationLimit", c.operation_limit.is_some()),
            ("Sponsor", c.sponsor.is_some()),
            ("SponsorFlags", c.sponsor_flags.is_some()),
            ("SponsorSignature", c.sponsor_signature.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, set)| set.then_some(name))
        .collect();
        if !extra.is_empty() {
            return Err(invalid(
                kind,
                format!(
                    "the envelope has one canonical form, without {} (temMALFORMED)",
                    extra.join(", ")
                ),
            ));
        }
        for (name, value) in [
            ("SigningPubKey", &c.signing_pub_key),
            ("TxnSignature", &c.txn_signature),
        ] {
            if value.as_deref().is_some_and(|v| !v.is_empty()) {
                return Err(invalid(
                    kind,
                    format!("{name} must be empty: no key signs the envelope (temMALFORMED)"),
                ));
            }
        }
        let account = crate::manifest::set_manifest_account(&self.manifest.to_bytes()?)?;
        if c.account != account.to_address() {
            return Err(invalid(
                kind,
                format!(
                    "Account must be the master key's account, {account}, not {} (temMALFORMED)",
                    c.account
                ),
            ));
        }
        if Profile::active() == Some(Profile::AlphaNet) && c.sequence.is_some_and(|s| s != 0) {
            return Err(invalid(
                kind,
                "on AlphaNet the envelope's Sequence is 0 (SetManifest.cpp:64-81 at \
                 8b755aec22; temMALFORMED)",
            ));
        }
        Ok(())
    }
    fn common(&self) -> &Common {
        &self.common
    }
    fn common_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl From<SetManifest> for Tx {
    fn from(tx: SetManifest) -> Self {
        Tx::SetManifest(tx)
    }
}

/// The post-quantum transaction types modelled beside `rippled`'s
/// ([`NAMES`]), by `TransactionType`.
///
/// ```
/// use xrpl_core::transaction::models::{Tx, POST_QUANTUM_NAMES};
///
/// assert_eq!(POST_QUANTUM_NAMES, ["PQKeySet", "PublicKeySet", "SetManifest"]);
/// for name in POST_QUANTUM_NAMES {
///     let tx = Tx::from_value(serde_json::json!({"TransactionType": name,
///         "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh"}));
///     assert!(!matches!(tx, Ok(Tx::Other(_))), "{name} is typed");
/// }
/// ```
pub const POST_QUANTUM_NAMES: &[&str] = &["PQKeySet", "PublicKeySet", "SetManifest"];
