//! Co-signing a transaction as its **sponsor** (the `Sponsorship`
//! amendment): the `SponsorSignature` with which the account named in the
//! transaction's `Sponsor` field agrees to pay its fee or reserve. With the
//! sponsor's signature, `xrpld` needs no `Sponsorship` entry between the two
//! accounts (`Transactor.cpp:425-433` at XRPLF's `xrplf/quantum`
//! `683bd971f0`), and checks the signature against the sponsor's account as
//! it checks any other: master key, regular key or signer list
//! (`Transactor.cpp:1069-1082`).
//!
//! The sponsor signs the transaction's signed fields (every field but
//! `TxnSignature`, `Signers`, `SponsorSignature` and the other signatures),
//! so the sender fills in **everything** first, `Sponsor`, `Fee`,
//! `Sequence` and its own `SigningPubKey` among them, as for a `LoanSet`'s
//! counterparty ([`loan`](super::loan)). The prefix depends on
//! `fixCleanup3_4_0` ([`SigningRules`]; `signingPrefix`, `Sign.cpp:54-73`):
//!
//! | | single signature | each multi-signature |
//! |---|---|---|
//! | with `fixCleanup3_4_0` ([`SigningRules::Current`]) | `"SPN\0"` | `"SPM\0"`, then the signer's account ID |
//! | before it ([`SigningRules::BeforeFixCleanup3_4_0`]) | `"STX\0"` | `"SMT\0"`, then the signer's account ID |
//!
//! A sponsor that signs through its signer list multi-signs: each member
//! signs with [`sign_for_sponsor`] (the prefix, the signed fields and the
//! member's own account ID), and [`add_sponsor_signers`] puts the
//! signatures in `SponsorSignature.Signers`, in account-ID order. Each
//! multi-signer of a `SponsorSignature` adds one base fee to the
//! transaction's cost ([`cost`](super::cost)), which the sender sets before
//! anyone signs.
//!
//! With the `pq` feature the sponsor may sign with an ML-DSA-44 key, and by
//! account reference (`crypto::pq_key::AccountReference`),
//! as any signature object of a transaction may (`STTx.cpp:336-341`).
//!
//! ```
//! use serde_json::json;
//! use xrpl_core::crypto::{sign_transaction, Keypair, Seed};
//! use xrpl_core::transaction::loan::SigningRules;
//! use xrpl_core::transaction::sponsor;
//!
//! let sender = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
//! let sponsor_keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
//! let tx = json!({"TransactionType": "AccountSet", "Account": sender.classic_address(),
//!     "Sponsor": sponsor_keys.classic_address(), "Fee": "10", "Sequence": 3,
//!     "SigningPubKey": hex::encode_upper(sender.public_key())});
//! let cosigned = sponsor::sign_as_sponsor(&tx, &sponsor_keys, SigningRules::Current)?;
//! assert!(sponsor::verify_sponsor_signature(&cosigned, SigningRules::Current)?);
//! let signed = sign_transaction(&cosigned, &sender)?;
//! assert!(sponsor::verify_sponsor_signature(&signed, SigningRules::Current)?);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use super::loan::SigningRules;
use crate::address::decode_account_id;
use crate::codec::encode_for_signing;
use crate::crypto::signing_key::{checked_public_key, sign_with, sign_with_async};
use crate::crypto::verifier::Verifier;
use crate::crypto::{AsyncSigningKey, SigningKey, MAX_MULTISIGNERS};
use crate::transaction::models::Signer;
use crate::CoreError;
use serde_json::{json, Map, Value};

/// The prefix of a single sponsor signature under `rules`
/// (`HashPrefix::SponsorTxSign`, `"SPN\0"`, or `TxSign` before the fix).
///
/// ```
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor::single_signing_prefix;
///
/// assert_eq!(single_signing_prefix(SigningRules::Current), *b"SPN\0");
/// assert_eq!(single_signing_prefix(SigningRules::BeforeFixCleanup3_4_0), *b"STX\0");
/// ```
#[must_use]
pub const fn single_signing_prefix(rules: SigningRules) -> [u8; 4] {
    match rules {
        SigningRules::BeforeFixCleanup3_4_0 => *b"STX\0",
        _ => *b"SPN\0",
    }
}

