//! A transaction signed by a passkey: a WebAuthn assertion in a
//! `PasskeySignature`, as `xrpld` 5f17c29 (AlphaNet) takes it behind its
//! `Passkey` amendment (the `passkey` feature).
//!
//! The transaction's `SigningPubKey` is the passkey's P-256 key
//! ([`crypto::p256`](crate::crypto::p256)), and in place of a `TxnSignature`
//! it carries a `PasskeySignature` object (`STTx.cpp:676-722`):
//!
//! - `PasskeyID`: the credential ID (xrpld does not read it);
//! - `AuthenticatorData`: the authenticator's data;
//! - `ClientDataJSON`: the browser's client data, whose `type` is
//!   `"webauthn.get"` and whose `challenge` is the base64url of the
//!   **whole** signing data (`STX\0` and the fields, not a hash);
//! - `Signature`: ECDSA over SHA-256 of `AuthenticatorData ‖
//!   SHA-256(ClientDataJSON)`, DER, S low.
//!
//! The flow with a real passkey (its key never leaves the authenticator):
//!
//! 1. [`challenge`]: the transaction with the passkey's `SigningPubKey`, and
//!    its challenge;
//! 2. `navigator.credentials.get({publicKey: {challenge, …}})` in the
//!    browser, which answers with an [`Assertion`];
//! 3. [`with_assertion`]: the transaction with its `PasskeySignature`. S is
//!    made low here: an authenticator does not do it, and about half its
//!    signatures have a high S, which xrpld refuses.
//!
//! [`sign_with_passkey`] does all three with a P-256 key the SDK holds (a
//! software authenticator: tests, drills).
//!
//! ```
//! use serde_json::json;
//! use xrpl_core::address::{decode_seed, KeyType};
//! use xrpl_core::codec::definitions::Definitions;
//! use xrpl_core::crypto::{verify_transaction, Keypair, Seed};
//! use xrpl_core::transaction::passkey::{self, Authenticator};
//!
//! let (bytes, _) = decode_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
//! let seed = Seed::from_bytes(bytes, KeyType::P256);
//! let keys = Keypair::from_seed(&seed)?;
//! let tx = json!({"TransactionType": "Payment", "Account": keys.classic_address(),
//!     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1000000",
//!     "Fee": "20", "Sequence": 1, "NetworkID": 24100});
//! // PasskeySignature is AlphaNet's field: its numbering.
//! Definitions::alphanet().scope(|| -> Result<(), xrpl_core::CoreError> {
//!     let authenticator = Authenticator {
//!         rp_id: "wallet.example",
//!         origin: "https://wallet.example",
//!         credential_id: &[1, 2, 3, 4],
//!         counter: 1,
//!     };
//!     let signed = passkey::sign_with_passkey(&tx, &keys, &authenticator)?;
//!     assert!(signed.get("TxnSignature").is_none());
//!     assert!(verify_transaction(&signed)?);
//!     Ok(())
//! })?;
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! **The client data, read strictly.** xrpld reads `ClientDataJSON` with its
//! lenient JSON reader (comments, text after the object, a string cut at
//! `\u0000`). The SDK reads it as strict JSON with no key twice, no
//! `\u0000`, no number and no nesting deeper than 25: whatever the SDK
//! accepts, xrpld accepts. A browser writes nothing the SDK refuses.

use crate::crypto::p256;
use crate::crypto::signing::single_signing_data;
use crate::crypto::signing_key::sign_with;
use crate::crypto::SigningKey;
use crate::CoreError;
use core::fmt;
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// The authenticator data's "user present" flag (UP).
pub const USER_PRESENT: u8 = 0x01;
/// The authenticator data's "user verified" flag (UV).
pub const USER_VERIFIED: u8 = 0x04;

/// The deepest nesting the SDK reads in a clientDataJSON (xrpld's reader
/// refuses deeper than 25 below the root).
const MAX_DEPTH: usize = 25;

/// What an authenticator answers to `navigator.credentials.get`
/// (`AuthenticatorAssertionResponse`), as bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    /// The credential ID (`rawId`), the `PasskeyID`.
    pub credential_id: Vec<u8>,
    /// `authenticatorData`.
    pub authenticator_data: Vec<u8>,
    /// `clientDataJSON`, the bytes as the browser gave them.
    pub client_data_json: Vec<u8>,
    /// `signature`: DER, S high or low.
    pub signature: Vec<u8>,
}

