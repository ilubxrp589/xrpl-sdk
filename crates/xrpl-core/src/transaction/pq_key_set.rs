//! `PQKeySet` (transaction type 96): publish an ML-DSA-44 public key once,
//! in a `PQPublicKey` ledger entry, so that transactions can then name it by
//! a 21-byte account reference ([`crypto::pq_key`](crate::crypto::pq_key)),
//! or delete such an entry. It follows XRPLF's `xrplf/quantum` branch of
//! `xrpld` at `683bd971f0` (`PQKeySet.cpp`, `transactions.macro:1090-1096`),
//! needs the `Quantum` amendment (`temDISABLED` before it) and the `pq`
//! feature here.
//!
//! | Field | Type | Header | Use |
//! |---|---|---|---|
//! | `PQPublicKey` | Blob 52 | `70 34` | publish: the 1314-byte key form `F0 02` ‖ key (length `C5 61`) |
//! | `PQKeyID` | Hash160 5 | `05 11` | delete: the key id of the entry |
//! | `PQKeySignature` | Blob 53, **not** a signing field | `70 35` | proof (b): 2420 bytes (length `C9 B3`) |
//!
//! # Publishing
//!
//! [`publish_key`] builds the transaction. The key's holder proves that it
//! publishes the key in one of two ways (`PQKeySet.cpp:63-133`,
//! `STTx.cpp:299-324`):
//!
//! - **(a) the key signs the transaction itself**, by the reference to the
//!   key it carries: `SigningPubKey` = `F1` ‖ key id
//!   ([`sign_with_published_key`]). `xrpld` verifies that reference with
//!   the `PQPublicKey` field, so no entry needs to exist yet
//!   (`STTx.cpp:476-477`). The reference names the account of the key id,
//!   which must be the `Account` (whose master key is this key) or its
//!   regular key, by the ordinary rules.
//! - **(b) `PQKeySignature`**: the key signs, ML-DSA-44 pure with an empty
//!   context, the bytes the `Account` would sign as its own multi-signer:
//!   `"SMT\0"` ‖ the transaction's signed fields ‖ `Account` (20 bytes)
//!   ([`pq_key_signature_data`], [`add_pq_key_signature`];
//!   `buildMultiSigningData`, `Sign.cpp:133-147`). The prefix is `TxMultiSign`
//!   under every rule set. The sender then signs the transaction with any
//!   key it may sign with. `xrpld` checks the proof at ingress, in
//!   `preflight2`, and for a `Batch` inner `PQKeySet` in
//!   `preflightSigValidated` (`tefBAD_SIGNATURE`).
//!
//! The key id ([`pq_key::key_id`]) keys the
//! entry ([`keylet::pq_public_key`](crate::hashes::keylet::pq_public_key)),
//! not the owner: any account may then sign with a reference to it, and only
//! its owner may delete it. Publishing costs the base fee plus
//! ⌊base fee × 1314 / 10⌋ drops ([`publication_fee_drops`]; 1324 drops in
//! all at a 10-drop base fee; `PQKeySet.cpp:46-61`) and holds one owner
//! reserve (`tecINSUFFICIENT_RESERVE` without it). The entry's
//! `PQPublicKeyData` is never copied into metadata (`sfields.macro:340`).
//!
//! # Deleting
//!
//! [`delete_key`] names the entry by its key id; it pays the normal fee. A
//! missing entry is `tecNO_ENTRY`, another owner's `tecNO_PERMISSION`. An
//! account's entries are deleted with it (`AccountDelete`).
//!
//! # Results
//!
//! | Case | Result |
//! |---|---|
//! | before `Quantum` | `temDISABLED` |
//! | a rule of [`check_pq_key_set`] broken | `temMALFORMED` |
//! | publishing a key that already has an entry | `tecDUPLICATE` |
//! | deleting: no entry / another owner | `tecNO_ENTRY` / `tecNO_PERMISSION` |
//! | publishing without the reserve | `tecINSUFFICIENT_RESERVE` |
//! | a `PQKeySignature` that does not verify | refused at `submit` ("fails local checks"); `tefBAD_SIGNATURE` for a `Batch` inner one |
//!
//! ```
//! use xrpl_core::crypto::pq_key::{self, PqKeys};
//! use xrpl_core::crypto::{verify_transaction_with_keys, KeyType, Keypair, Seed, SignatureCheck};
//! use xrpl_core::transaction::pq_key_set;
//!
//! // An account whose master key is an ML-DSA-44 key publishes it, proof (a).
//! let keys = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Dilithium))?;
//! let mut tx = pq_key_set::publish_key(&keys.classic_address(), keys.public_key())?;
//! tx["Fee"] = serde_json::json!(pq_key_set::publication_fee_drops(10, pq_key::KEY_FORM_LEN) + 10);
//! tx["Sequence"] = serde_json::json!(5);
//! let signed = pq_key_set::sign_with_published_key(&tx, &keys)?;
//! pq_key_set::check_pq_key_set(&signed)?;
//! // The reference verifies with the key the transaction carries: no lookup needed.
//! assert_eq!(verify_transaction_with_keys(&signed, &PqKeys::default())?, SignatureCheck::Valid);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::address::decode_account_id;
use crate::codec::encode_for_signing;
use crate::crypto::dilithium::SIGNATURE_LEN;
use crate::crypto::pq_key::{self, AccountReference};
use crate::crypto::signing_key::{sign_with, sign_with_async};
use crate::crypto::verifier::Verifier;
use crate::crypto::{sign_transaction, verify_signing_data, AsyncSigningKey, SigningKey};
use crate::CoreError;
use serde_json::{json, Value};

