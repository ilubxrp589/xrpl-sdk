//! The XRP Ledger AlphaNet's validator list, as it served it on 14 December
//! 2026 (`tests/vectors/shrincs_alphanet_vl.json`, the bytes as fetched; its
//! URL, time and SHA-256 are below): fifteen SHRINCS signatures that XRPLF's
//! tools made, nine of them stateful, all checked by the SDK.
//!
//! AlphaNet runs `xrpld` of XRPLF's `alphanet` branch (`5f17c29`, with
//! `xrplf/alphanet-shrincs`) with `QuantumShrincs` enabled, and every key
//! of its list is a SHRINCS key:
//!
//! - the publisher's 1,355-byte manifest: a SHRINCS master key whose
//!   signature is stateful at its first leaf (548 bytes), and a SHRINCS
//!   signing key of a balanced tree of depth 10 whose signature is stateful
//!   at leaf 0 (693 bytes), each over SHA-512Half of `MAN\0` and the fields
//!   (2 signatures);
//! - the list itself: the publisher's signing key over SHA-512Half of the
//!   raw blob bytes (`ValidatorList.cpp`), stateful at leaf 20 (1
//!   signature);
//! - six validators, each a SHRINCS master key with a 6,511-byte manifest:
//!   the master's stateful signature (596 bytes, its fourth leaf) and a
//!   depth-0 signing key's stateless one (5,777 bytes) (12 signatures).
//!
//! The SDK makes none of these stateful signatures (it signs statelessly
//! only); it verifies them all, and refuses each one changed.

#![cfg(feature = "shrincs")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_core::address::{decode_key_token, encode_key_token, KeyToken};
use xrpl_core::crypto::shrincs::{self, SignaturePath};
use xrpl_core::crypto::{sha512_half, verify_signing_data};
use xrpl_core::manifest::{decode_manifest, verify_manifest};

/// Where and when the list was fetched (a plain GET), and its SHA-256.
const URL: &str = "https://alphanet.vl.xrplf.org/vl.json";
const FETCHED_AT: &str = "2026-12-14T03:45:34Z";
const LAST_MODIFIED: &str = "Fri, 11 Dec 2026 18:18:07 GMT";
const SHA256: &str = "e1c0c153d19598e4f4480920d146a1b6b6c8613875445a4cd63f1a71f6500931";
const BYTES: &[u8] = include_bytes!("vectors/shrincs_alphanet_vl.json");