/// A transaction ready for a passkey to sign: see [`challenge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    /// The transaction with the passkey's `SigningPubKey`, and no
    /// `TxnSignature` or `PasskeySignature`.
    pub tx_json: Value,
    /// What the challenge carries: `STX\0` and the signing fields.
    pub signing_data: Vec<u8>,
    /// The base64url of the signing data, without padding: the WebAuthn
    /// challenge.
    pub challenge: String,
}

/// A software authenticator: what [`sign_with_passkey`] writes in the
/// authenticator data and the client data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Authenticator<'a> {
    /// The relying party ID (its SHA-256 opens the authenticator data).
    pub rp_id: &'a str,
    /// The origin the client data names.
    pub origin: &'a str,
    /// The credential ID, the `PasskeyID`.
    pub credential_id: &'a [u8],
    /// The signature counter.
    pub counter: u32,
}

/// `tx_json` ready for the passkey whose key is `public_key` (65 bytes, `F6
/// ‖ x ‖ y`) to sign: with that `SigningPubKey`, its signing data, and the
/// challenge to give the authenticator.
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `public_key` is not a P-256 key or the
/// transaction is multi-signed (a `Signer` takes the plain form only); a
/// codec error if the transaction does not encode (a `PasskeySignature` needs
/// AlphaNet's numbering in scope:
/// [`Definitions::scope`](crate::codec::definitions::Definitions::scope)).
pub fn challenge(tx_json: &Value, public_key: &[u8]) -> Result<Challenge, CoreError> {
    if !p256::is_public_key(public_key) {
        return Err(CoreError::ValidationError(
            "a passkey's key is P-256: 65 bytes starting 0xF6".into(),
        ));
    }
    let (tx_json, signing_data) = single_signing_data(tx_json, public_key)?;
    Ok(Challenge {
        challenge: base64url(&signing_data),
        tx_json,
        signing_data,
    })
}

/// `tx_json` (with its passkey's `SigningPubKey`, as [`challenge`] gave it)
/// signed by an authenticator's `assertion`: its `PasskeySignature`, with S
/// made low, and no `TxnSignature`.
///
/// The assertion is checked as xrpld checks it, so that a transaction xrpld
/// would refuse is an error here instead.
///
/// # Errors
///
/// [`CoreError::ValidationError`] if the transaction has no P-256
/// `SigningPubKey`, or the assertion is not this transaction's: its client
/// data is not JSON the SDK reads, its type is not `"webauthn.get"`, its
/// challenge is not this transaction's signing data, or its signature does
/// not verify; [`CoreError::SigningFailed`] if the signature is not DER.
pub fn with_assertion(tx_json: &Value, assertion: &Assertion) -> Result<Value, CoreError> {
    let key_hex = tx_json
        .get("SigningPubKey")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("the transaction has no SigningPubKey: take it from `challenge`"))?;
    let key = hex::decode(key_hex).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
    let Challenge {
        tx_json: mut tx,
        signing_data,
        ..
    } = challenge(tx_json, &key)?;
    let (kind, challenge) = read_client_data(&assertion.client_data_json)
        .map_err(|why| invalid(&format!("the assertion's clientDataJSON {why}")))?;
    if kind != "webauthn.get" {
        return Err(invalid(&format!(
            "the assertion's clientDataJSON has type {kind:?}, not \"webauthn.get\""
        )));
    }
    if base64url_decode(challenge.as_bytes()) != signing_data {
        return Err(invalid(
            "the assertion's challenge is not this transaction's signing data",
        ));
    }
    let signature = p256::low_s(&assertion.signature)?;
    let message = assertion_message(&assertion.authenticator_data, &assertion.client_data_json);
    if !p256::verify(&key, &message, &signature)? {
        return Err(invalid(
            "the assertion's signature does not verify against the transaction's SigningPubKey \
             (over authenticatorData and SHA-256 of clientDataJSON)",
        ));
    }
    if let Some(obj) = tx.as_object_mut() {
        obj.insert(
            "PasskeySignature".into(),
            json!({
                "PasskeyID": hex::encode_upper(&assertion.credential_id),
                "AuthenticatorData": hex::encode_upper(&assertion.authenticator_data),
                "ClientDataJSON": hex::encode_upper(&assertion.client_data_json),
                "Signature": hex::encode_upper(&signature),
            }),
        );
    }
    Ok(tx)
}