/// `PQKeySet`'s transaction type name.
pub const TRANSACTION_TYPE: &str = "PQKeySet";

/// A publishing `PQKeySet` pays one more base fee for each this many bytes of
/// its key form (`kPQKeySetBytesPerBaseFee`, `PQKeySet.cpp:35`).
pub const BYTES_PER_BASE_FEE: u64 = 10;

/// The `PQKeySet` that publishes the ML-DSA-44 `public_key` from `account`:
/// `PQPublicKey` = its 1314-byte key form. Fill in `Fee`
/// ([`publication_fee_drops`], or `autofill` in `xrpl-client`) and `Sequence`,
/// then prove the key with [`sign_with_published_key`] or
/// [`add_pq_key_signature`].
///
/// ```
/// use xrpl_core::transaction::pq_key_set::publish_key;
///
/// let tx = publish_key("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &[7; 1312])?;
/// assert_eq!(tx["TransactionType"], "PQKeySet");
/// assert!(tx["PQPublicKey"].as_str().unwrap_or_default().starts_with("F002"));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `public_key` is 1312 bytes; an
/// address error for an `account` that is not a classic address.
pub fn publish_key(account: &str, public_key: &[u8]) -> Result<Value, CoreError> {
    decode_account_id(account)?;
    Ok(json!({
        "TransactionType": TRANSACTION_TYPE,
        "Account": account,
        "PQPublicKey": hex::encode_upper(pq_key::key_form(public_key)?),
    }))
}

/// The `PQKeySet` that deletes the `PQPublicKey` entry of `key_id` (which
/// `account` must own): `PQKeyID` = the key id. It pays the normal fee.
///
/// ```
/// use xrpl_core::transaction::pq_key_set::delete_key;
///
/// let tx = delete_key("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &[0xAB; 20])?;
/// assert_eq!(tx["PQKeyID"], "AB".repeat(20));
/// assert!(tx.get("PQPublicKey").is_none());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// An address error for an `account` that is not a classic address.
pub fn delete_key(account: &str, key_id: &[u8; 20]) -> Result<Value, CoreError> {
    decode_account_id(account)?;
    Ok(json!({
        "TransactionType": TRANSACTION_TYPE,
        "Account": account,
        "PQKeyID": hex::encode_upper(key_id),
    }))
}

/// The drops a publishing `PQKeySet` pays on top of
/// [`Transactor::calculateBaseFee`](super::cost::transaction_cost):
/// ⌊`base_fee_drops` × `key_form_len` / 10⌋ (`PQKeySet::calculateBaseFee`,
/// `PQKeySet.cpp:46-61`). For an ML-DSA-44 key form (1314 bytes) at a
/// 10-drop base fee, 1314 drops, so 1324 with the base fee itself. A
/// deleting `PQKeySet` pays nothing extra. Saturates instead of overflowing.
///
/// ```
/// use xrpl_core::transaction::pq_key_set::publication_fee_drops;
///
/// assert_eq!(publication_fee_drops(10, 1314), 1314);
/// assert_eq!(publication_fee_drops(12, 1314), 1576); // ⌊15768 / 10⌋
/// ```
#[must_use]
pub fn publication_fee_drops(base_fee_drops: u64, key_form_len: usize) -> u64 {
    super::cost::pq_key_set_publication_drops(base_fee_drops, key_form_len)
}