/// The prefix of each multi-signature of a sponsor under `rules`
/// (`HashPrefix::SponsorTxMultiSign`, `"SPM\0"`, or `TxMultiSign` before the
/// fix).
///
/// ```
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor::multi_signing_prefix;
///
/// assert_eq!(multi_signing_prefix(SigningRules::Current), *b"SPM\0");
/// assert_eq!(multi_signing_prefix(SigningRules::BeforeFixCleanup3_4_0), *b"SMT\0");
/// ```
#[must_use]
pub const fn multi_signing_prefix(rules: SigningRules) -> [u8; 4] {
    match rules {
        SigningRules::BeforeFixCleanup3_4_0 => *b"SMT\0",
        _ => *b"SPM\0",
    }
}

/// The transaction's signed fields, without a prefix.
fn signed_fields(tx: &Value) -> Result<Vec<u8>, CoreError> {
    let data = encode_for_signing(tx)?;
    // encode_for_signing writes "STX\0" and then the fields.
    Ok(data.get(4..).unwrap_or_default().to_vec())
}

/// Refuse a transaction that is not ready for its sponsor's signature.
fn check_ready(tx: &Value) -> Result<(), CoreError> {
    let invalid = |m: &str| Err(CoreError::ValidationError(format!("SponsorSignature: {m}")));
    let Some(obj) = tx.as_object() else {
        return invalid("a transaction is a JSON object");
    };
    if !obj.get("Sponsor").is_some_and(Value::is_string) {
        return invalid("the transaction names no Sponsor");
    }
    for (field, why) in [
        (
            "SigningPubKey",
            "the sender's public key, or \"\" if it will multi-sign",
        ),
        ("Fee", "autofill"),
        ("Sequence", "autofill; 0 with a TicketSequence"),
    ] {
        if obj.get(field).is_none_or(Value::is_null) {
            return invalid(&format!(
                "set {field} ({why}) before the sponsor signs: its signature covers it"
            ));
        }
    }
    Ok(())
}

/// What a single sponsor signature covers: the prefix of `rules` (`"SPN\0"`
/// under [`SigningRules::Current`]) and the transaction's signed fields. For
/// a remote signer that signs raw XRPL signing data; [`sign_as_sponsor`]
/// does it all with a local key.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::codec::encode_for_signing;
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor::sponsor_signing_data;
///
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
///     "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "10", "Sequence": 3,
///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
/// let data = sponsor_signing_data(&tx, SigningRules::Current)?;
/// assert_eq!(&data[..4], b"SPN\0");
/// assert_eq!(data[4..], encode_for_signing(&tx)?[4..]);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `tx` names no `Sponsor` or lacks its
/// `SigningPubKey`, `Fee` or `Sequence`; the codec's errors for a transaction
/// that does not encode.
pub fn sponsor_signing_data(tx: &Value, rules: SigningRules) -> Result<Vec<u8>, CoreError> {
    check_ready(tx)?;
    let mut data = single_signing_prefix(rules).to_vec();
    data.extend_from_slice(&signed_fields(tx)?);
    Ok(data)
}

/// Sign `tx` as its sponsor with a single key (the sponsor's master key or
/// regular key; with the `pq` feature, possibly a
/// `crypto::pq_key::AccountReference`): returns
/// the transaction with its `SponsorSignature` set to `{SigningPubKey,
/// TxnSignature}`; `tx` is left as it was. The sender signs the result as
/// usual; the two signatures do not cover each other, so either may come
/// first.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{Keypair, Seed};
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor;
///
/// let sponsor_keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
///     "Sponsor": sponsor_keys.classic_address(), "Fee": "10", "Sequence": 3,
///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
/// let cosigned = sponsor::sign_as_sponsor(&tx, &sponsor_keys, SigningRules::Current)?;
/// assert_eq!(cosigned["SponsorSignature"]["SigningPubKey"],
///     hex::encode_upper(sponsor_keys.public_key()));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// The errors of [`sponsor_signing_data`];
/// [`CoreError::ValidationError`] if the `SponsorSignature` is already
/// multi-signed; and the key's own errors.
pub fn sign_as_sponsor<K: SigningKey + ?Sized>(
    tx: &Value,
    key: &K,
    rules: SigningRules,
) -> Result<Value, CoreError> {
    let data = sponsor_signing_data(tx, rules)?;
    let public_key = checked_public_key(SigningKey::public_key(key))?;
    let signature = sign_with(key, &data)?;
    with_single_signature(tx, public_key, &signature)
}

