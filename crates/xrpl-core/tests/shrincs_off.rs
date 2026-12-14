//! Without the `shrincs` feature nothing reads a SHRINCS key as another key:
//! a 49-byte `F7` key verifies nothing (it is a wrong length for
//! secp256k1), AlphaNet's SHRINCS manifests do not verify, and `"shrincs"`
//! is no key type.

#![cfg(not(feature = "shrincs"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use xrpl_core::address::KeyType;
use xrpl_core::crypto::verify_signing_data;
use xrpl_core::CoreError;

/// xrpld's account vector key (`Shrincs.cpp:455-458` at `a867de5e66`).
const KEY: &str =
    "F74526AC2F0C2CAEE6FD6CE52E362E8B09ADCB2C1D64112F1A037BBDC3659CAF3C758F54C69FB4F52AC9D82880941A69A2";

#[test]
fn a_shrincs_key_verifies_nothing() {
    let key = hex::decode(KEY).unwrap();
    for len in [548, 4619, 5777, 72, 64] {
        assert!(matches!(
            verify_signing_data(&key, b"m", &vec![0x30; len]),
            Err(CoreError::InvalidKeyLength { got: 49, .. })
        ));
    }
    assert!("shrincs".parse::<KeyType>().is_err());
}

#[cfg(feature = "std")]
#[test]
fn alphanets_shrincs_manifests_do_not_verify() {
    use serde_json::Value;
    let vl: Value =
        serde_json::from_slice(include_bytes!("vectors/shrincs_alphanet_vl.json")).unwrap();
    let manifest = base64(vl["manifest"].as_str().unwrap());
    assert!(!xrpl_core::manifest::verify_manifest(&manifest).unwrap_or(false));
}

/// RFC 4648 base64 with padding.
#[cfg(feature = "std")]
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