/// `tx_json` signed by `key` (a P-256 key the SDK can sign with) in the
/// passkey form, the SDK acting as the authenticator: the authenticator data
/// is SHA-256 of `rp_id`, the flags user present and user verified, and the
/// counter; the client data is a browser's (`type`, `challenge`, `origin`,
/// `crossOrigin` false).
///
/// # Errors
///
/// As [`challenge`] (a key that is not P-256 among them), whatever `key`
/// fails with, and as [`with_assertion`].
pub fn sign_with_passkey<K: SigningKey + ?Sized>(
    tx_json: &Value,
    key: &K,
    authenticator: &Authenticator<'_>,
) -> Result<Value, CoreError> {
    let ready = challenge(tx_json, SigningKey::public_key(key))?;
    let authenticator_data = authenticator_data(
        authenticator.rp_id,
        USER_PRESENT | USER_VERIFIED,
        authenticator.counter,
    );
    let client_data_json = client_data_json(&ready.challenge, authenticator.origin).into_bytes();
    let signature = sign_with(
        key,
        &assertion_message(&authenticator_data, &client_data_json),
    )?;
    with_assertion(
        &ready.tx_json,
        &Assertion {
            credential_id: authenticator.credential_id.to_vec(),
            authenticator_data,
            client_data_json,
            signature,
        },
    )
}

/// A browser's clientDataJSON for an assertion:
/// `{"type":"webauthn.get","challenge":…,"origin":…,"crossOrigin":false}`.
///
/// ```
/// use xrpl_core::transaction::passkey::client_data_json;
///
/// assert_eq!(
///     client_data_json("AAEC", "https://wallet.example"),
///     r#"{"type":"webauthn.get","challenge":"AAEC","origin":"https://wallet.example","crossOrigin":false}"#
/// );
/// ```
#[must_use]
pub fn client_data_json(challenge: &str, origin: &str) -> String {
    let quoted = |s: &str| serde_json::to_string(s).unwrap_or_default();
    format!(
        "{{\"type\":\"webauthn.get\",\"challenge\":{},\"origin\":{},\"crossOrigin\":false}}",
        quoted(challenge),
        quoted(origin)
    )
}

/// Authenticator data without attested credential data or extensions:
/// SHA-256 of `rp_id`, `flags`, and `counter` (big-endian), 37 bytes.
#[must_use]
pub fn authenticator_data(rp_id: &str, flags: u8, counter: u32) -> Vec<u8> {
    let mut out = Sha256::digest(rp_id.as_bytes()).to_vec();
    out.push(flags);
    out.extend_from_slice(&counter.to_be_bytes());
    out
}

/// What an assertion's signature covers: `authenticator_data ‖
/// SHA-256(client_data_json)` (ECDSA then hashes it once more with SHA-256).
#[must_use]
pub fn assertion_message(authenticator_data: &[u8], client_data_json: &[u8]) -> Vec<u8> {
    let mut out = authenticator_data.to_vec();
    out.extend_from_slice(&Sha256::digest(client_data_json));
    out
}

/// base64url without padding, as a browser writes a WebAuthn challenge.
///
/// ```
/// use xrpl_core::transaction::passkey::base64url;
///
/// assert_eq!(base64url(b"STX\0"), "U1RYAA");
/// assert_eq!(base64url(&[0xFB, 0xFF]), "-_8");
/// ```
#[must_use]
pub fn base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .zip([16u32, 8, 0])
            .fold(0u32, |n, (&b, shift)| n | (u32::from(b) << shift));
        for shift in [18u32, 12, 6, 0].into_iter().take(chunk.len() + 1) {
            out.push(url_sextet(n >> shift));
        }
    }
    out
}

/// The base64url character of the low six bits of `n`.
fn url_sextet(n: u32) -> char {
    let v = u8::try_from(n & 63).unwrap_or(0);
    char::from(match v {
        0..=25 => b'A' + v,
        26..=51 => b'a' + (v - 26),
        52..=61 => b'0' + (v - 52),
        62 => b'-',
        _ => b'_',
    })
}