/// [`sign_as_sponsor`] with an [`AsyncSigningKey`] (a remote key), whose
/// signature is checked against its verifying key before it is set.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor;
///
/// # async fn run() -> Result<(), xrpl_core::CoreError> {
/// # use xrpl_core::crypto::{Keypair, Seed};
/// let sponsor_keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
///     "Sponsor": sponsor_keys.classic_address(), "Fee": "10", "Sequence": 3,
///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
/// let cosigned = sponsor::sign_as_sponsor_async(&tx, &sponsor_keys, SigningRules::Current).await?;
/// assert!(sponsor::verify_sponsor_signature(&cosigned, SigningRules::Current)?);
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
/// As [`sign_as_sponsor`], and [`CoreError::SigningKeyFailed`] for a
/// signature that does not verify.
pub fn sign_as_sponsor_async<'a, K: AsyncSigningKey + ?Sized>(
    tx: &'a Value,
    key: &'a K,
    rules: SigningRules,
) -> impl core::future::Future<Output = Result<Value, CoreError>> + 'a {
    // Encoded now, with the definitions active at the call.
    let prepared = sponsor_signing_data(tx, rules)
        .and_then(|data| Ok((data, checked_public_key(AsyncSigningKey::public_key(key))?)));
    async move {
        let (data, public_key) = prepared?;
        let signature = sign_with_async(key, &data).await?;
        with_single_signature(tx, public_key, &signature)
    }
}

/// `tx` with `SponsorSignature` set to one key's signature.
fn with_single_signature(
    tx: &Value,
    public_key: &[u8],
    signature: &[u8],
) -> Result<Value, CoreError> {
    if tx
        .get("SponsorSignature")
        .and_then(Value::as_object)
        .is_some_and(|s| s.contains_key("Signers"))
    {
        return Err(CoreError::ValidationError(
            "SponsorSignature: already multi-signed (Signers); a sponsor signs once, either way"
                .into(),
        ));
    }
    let mut tx = tx.clone();
    let obj = tx
        .as_object_mut()
        .ok_or_else(|| CoreError::ValidationError("a transaction is a JSON object".into()))?;
    obj.insert(
        "SponsorSignature".into(),
        json!({
            "SigningPubKey": hex::encode_upper(public_key),
            "TxnSignature": hex::encode_upper(signature),
        }),
    );
    Ok(tx)
}

/// What one multi-signature of a sponsor covers: the multi-signing prefix
/// of `rules` (`"SPM\0"` under [`SigningRules::Current`]), the
/// transaction's signed fields, and the 20-byte account ID of `signer`, the
/// member of the sponsor's signer list who signs (`buildMultiSigningData`
/// with `signingPrefix(Sponsor, true, rules)`, `Sign.cpp:54-73, 133-147`;
/// `STTx::checkMultiSign`, `STTx.cpp:717-739` at `683bd971f0`). For a remote
/// signer; [`sign_for_sponsor`] does it all with a local key.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::codec::encode_for_signing;
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor::sponsor_multisigning_data;
/// use xrpl_core::types::AccountId;
///
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
///     "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "30", "Sequence": 3,
///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
/// let member = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
/// let data = sponsor_multisigning_data(&tx, member, SigningRules::Current)?;
/// assert_eq!(&data[..4], b"SPM\0");
/// assert_eq!(data[4..data.len() - 20], encode_for_signing(&tx)?[4..]);
/// assert!(data.ends_with(AccountId::from_address(member)?.as_bytes()));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`sponsor_signing_data`], and an address error
/// ([`CoreError::InvalidAddress`], `InvalidBase58` or `InvalidChecksum`) for
/// a `signer` that is not a classic address.
pub fn sponsor_multisigning_data(
    tx: &Value,
    signer: &str,
    rules: SigningRules,
) -> Result<Vec<u8>, CoreError> {
    check_ready(tx)?;
    let id = decode_account_id(signer)?;
    let fields = signed_fields(tx)?;
    let mut data = Vec::with_capacity(4 + fields.len() + 20);
    data.extend_from_slice(&multi_signing_prefix(rules));
    data.extend_from_slice(&fields);
    data.extend_from_slice(&id);
    Ok(data)
}