fn vl() -> Value {
    serde_json::from_slice(BYTES).unwrap()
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
        acc = ((acc << 6) | u32::try_from(value).unwrap()) & 0xFFFF;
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

/// `MAN\0` ‖ the manifest without its two signatures.
fn signing_data(fields: &Value) -> Vec<u8> {
    xrpl_core::manifest::manifest_signing_data(fields).unwrap()
}

/// Every 97th byte of `signature`, flipped one at a time, makes it fail;
/// and so does each of the lengths `xrpld` refuses.
fn refuses_every_change(public_key: &[u8], data: &[u8], signature: &[u8]) {
    for at in (0..signature.len()).step_by(97) {
        let mut changed = signature.to_vec();
        changed[at] ^= 0x01;
        assert!(
            !shrincs::verify(public_key, data, &changed).unwrap(),
            "byte {at} of a {}-byte signature",
            signature.len()
        );
    }
    let mut longer = signature.to_vec();
    longer.push(0);
    assert!(!shrincs::verify(public_key, data, &longer).unwrap());
    assert!(!shrincs::verify(public_key, data, &signature[..signature.len() - 1]).unwrap());
    let mut other = data.to_vec();
    other[data.len() / 2] ^= 0x01;
    assert!(!shrincs::verify(public_key, &other, signature).unwrap());
}

#[test]
fn the_fixture_is_the_list_as_fetched() {
    assert_eq!(hex::encode(Sha256::digest(BYTES)), SHA256);
    assert_eq!(BYTES.len(), 74_126);
    assert!(URL.starts_with("https://") && FETCHED_AT.starts_with("2026-12-14"));
    assert!(LAST_MODIFIED.contains("11 Dec 2026"));
    let vl = vl();
    assert_eq!(vl["version"], 1);
    let blob: Value = serde_json::from_slice(&base64(text(&vl, "blob"))).unwrap();
    assert_eq!(blob["sequence"], 1_797_013_071u64);
    assert_eq!(blob["validators"].as_array().unwrap().len(), 6);
}

/// The publisher's manifest: a SHRINCS master (stateful, its first leaf)
/// and a SHRINCS signing key of a balanced depth-10 tree (stateful, leaf 0).
#[test]
fn the_publishers_manifest_verifies() {
    let vl = vl();
    let manifest = base64(text(&vl, "manifest"));
    assert_eq!(manifest.len(), 1355);
    assert!(manifest.len() <= shrincs::MAX_LISTED_MANIFEST_LEN);
    assert!(verify_manifest(&manifest).unwrap());

    let fields = decode_manifest(&manifest).unwrap();
    let master = hex_field(&fields, "PublicKey");
    assert_eq!(master, hex_field(&vl, "public_key"));
    assert!(shrincs::is_public_key(&master));
    let signing = hex_field(&fields, "SigningPubKey");
    assert!(shrincs::is_public_key(&signing));
    let data = signing_data(&fields);
    assert!(data.starts_with(b"MAN\0"));

    let master_signature = hex_field(&fields, "MasterSignature");
    assert_eq!(master_signature.len(), 548);
    assert_eq!(
        shrincs::signature_path(&master_signature),
        Some(SignaturePath::Stateful {
            leaf_height: 0xFE,
            leaf_index: 1
        })
    );
    assert!(shrincs::verify(&master, &data, &master_signature).unwrap());
    assert!(shrincs::verify_digest(&master, &sha512_half(&data), &master_signature).unwrap());
    refuses_every_change(&master, &data, &master_signature);

    let signature = hex_field(&fields, "Signature");
    assert_eq!(signature.len(), 693);
    assert_eq!(
        shrincs::signature_path(&signature),
        Some(SignaturePath::Stateful {
            leaf_height: 0xF5,
            leaf_index: 0
        })
    );
    assert!(shrincs::verify(&signing, &data, &signature).unwrap());
    refuses_every_change(&signing, &data, &signature);
}

/// The list: the publisher's signing key over SHA-512Half of the blob's
/// bytes, stateful at leaf 20 of its depth-10 tree.
#[test]
fn the_list_signature_verifies() {
    let vl = vl();
    let fields = decode_manifest(&base64(text(&vl, "manifest"))).unwrap();
    let signing = hex_field(&fields, "SigningPubKey");
    let blob = base64(text(&vl, "blob"));
    let signature = hex_field(&vl, "signature");
    assert_eq!(signature.len(), 693);
    assert_eq!(
        shrincs::signature_path(&signature),
        Some(SignaturePath::Stateful {
            leaf_height: 0xF5,
            leaf_index: 20
        })
    );
    assert!(shrincs::verify(&signing, &blob, &signature).unwrap());
    assert!(verify_signing_data(&signing, &blob, &signature).unwrap());
    // Not the blob's base64 text, and not under the master key.
    assert!(!shrincs::verify(&signing, text(&vl, "blob").as_bytes(), &signature).unwrap());
    let master = hex_field(&vl, "public_key");
    assert!(!shrincs::verify(&master, &blob, &signature).unwrap());
    refuses_every_change(&signing, &blob, &signature);
}

/// Six validators: each manifest a SHRINCS master signing statefully at its
/// fourth leaf and a depth-0 signing key signing statelessly.
#[test]
fn every_validator_manifest_verifies() {
    let vl = vl();
    let blob: Value = serde_json::from_slice(&base64(text(&vl, "blob"))).unwrap();
    let validators = blob["validators"].as_array().unwrap();
    assert_eq!(validators.len(), 6);
    let mut checked = 0;
    for validator in validators {
        let key = hex_field(validator, "validation_public_key");
        assert!(shrincs::is_public_key(&key));
        let manifest = base64(text(validator, "manifest"));
        assert_eq!(manifest.len(), 6511);
        assert!(manifest.len() <= shrincs::MAX_LISTED_MANIFEST_LEN);
        assert!(verify_manifest(&manifest).unwrap());

        let fields = decode_manifest(&manifest).unwrap();
        assert_eq!(hex_field(&fields, "PublicKey"), key);
        let data = signing_data(&fields);

        let master_signature = hex_field(&fields, "MasterSignature");
        assert_eq!(master_signature.len(), 596);
        // Counter 3 of an unbalanced depth-31 tree: index 1 at height 251.
        assert_eq!(
            shrincs::signature_path(&master_signature),
            Some(SignaturePath::Stateful {
                leaf_height: 0xFB,
                leaf_index: 1
            })
        );
        assert!(shrincs::verify(&key, &data, &master_signature).unwrap());

        let signing = hex_field(&fields, "SigningPubKey");
        assert!(shrincs::is_public_key(&signing));
        let signature = hex_field(&fields, "Signature");
        assert_eq!(signature.len(), shrincs::STATELESS_SIGNATURE_LEN);
        assert_eq!(
            shrincs::signature_path(&signature),
            Some(SignaturePath::Stateless)
        );
        assert!(shrincs::verify(&signing, &data, &signature).unwrap());
        // The signing key's signature is not the master's, nor over raw bytes.
        assert!(!shrincs::verify(&key, &data, &signature).unwrap());
        assert!(!shrincs::verify(&signing, &sha512_half(&data), &signature).unwrap());
        refuses_every_change(&key, &data, &master_signature);
        refuses_every_change(&signing, &data, &signature);

        // A changed byte anywhere in the manifest fails it.
        for at in [10, manifest.len() / 2, manifest.len() - 1] {
            let mut damaged = manifest.clone();
            damaged[at] ^= 0x01;
            assert!(!verify_manifest(&damaged).unwrap_or(false), "byte {at}");
        }
        checked += 2;
    }
    assert_eq!(checked, 12);
}

/// The 49-byte keys have 74-character NodePublic tokens (`sL…`), as the
/// validator list's status pages name them, and read back.
#[test]
fn the_keys_have_node_public_tokens() {
    let vl = vl();
    let blob: Value = serde_json::from_slice(&base64(text(&vl, "blob"))).unwrap();
    let mut keys = vec![hex_field(&vl, "public_key")];
    for validator in blob["validators"].as_array().unwrap() {
        keys.push(hex_field(validator, "validation_public_key"));
    }
    for key in keys {
        let token = encode_key_token(KeyToken::NodePublic, &key).unwrap();
        assert_eq!(token.len(), 74);
        assert!(token.starts_with("sL"), "{}", token.as_str());
        assert_eq!(
            *decode_key_token(KeyToken::NodePublic, &token).unwrap(),
            key
        );
        let account = encode_key_token(KeyToken::AccountPublic, &key).unwrap();
        assert!(account.starts_with("su") && account.len() == 74);
    }
}