/// The value of a character of base64's standard alphabet (`base64.cpp:59-77`).
fn standard_sextet(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// xrpld's `base64urlDecode` (`base64.cpp:210-226`, with `decode`,
/// `:146-191`): `-` and `_` read as `+` and `/`, then the characters up to
/// the first `=` or the first outside the alphabet decode; the rest is
/// ignored. A final group of 2 or 3 characters gives 1 or 2 bytes.
fn base64url_decode(data: &[u8]) -> Vec<u8> {
    fn bytes_of(group: [u8; 4]) -> [u8; 3] {
        let [a, b, c, d] = group;
        [
            (a << 2) | ((b & 0x30) >> 4),
            ((b & 0x0F) << 4) | ((c & 0x3C) >> 2),
            ((c & 0x03) << 6) | d,
        ]
    }
    let mut out = Vec::with_capacity(data.len() / 4 * 3 + 3);
    let mut group = [0u8; 4];
    let mut filled = 0usize;
    for &c in data {
        let c = match c {
            b'-' => b'+',
            b'_' => b'/',
            c => c,
        };
        let Some(v) = standard_sextet(c) else { break };
        if let Some(slot) = group.get_mut(filled) {
            *slot = v;
        }
        filled += 1;
        if filled == 4 {
            out.extend_from_slice(&bytes_of(group));
            filled = 0;
        }
    }
    if filled > 1 {
        out.extend(bytes_of(group).into_iter().take(filled - 1));
    }
    out
}

/// The `type` and `challenge` of a clientDataJSON, read strictly (see the
/// module's notes); why not, otherwise.
fn read_client_data(client_data_json: &[u8]) -> Result<(String, String), String> {
    let mut de = serde_json::Deserializer::from_slice(client_data_json);
    let value = Strict(0)
        .deserialize(&mut de)
        .map_err(|e| format!("is not JSON the SDK reads: {e}"))?;
    de.end()
        .map_err(|e| format!("has text after its object: {e}"))?;
    let Value::Object(map) = value else {
        return Err("is not a JSON object".into());
    };
    let kind = map
        .get("type")
        .and_then(Value::as_str)
        .ok_or("has no type string")?;
    let challenge = map
        .get("challenge")
        .and_then(Value::as_str)
        .ok_or("has no challenge string")?;
    Ok((kind.to_owned(), challenge.to_owned()))
}

/// A JSON value read with the SDK's rules for client data, at a depth.
struct Strict(usize);

impl<'de> DeserializeSeed<'de> for Strict {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Strict {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON with no number, no key twice and no \\u0000")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        if v.contains('\0') {
            return Err(E::custom("a string holds \\u0000"));
        }
        Ok(Value::String(v.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        if self.0 >= MAX_DEPTH {
            return Err(de::Error::custom("nested too deep"));
        }
        let mut out = Vec::new();
        while let Some(v) = seq.next_element_seed(Strict(self.0 + 1))? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        if self.0 >= MAX_DEPTH {
            return Err(de::Error::custom("nested too deep"));
        }
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if key.contains('\0') {
                return Err(de::Error::custom("a key holds \\u0000"));
            }
            if out.contains_key(&key) {
                return Err(de::Error::custom(format!("the key {key:?} is there twice")));
            }
            let value = map.next_value_seed(Strict(self.0 + 1))?;
            out.insert(key, value);
        }
        Ok(Value::Object(out))
    }
}

/// What a passkey's signature covers: the key, the message, the signature.
pub(crate) struct SignedMessage {
    pub(crate) key: Vec<u8>,
    pub(crate) message: Vec<u8>,
    pub(crate) signature: Vec<u8>,
}

/// For `verify_transaction`: a transaction signed in the passkey form, as
/// xrpld 5f17c29 checks it (`verifyPasskeySignature`, `STTx.cpp:676-722`;
/// `verifySigObject`, `:732-755`; `preflightCheckPasskey`,
/// `Transactor.cpp:189-227`). `None` when it cannot verify whatever the
/// signature: another signature beside it (`other_signature`: a
/// `TxnSignature` or `Signers`), a key that is not P-256, an object that is
/// not the template's four fields, or client data that does not bind this
/// transaction. Otherwise the key, the message the signature covers, and the
/// signature.
pub(crate) fn signed_message(
    tx: &Value,
    other_signature: bool,
) -> Result<Option<SignedMessage>, CoreError> {
    fn bytes(v: Option<&Value>) -> Result<Option<Vec<u8>>, CoreError> {
        v.and_then(Value::as_str)
            .map(|s| hex::decode(s).map_err(|e| CoreError::InvalidHex(e.to_string())))
            .transpose()
    }
    if other_signature {
        return Ok(None);
    }
    let Some(key) = bytes(tx.get("SigningPubKey"))? else {
        return Ok(None);
    };
    let Some(object) = tx.get("PasskeySignature").and_then(Value::as_object) else {
        return Ok(None);
    };
    if !p256::is_public_key(&key) || object.len() != 4 {
        return Ok(None);
    }
    let (Some(_), Some(authenticator_data), Some(client_data_json), Some(signature)) = (
        bytes(object.get("PasskeyID"))?,
        bytes(object.get("AuthenticatorData"))?,
        bytes(object.get("ClientDataJSON"))?,
        bytes(object.get("Signature"))?,
    ) else {
        return Ok(None);
    };
    let data = crate::codec::encode_for_signing(tx)?;
    match read_client_data(&client_data_json) {
        Ok((kind, challenge))
            if kind == "webauthn.get" && base64url_decode(challenge.as_bytes()) == data => {}
        _ => return Ok(None),
    }
    Ok(Some(SignedMessage {
        key,
        message: assertion_message(&authenticator_data, &client_data_json),
        signature,
    }))
}

/// Whether a `BatchSigner` of `tx` holds a `PasskeySignature`, which its
/// template does not list (xrpld: `invalidTransaction`).
pub(crate) fn in_batch_signer(tx: &Value) -> bool {
    tx.get("BatchSigners")
        .and_then(Value::as_array)
        .is_some_and(|signers| {
            signers.iter().any(|entry| {
                entry
                    .get("BatchSigner")
                    .unwrap_or(entry)
                    .get("PasskeySignature")
                    .is_some()
            })
        })
}

fn invalid(why: &str) -> CoreError {
    CoreError::ValidationError(why.to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn base64url_decodes_as_xrpld_does() {
        let data = b"STX\0 some signing data, 38 bytes long";
        assert_eq!(base64url_decode(base64url(data).as_bytes()), data);
        // The standard alphabet and padding decode too; anything after `=` is ignored.
        assert_eq!(base64url_decode(b"U1RYAA=="), b"STX\0");
        assert_eq!(base64url_decode(b"U1RYAA==junk"), b"STX\0");
        assert_eq!(base64url_decode(b"+/8"), base64url_decode(b"-_8"));
        // A lone final character gives nothing.
        assert_eq!(base64url_decode(b"U1RYA"), b"STX");
    }

    #[test]
    fn client_data_is_read_strictly() {
        let ok = br#"{"type":"webauthn.get","challenge":"AA","origin":"o","crossOrigin":false}"#;
        assert_eq!(
            read_client_data(ok).unwrap(),
            ("webauthn.get".to_owned(), "AA".to_owned())
        );
        for refused in [
            &br#"{"type":"webauthn.get","type":"webauthn.get","challenge":"AA"}"#[..],
            br#"{"type":"webauthn.get","challenge":"AA"} trailing"#,
            br#"{"type":"webauthn.get",/* c */"challenge":"AA"}"#,
            br#"{"type":"webauthn.get\u0000x","challenge":"AA"}"#,
            br#"{"type":"webauthn.get","challenge":"AA","n":1}"#,
            br#"{"type":"webauthn.get","challenge":"AA",}"#,
            br#"["webauthn.get"]"#,
            br#"{"type":"webauthn.get"}"#,
        ] {
            assert!(
                read_client_data(refused).is_err(),
                "{}",
                String::from_utf8_lossy(refused)
            );
        }
        let deep = format!(
            "{{\"type\":\"webauthn.get\",\"challenge\":\"AA\",\"x\":{}\"s\"{}}}",
            "[".repeat(30),
            "]".repeat(30)
        );
        assert!(read_client_data(deep.as_bytes()).is_err());
    }

    #[test]
    fn authenticator_data_and_client_data_have_the_browser_s_shape() {
        let ad = authenticator_data("wallet.example", USER_PRESENT | USER_VERIFIED, 7);
        assert_eq!(ad.len(), 37);
        assert_eq!(ad[..32], Sha256::digest(b"wallet.example")[..]);
        assert_eq!(ad[32..], [0x05, 0, 0, 0, 7]);
        let cdj = client_data_json("ch\"x", "https://o");
        let v: Value = serde_json::from_str(&cdj).unwrap();
        assert_eq!(v["challenge"], "ch\"x");
        assert_eq!(v["crossOrigin"], false);
    }
}
