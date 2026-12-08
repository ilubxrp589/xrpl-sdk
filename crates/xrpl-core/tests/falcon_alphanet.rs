//! The XRP Ledger AlphaNet's validator list, as it served it on 8 December
//! 2026 (`tests/vectors/falcon_alphanet.json`, with its URL, time and
//! SHA-256): fifteen Falcon-512 signatures that `xrpld` made, all checked
//! by the SDK.
//!
//! AlphaNet runs `xrpld` 3.5.0-alphanet.3+3d9b1ab (XRPLF's
//! `xrplf/alphanet-uov-falcon` @`8b755aec22` composed with other branches)
//! with `QuantumFalcon` enabled, and every key of its list is a Falcon key:
//!
//! - the publisher's 3,144-byte manifest: a Falcon master key and a Falcon
//!   signing key, each signing `MAN\0` and the fields (2 signatures);
//! - the list itself: the publisher's signing key over the raw blob bytes
//!   (`ValidatorList.cpp:1385-1388`), 666 bytes (1 signature);
//! - six validators, each a Falcon master key with a 3,168-byte Falcon /
//!   Falcon manifest with a 22-byte `Domain` (12 signatures);
//! - the status feed lists the six master keys as 1232-character `hf…`
//!   NodePublic tokens.

#![cfg(feature = "falcon")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::address::{decode_key_token, encode_key_token, KeyToken};
use xrpl_core::crypto::{falcon, verify_signing_data};
use xrpl_core::manifest::{decode_manifest, verify_manifest};

fn file() -> Value {
    serde_json::from_str(include_str!("vectors/falcon_alphanet.json")).unwrap()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

/// RFC 4648 base64 with padding, as the validator list writes its manifests
/// and its blob.
fn base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|&c| c != b'=') {
        let value = ALPHABET.iter().position(|&a| a == c).unwrap();
        acc = (acc << 6) | u32::try_from(value).unwrap();
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).unwrap());
        }
    }
    out
}

fn hex_field(json: &Value, key: &str) -> Vec<u8> {
    hex::decode(text(json, key)).unwrap()
}

/// The list's blob, decoded: its sequence, expiration and validators.
fn blob(vl: &Value) -> (Vec<u8>, Value) {
    let bytes = base64(text(vl, "blob"));
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

#[test]
fn the_publishers_manifest_verifies() {
    let file = file();
    let vl = &file["vl"];
    let manifest = base64(text(vl, "manifest"));
    assert_eq!(manifest.len(), 3144);
    assert!(verify_manifest(&manifest).unwrap());
    let fields = decode_manifest(&manifest).unwrap();
    assert_eq!(fields["Sequence"], 1);
    let master = hex_field(&fields, "PublicKey");
    assert_eq!(
        hex::encode_upper(&master),
        text(vl, "public_key").to_uppercase()
    );
    for key in ["PublicKey", "SigningPubKey"] {
        assert!(falcon::is_public_key(&hex_field(&fields, key)), "{key}");
    }
    for signature in ["MasterSignature", "Signature"] {
        let bytes = hex_field(&fields, signature);
        assert_eq!((bytes.len(), bytes[0]), (666, 0x39), "{signature}");
    }
    // One byte changed anywhere in the signed part: refused.
    let mut damaged = manifest.clone();
    damaged[10] ^= 1; // inside the master key
    assert!(!verify_manifest(&damaged).unwrap_or(false));
}

#[test]
fn the_list_signature_verifies_over_the_raw_blob() {
    let file = file();
    let vl = &file["vl"];
    let fields = decode_manifest(&base64(text(vl, "manifest"))).unwrap();
    let signing_key = hex_field(&fields, "SigningPubKey");
    let (blob, _) = blob(vl);
    let signature = hex::decode(text(vl, "signature")).unwrap();
    assert_eq!((signature.len(), signature[0]), (666, 0x39));
    assert!(falcon::verify(&signing_key, &blob, &signature).unwrap());
    assert!(verify_signing_data(&signing_key, &blob, &signature).unwrap());
    // Not the master key's, and not over anything else.
    let master = hex_field(&fields, "PublicKey");
    assert!(!falcon::verify(&master, &blob, &signature).unwrap());
    let mut other = blob.clone();
    other[0] ^= 1;
    assert!(!falcon::verify(&signing_key, &other, &signature).unwrap());
    assert!(!falcon::verify_digest(
        &signing_key,
        &xrpl_core::crypto::sha512_half(&blob),
        &signature
    )
    .unwrap());
}

#[test]
fn every_validator_manifest_verifies() {
    let file = file();
    let (_, list) = blob(&file["vl"]);
    let validators = list["validators"].as_array().unwrap();
    assert_eq!(validators.len(), 6);
    for validator in validators {
        let master = hex_field(validator, "validation_public_key");
        assert!(falcon::is_public_key(&master));
        let manifest = base64(text(validator, "manifest"));
        assert_eq!(manifest.len(), 3168);
        assert!(verify_manifest(&manifest).unwrap());
        let fields = decode_manifest(&manifest).unwrap();
        assert_eq!(hex_field(&fields, "PublicKey"), master);
        assert_eq!(fields["Sequence"], 2);
        assert_eq!(hex_field(&fields, "Domain").len(), 22);
        assert!(falcon::is_public_key(&hex_field(&fields, "SigningPubKey")));
    }
}

/// The status feed's validator keys are NodePublic tokens of the masters:
/// 1232 characters, `hf…`, read and written back exactly.
#[test]
fn the_validator_keys_are_hf_tokens_of_the_masters() {
    let file = file();
    let (_, list) = blob(&file["vl"]);
    let masters: Vec<Vec<u8>> = list["validators"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| hex_field(v, "validation_public_key"))
        .collect();
    let keys = file["validator_keys"].as_object().unwrap();
    assert_eq!(keys.len(), 6);
    for (name, token) in keys {
        let token = token.as_str().unwrap();
        assert_eq!((token.len(), &token[..2]), (1232, "hf"), "{name}");
        let key = decode_key_token(KeyToken::NodePublic, token).unwrap();
        assert!(masters.contains(&*key), "{name}");
        assert_eq!(
            encode_key_token(KeyToken::NodePublic, &key)
                .unwrap()
                .as_str(),
            token
        );
        // The same key as an account key is an `ht…` token, and not a node one.
        let account = encode_key_token(KeyToken::AccountPublic, &key).unwrap();
        assert!(account.starts_with("ht"));
        assert!(decode_key_token(KeyToken::NodePublic, &account).is_err());
    }
}