/// Sign `tx` for a sponsor that signs through its signer list, as `signer`,
/// a member of that list, with `key` (`signer`'s master key or regular key:
/// any key type, an ML-DSA-44 or UOV key by account reference included):
/// one of the `Signers` of the `SponsorSignature`. Collect enough of them
/// to meet the list's quorum, then combine them with
/// [`add_sponsor_signers`].
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{Keypair, Seed};
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor;
///
/// // The sponsor (rU6K7…) signs through its signer list; Carol and Dave are on it.
/// let carol = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let dave = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// let mut tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "30", "Sequence": 3,
///     "SigningPubKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020"});
/// let rules = SigningRules::Current;
/// let signatures = vec![
///     sponsor::sign_for_sponsor(&tx, &carol.classic_address(), &carol, rules)?,
///     sponsor::sign_for_sponsor(&tx, &dave.classic_address(), &dave, rules)?,
/// ];
/// sponsor::add_sponsor_signers(&mut tx, signatures)?;
/// assert_eq!(tx["SponsorSignature"]["Signers"].as_array().map(Vec::len), Some(2));
/// assert!(sponsor::verify_sponsor_signature(&tx, rules)?);
/// assert!(!sponsor::verify_sponsor_signature(&tx, SigningRules::BeforeFixCleanup3_4_0)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// The errors of [`sponsor_multisigning_data`], and the key's own
/// ([`CoreError::SigningKeyFailed`] for a public key the XRP Ledger does not
/// take).
pub fn sign_for_sponsor<K: SigningKey + ?Sized>(
    tx: &Value,
    signer: &str,
    key: &K,
    rules: SigningRules,
) -> Result<Signer, CoreError> {
    let data = sponsor_multisigning_data(tx, signer, rules)?;
    let public_key = checked_public_key(SigningKey::public_key(key))?;
    let signature = sign_with(key, &data)?;
    Ok(Signer::new(
        signer,
        hex::encode_upper(public_key),
        hex::encode_upper(signature),
    ))
}

/// [`sign_for_sponsor`] with an [`AsyncSigningKey`] (a remote key), whose
/// signature is checked against its verifying key.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor;
///
/// # async fn run() -> Result<(), xrpl_core::CoreError> {
/// # use xrpl_core::crypto::{Keypair, Seed};
/// // Carol, on the sponsor's signer list; a Keypair stands in for a remote key.
/// let carol = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let mut tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "20", "Sequence": 3,
///     "SigningPubKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020"});
/// let rules = SigningRules::Current;
/// let signature = sponsor::sign_for_sponsor_async(&tx, &carol.classic_address(), &carol, rules).await?;
/// sponsor::add_sponsor_signers(&mut tx, vec![signature])?;
/// assert!(sponsor::verify_sponsor_signature(&tx, rules)?);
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
/// As [`sign_for_sponsor`], and [`CoreError::SigningKeyFailed`] for a
/// signature that does not verify.
pub fn sign_for_sponsor_async<'a, K: AsyncSigningKey + ?Sized>(
    tx: &'a Value,
    signer: &'a str,
    key: &'a K,
    rules: SigningRules,
) -> impl core::future::Future<Output = Result<Signer, CoreError>> + 'a {
    // Encoded now, with the definitions active at the call.
    let prepared = sponsor_multisigning_data(tx, signer, rules)
        .and_then(|data| Ok((data, checked_public_key(AsyncSigningKey::public_key(key))?)));
    async move {
        let (data, public_key) = prepared?;
        let signature = sign_with_async(key, &data).await?;
        Ok(Signer::new(
            signer,
            hex::encode_upper(public_key),
            hex::encode_upper(signature),
        ))
    }
}