/// Check the rules of `PQKeySet::preflight` that need no ledger
/// (`PQKeySet.cpp:63-111`), each of which `xrpld` answers with
/// `temMALFORMED`:
///
/// - exactly one of `PQPublicKey` and `PQKeyID`;
/// - `PQKeySignature` only with `PQPublicKey`;
/// - `PQPublicKey` a well-formed key form (`F0 02` and 1312 bytes);
/// - `PQKeySignature` exactly 2420 bytes;
/// - without `PQKeySignature`, `SigningPubKey` the account reference to the
///   published key (proof (a)).
///
/// ```
/// use serde_json::json;
/// use xrpl_core::transaction::pq_key_set::{check_pq_key_set, delete_key, publish_key};
///
/// check_pq_key_set(&delete_key("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &[1; 20])?)?;
/// // Published without a proof: neither signed by the key nor PQKeySignature.
/// let mut tx = publish_key("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &[7; 1312])?;
/// tx["SigningPubKey"] = json!("0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020");
/// assert!(check_pq_key_set(&tx).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] naming the rule broken, or for a
/// transaction that is not a `PQKeySet`; [`CoreError::InvalidHex`] for a field
/// that is not hex.
pub fn check_pq_key_set(tx: &Value) -> Result<(), CoreError> {
    let malformed = |m: &str| Err(CoreError::ValidationError(format!("PQKeySet: {m} (temMALFORMED)")));
    if tx.get("TransactionType").and_then(Value::as_str) != Some(TRANSACTION_TYPE) {
        return Err(CoreError::ValidationError("not a PQKeySet".into()));
    }
    let key = hex_field(tx, "PQPublicKey")?;
    let signature = hex_field(tx, "PQKeySignature")?;
    if key.is_some() == tx.get("PQKeyID").is_some() {
        return malformed("exactly one of PQPublicKey and PQKeyID is required");
    }
    let Some(key) = key else {
        if signature.is_some() {
            return malformed("PQKeySignature without PQPublicKey");
        }
        return Ok(());
    };
    let Some(raw) = pq_key::key_form_public_key(&key) else {
        return malformed("PQPublicKey is not a key form (F0 02 and a 1312-byte key)");
    };
    if let Some(signature) = signature {
        if signature.len() != SIGNATURE_LEN {
            return malformed("PQKeySignature is not 2420 bytes");
        }
        return Ok(());
    }
    let reference = pq_key::account_reference(&pq_key::key_id(raw)?);
    if hex_field(tx, "SigningPubKey")?.as_deref() != Some(&reference[..]) {
        return malformed("the key signs neither the transaction nor PQKeySignature");
    }
    Ok(())
}

/// Proof (a): sign the publishing `PQKeySet` `tx` with the key it
/// publishes, by the reference to that key (`SigningPubKey` = `F1` ‖ key id;
/// [`AccountReference`]). The `Account` must be the key's own account (whose
/// master key it is) or one whose regular key it is.
///
/// ```
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::transaction::pq_key_set;
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Dilithium))?;
/// let mut tx = pq_key_set::publish_key(&keys.classic_address(), keys.public_key())?;
/// tx["Fee"] = serde_json::json!("1324");
/// tx["Sequence"] = serde_json::json!(1);
/// let signed = pq_key_set::sign_with_published_key(&tx, &keys)?;
/// assert_eq!(signed["SigningPubKey"].as_str().map(str::len), Some(42)); // 21 bytes
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `tx` is not a `PQKeySet` that publishes
/// `key`'s public key; the errors of
/// [`sign_transaction`].
pub fn sign_with_published_key<K: SigningKey + ?Sized>(
    tx: &Value,
    key: &K,
) -> Result<Value, CoreError> {
    published_by(tx, SigningKey::public_key(key))?;
    sign_transaction(tx, &AccountReference::new(KeyRef(key))?)
}