/// Put `signers` ([`sign_for_sponsor`]) into the transaction's multi-signed
/// `SponsorSignature`, in ascending account-ID order (as `xrpld` requires;
/// the order of addresses as text differs). Signers already there are
/// kept, so signatures can be gathered in several rounds; each account may
/// sign once, and there may be 1 to 32 in all. The result is
/// `{"Signers": [{"Signer": {Account, SigningPubKey, TxnSignature}}, …]}`,
/// with no `SigningPubKey` or `TxnSignature` of its own: an empty or absent
/// `SigningPubKey` is what makes `xrpld` read it as multi-signed
/// (`STTx::checkSign`, `STTx.cpp:280-298` at `683bd971f0`).
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{Keypair, Seed};
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor;
///
/// let carol = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let mut tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "20", "Sequence": 3,
///     "SigningPubKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020"});
/// let signature = sponsor::sign_for_sponsor(&tx, &carol.classic_address(), &carol, SigningRules::Current)?;
/// sponsor::add_sponsor_signers(&mut tx, vec![signature.clone()])?;
/// assert_eq!(tx["SponsorSignature"]["Signers"][0]["Signer"]["Account"], carol.classic_address());
/// assert!(sponsor::add_sponsor_signers(&mut tx, vec![signature]).is_err()); // Carol twice
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `tx` names no `Sponsor`, its
/// `SponsorSignature` is single-signed or its `Signers` do not parse, an
/// account appears twice, or there would be no signers or more than 32; an
/// address error for a signer's account that is not a classic address.
pub fn add_sponsor_signers(tx: &mut Value, signers: Vec<Signer>) -> Result<(), CoreError> {
    let invalid = |m: String| CoreError::ValidationError(format!("SponsorSignature: {m}"));
    if !tx.get("Sponsor").is_some_and(Value::is_string) {
        return Err(invalid("the transaction names no Sponsor".into()));
    }
    let mut all: Vec<Signer> = Vec::new();
    if let Some(existing) = tx.get("SponsorSignature").and_then(Value::as_object) {
        if is_single_signed(existing) {
            return Err(invalid(
                "already single-signed; a sponsor signs once, either way".into(),
            ));
        }
        for entry in existing
            .get("Signers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let signer = entry.get("Signer").cloned().unwrap_or(Value::Null);
            all.push(serde_json::from_value(signer).map_err(|e| invalid(format!("Signers: {e}")))?);
        }
    }
    all.extend(signers);
    if all.is_empty() || all.len() > MAX_MULTISIGNERS {
        return Err(invalid(format!(
            "a multi-signed SponsorSignature has 1 to {MAX_MULTISIGNERS} signers, got {}",
            all.len()
        )));
    }
    let mut keyed = all
        .into_iter()
        .map(|s| Ok((decode_account_id(&s.account)?, s)))
        .collect::<Result<Vec<_>, CoreError>>()?;
    keyed.sort_by_key(|(id, _)| *id);
    if keyed
        .windows(2)
        .any(|w| matches!(w, [(x, _), (y, _)] if x == y))
    {
        return Err(invalid("an account signs a SponsorSignature once".into()));
    }
    let wrapped = keyed
        .into_iter()
        .map(|(_, s)| serde_json::to_value(s).map(|v| json!({ "Signer": v })))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| CoreError::CodecError(e.to_string()))?;
    tx.as_object_mut()
        .ok_or_else(|| CoreError::ValidationError("a transaction is a JSON object".into()))?
        .insert("SponsorSignature".into(), json!({ "Signers": wrapped }));
    Ok(())
}

/// Whether a `SponsorSignature` object holds a single signature (a
/// `TxnSignature`, or a non-empty `SigningPubKey`).
fn is_single_signed(signature: &Map<String, Value>) -> bool {
    signature.contains_key("TxnSignature")
        || signature
            .get("SigningPubKey")
            .and_then(Value::as_str)
            .is_some_and(|k| !k.is_empty())
}