/// What a `PQKeySignature` signs (proof (b)): `"SMT\0"` ‖ the transaction's
/// signed fields (without `TxnSignature`, `Signers`, `PQKeySignature`) ‖ the
/// 20-byte `Account` (`buildMultiSigningData` with
/// `signingPrefix(Transaction, true, rules)`, `STTx.cpp:316-324`,
/// `Sign.cpp:54-73, 133-147`). These are the bytes `Account` would sign as
/// its own multi-signer. Every field they cover, the sender's
/// `SigningPubKey`, `Fee` and `Sequence` among them, must be final.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::codec::encode_for_signing;
/// use xrpl_core::transaction::pq_key_set::{pq_key_signature_data, publish_key};
/// use xrpl_core::types::AccountId;
///
/// let account = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
/// let mut tx = publish_key(account, &[7; 1312])?;
/// tx["Fee"] = json!("1324");
/// tx["Sequence"] = json!(4);
/// tx["SigningPubKey"] = json!("0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020");
/// let data = pq_key_signature_data(&tx)?;
/// assert!(data.starts_with(b"SMT\0"));
/// assert_eq!(data[4..data.len() - 20], encode_for_signing(&tx)?[4..]);
/// assert!(data.ends_with(AccountId::from_address(account)?.as_bytes()));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `tx` is not a `PQKeySet` or lacks its
/// `Account`, `SigningPubKey`, `Fee` or `Sequence`; the codec's errors.
pub fn pq_key_signature_data(tx: &Value) -> Result<Vec<u8>, CoreError> {
    let invalid = |m: &str| CoreError::ValidationError(format!("PQKeySet: {m}"));
    if tx.get("TransactionType").and_then(Value::as_str) != Some(TRANSACTION_TYPE) {
        return Err(invalid("a PQKeySignature is on a PQKeySet only"));
    }
    for field in ["SigningPubKey", "Fee", "Sequence"] {
        if tx.get(field).is_none_or(Value::is_null) {
            return Err(invalid(&format!(
                "set {field} before the key signs PQKeySignature: it covers it"
            )));
        }
    }
    let account = tx
        .get("Account")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("no Account"))?;
    let id = decode_account_id(account)?;
    let fields = encode_for_signing(tx)?;
    let mut data = b"SMT\0".to_vec();
    data.extend_from_slice(fields.get(4..).unwrap_or_default());
    data.extend_from_slice(&id);
    Ok(data)
}

/// Proof (b): `tx` with its `PQKeySignature` set: `key`, the key `tx`
/// publishes, signs [`pq_key_signature_data`]. The sender then signs the
/// transaction as usual, with any key it may sign with; `PQKeySignature` is
/// not a signing field, so the two signatures do not cover each other, but
/// the sender's `SigningPubKey` must be set first.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{sign_transaction, verify_transaction, KeyType, Keypair, Seed};
/// use xrpl_core::transaction::pq_key_set;
///
/// // A secp256k1 account publishes an ML-DSA-44 key it holds.
/// let sender = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let pq = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Dilithium))?;
/// let mut tx = pq_key_set::publish_key(&sender.classic_address(), pq.public_key())?;
/// tx["Fee"] = json!("1324");
/// tx["Sequence"] = json!(9);
/// tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
/// let proven = pq_key_set::add_pq_key_signature(&tx, &pq)?;
/// let signed = sign_transaction(&proven, &sender)?;
/// assert!(verify_transaction(&signed)?); // both signatures
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `tx` is not a `PQKeySet` that publishes
/// `key`'s public key; the errors of [`pq_key_signature_data`]; the key's own
/// errors.
pub fn add_pq_key_signature<K: SigningKey + ?Sized>(
    tx: &Value,
    key: &K,
) -> Result<Value, CoreError> {
    published_by(tx, SigningKey::public_key(key))?;
    let data = pq_key_signature_data(tx)?;
    with_pq_key_signature(tx, &sign_with(key, &data)?)
}

/// [`add_pq_key_signature`] with an [`AsyncSigningKey`] (a remote key),
/// whose signature is checked against its public key before it is set.
///
/// ```
/// # use serde_json::json;
/// # use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// # use xrpl_core::transaction::pq_key_set;
/// # async fn run() -> Result<(), xrpl_core::CoreError> {
/// let pq = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Dilithium))?;
/// let mut tx = pq_key_set::publish_key("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", pq.public_key())?;
/// tx["Fee"] = json!("1324");
/// tx["Sequence"] = json!(9);
/// tx["SigningPubKey"] = json!("030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435");
/// let proven = pq_key_set::add_pq_key_signature_async(&tx, &pq).await?;
/// assert_eq!(proven["PQKeySignature"].as_str().map(str::len), Some(4840));
/// # Ok(())
/// # }
/// # fn block_on<F: core::future::Future>(f: F) -> F::Output {
/// #     use core::task::{Context, Poll, Waker};
/// #     let mut f = core::pin::pin!(f);
/// #     loop {
/// #         if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
/// #             return v;
/// #         }
/// #     }
/// # }
/// # block_on(run()).unwrap();
/// ```
///
/// # Errors
///
/// As [`add_pq_key_signature`], and [`CoreError::SigningKeyFailed`] for a
/// signature that does not verify.
pub async fn add_pq_key_signature_async<K: AsyncSigningKey + ?Sized>(
    tx: &Value,
    key: &K,
) -> Result<Value, CoreError> {
    published_by(tx, AsyncSigningKey::public_key(key))?;
    let data = pq_key_signature_data(tx)?;
    with_pq_key_signature(tx, &sign_with_async(key, &data).await?)
}

/// Whether a `PQKeySet`'s `PQKeySignature` is the published key's over
/// [`pq_key_signature_data`] (`STTx.cpp:316-324`). `verify_transaction` and
/// `verify_transaction_with_keys` check it with the transaction's own
/// signature; this checks it alone. A `PQKeySignature` without a well-formed
/// `PQPublicKey` is `Ok(false)` (`xrpld` refuses that transaction as
/// malformed).
///
/// ```
/// # use serde_json::json;
/// # use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// # use xrpl_core::transaction::pq_key_set;
/// let pq = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Dilithium))?;
/// let mut tx = pq_key_set::publish_key("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", pq.public_key())?;
/// tx["Fee"] = json!("1324");
/// tx["Sequence"] = json!(9);
/// tx["SigningPubKey"] = json!("030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435");
/// let mut proven = pq_key_set::add_pq_key_signature(&tx, &pq)?;
/// assert!(pq_key_set::verify_pq_key_signature(&proven)?);
/// proven["Sequence"] = json!(10); // changed after the key signed
/// assert!(!pq_key_set::verify_pq_key_signature(&proven)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a transaction with no `PQKeySignature`;
/// the errors of [`pq_key_signature_data`]; [`CoreError::InvalidHex`].
pub fn verify_pq_key_signature(tx: &Value) -> Result<bool, CoreError> {
    if tx.get("PQKeySignature").is_none() {
        return Err(CoreError::ValidationError(
            "PQKeySet: no PQKeySignature".into(),
        ));
    }
    pq_key_signature_valid(tx, &mut Verifier::for_transaction(tx, None))
}

/// The `PQKeySignature` check of `STTx::checkSign`, with the key `verifier`
/// holds for `tx`.
pub(crate) fn pq_key_signature_valid(
    tx: &Value,
    verifier: &mut Verifier<'_>,
) -> Result<bool, CoreError> {
    let Some(key) = verifier.published_key() else {
        return Ok(false);
    };
    let Some(signature) = hex_field(tx, "PQKeySignature")? else {
        return Ok(false);
    };
    verify_signing_data(key, &pq_key_signature_data(tx)?, &signature)
}

/// Refuse `tx` unless it is a `PQKeySet` that publishes `public_key`.
fn published_by(tx: &Value, public_key: &[u8]) -> Result<(), CoreError> {
    let form = hex_field(tx, "PQPublicKey")?;
    let published = form.as_deref().and_then(pq_key::key_form_public_key);
    if tx.get("TransactionType").and_then(Value::as_str) != Some(TRANSACTION_TYPE)
        || published != Some(public_key)
    {
        return Err(CoreError::ValidationError(
            "PQKeySet: the transaction does not publish this key (PQPublicKey is not the key \
             form of the signing key)"
                .into(),
        ));
    }
    Ok(())
}

fn with_pq_key_signature(tx: &Value, signature: &[u8]) -> Result<Value, CoreError> {
    let mut tx = tx.clone();
    tx.as_object_mut()
        .ok_or_else(|| CoreError::ValidationError("a transaction is a JSON object".into()))?
        .insert(
            "PQKeySignature".into(),
            Value::String(hex::encode_upper(signature)),
        );
    Ok(tx)
}

/// A hex field's bytes, if present.
fn hex_field(tx: &Value, name: &str) -> Result<Option<Vec<u8>>, CoreError> {
    match tx.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let text = v.as_str().ok_or_else(|| {
                CoreError::ValidationError(format!("PQKeySet: {name} must be a hex string"))
            })?;
            hex::decode(text)
                .map(Some)
                .map_err(|e| CoreError::InvalidHex(format!("{name}: {e}")))
        }
    }
}

/// A borrowed key, so that [`AccountReference`] can wrap a `&K` for an
/// unsized `K`.
struct KeyRef<'a, K: ?Sized>(&'a K);

impl<K: SigningKey + ?Sized> SigningKey for KeyRef<'_, K> {
    fn public_key(&self) -> &[u8] {
        self.0.public_key()
    }

    fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.0.sign_signing_data(data)
    }

    fn verifying_key(&self) -> &[u8] {
        self.0.verifying_key()
    }
}