/// Whether the transaction's `SponsorSignature` is one `xrpld` accepts under
/// `rules` (`STTx::checkSign`, `STTx.cpp:336-341`): a single signature over
/// [`sponsor_signing_data`], or 1 to 32 multi-signatures in strictly
/// ascending account-ID order, each over the multi-signing prefix, the
/// signed fields and the signer's account ID. A transaction without a
/// `SponsorSignature` is `Ok(false)`. Whether the key may sign for the
/// sponsor is the ledger's to say.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{Keypair, Seed};
/// use xrpl_core::transaction::loan::SigningRules;
/// use xrpl_core::transaction::sponsor;
///
/// let sponsor_keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
///     "Sponsor": sponsor_keys.classic_address(), "Fee": "10", "Sequence": 3,
///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
/// assert!(!sponsor::verify_sponsor_signature(&tx, SigningRules::Current)?);
/// let mut cosigned = sponsor::sign_as_sponsor(&tx, &sponsor_keys, SigningRules::Current)?;
/// assert!(sponsor::verify_sponsor_signature(&cosigned, SigningRules::Current)?);
/// cosigned["Fee"] = json!("11"); // changed after the sponsor signed
/// assert!(!sponsor::verify_sponsor_signature(&cosigned, SigningRules::Current)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a `SponsorSignature` that is not an
/// object or has fields of the wrong type, or (with the `pq` feature) one
/// signed by account reference, whose key this function cannot find (use
/// `crypto::verify_transaction_with_keys`);
/// the codec's errors for a transaction that does not encode; an address
/// error for a signer's account; [`CoreError::InvalidHex`] for a key or
/// signature that is not hex.
pub fn verify_sponsor_signature(tx: &Value, rules: SigningRules) -> Result<bool, CoreError> {
    let mut verifier = Verifier::plain();
    let ok = sponsor_signature_valid(tx, rules, &mut verifier)?;
    verifier.finish(ok)
}

/// [`verify_sponsor_signature`] with `verifier`.
pub(crate) fn sponsor_signature_valid(
    tx: &Value,
    rules: SigningRules,
    verifier: &mut Verifier<'_>,
) -> Result<bool, CoreError> {
    let invalid = |m: &str| CoreError::ValidationError(format!("SponsorSignature: {m}"));
    let sponsor = match tx.get("SponsorSignature") {
        None | Some(Value::Null) => return Ok(false),
        Some(v) => v.as_object().ok_or_else(|| invalid("must be an object"))?,
    };
    let text = |v: Option<&Value>, name: &str| -> Result<Option<String>, CoreError> {
        match v {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(invalid(&format!("{name} must be a hex string"))),
        }
    };
    let fields = signed_fields(tx)?;
    let public_key = text(sponsor.get("SigningPubKey"), "SigningPubKey")?.unwrap_or_default();
    let signature = text(sponsor.get("TxnSignature"), "TxnSignature")?;
    let signers = match sponsor.get("Signers") {
        None => None,
        Some(v) => Some(
            v.as_array()
                .ok_or_else(|| invalid("Signers must be an array"))?,
        ),
    };
    if !public_key.is_empty() {
        let (Some(signature), None) = (signature, signers) else {
            return Ok(false);
        };
        let mut data = single_signing_prefix(rules).to_vec();
        data.extend_from_slice(&fields);
        return verifier.verify_hex(&public_key, &data, &signature);
    }
    let Some(signers) = signers.filter(|s| signature.is_none() && !s.is_empty()) else {
        return Ok(false);
    };
    if signers.len() > MAX_MULTISIGNERS {
        return Ok(false);
    }
    let mut start = multi_signing_prefix(rules).to_vec();
    start.extend_from_slice(&fields);
    let mut previous: Option<[u8; 20]> = None;
    let mut all = true;
    for entry in signers {
        let signer = entry.get("Signer").unwrap_or(entry);
        let field = |name: &str| {
            signer
                .get(name)
                .and_then(Value::as_str)
                .ok_or_else(|| invalid(&format!("a signer's {name} is missing or not a string")))
        };
        let id = decode_account_id(field("Account")?)?;
        if previous.is_some_and(|p| p >= id) {
            return Ok(false);
        }
        previous = Some(id);
        let mut data = start.clone();
        data.extend_from_slice(&id);
        let key = field("SigningPubKey")?;
        all &= !key.is_empty() && verifier.verify_hex(key, &data, field("TxnSignature")?)?;
    }
    Ok(all)
}
