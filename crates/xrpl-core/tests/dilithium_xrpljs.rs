//! A dilithium (ML-DSA-44) payment that an `xrpld` of XRPLF's
//! `xrplf/quantum` branch signed: xrpl.js's test fixture
//! `packages/ripple-keypairs/test/fixtures/dilithium.json` at `15368c0b5f`
//! (made by a standalone `xrpld`), stored unchanged in
//! `tests/vectors/dilithium_xrpljs.json` with its source and SHA-256.
//!
//! From the fixture's seed the SDK derives the same key and address; it
//! encodes the payment to the same signing data; `xrpld`'s signature
//! verifies; and a signature of the SDK's own over the same payment
//! verifies and makes a blob laid out exactly as `xrpld`'s.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::{
    dilithium, sign_transaction, verify_signing_data, verify_transaction, KeyType, Keypair, Seed,
};
use xrpl_core::hashes::transaction_id;

fn fixture() -> Value {
    let file: Value = serde_json::from_str(include_str!("vectors/dilithium_xrpljs.json")).unwrap();
    assert_eq!(file["commit"], "15368c0b5f9124255d7b038cfd8689ce00c604c8");
    file["fixture"].clone()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap()
}

fn bytes(v: &Value, key: &str) -> Vec<u8> {
    hex::decode(text(v, key)).unwrap()
}

fn keys(f: &Value) -> Keypair {
    Keypair::from_seed(&Seed::from_base58_with_type(text(f, "seed"), KeyType::Dilithium).unwrap())
        .unwrap()
}

/// The fixture's payment as it is signed: its fields and its key.
fn unsigned(f: &Value) -> Value {
    let mut tx = f["transaction"].clone();
    tx["SigningPubKey"] = Value::String(text(f, "publicKey").to_string());
    tx
}

#[test]
fn the_seed_derives_xrplds_key_and_address() {
    let f = fixture();
    let seed = Seed::from_base58_with_type(text(&f, "seed"), KeyType::Dilithium).unwrap();
    assert_eq!(text(&f, "seed"), "ssTzt9thjP4Ss396aTL5kXHN2dCVn");
    assert_eq!(hex::encode_upper(seed.as_bytes()), text(&f, "seedHex"));
    let keys = keys(&f);
    assert_eq!(keys.public_key(), bytes(&f, "publicKey"));
    assert_eq!(keys.public_key().len(), dilithium::PUBLIC_KEY_LEN);
    assert_eq!(keys.classic_address(), text(&f, "address"));
    assert_eq!(keys.classic_address(), "raTNshnngo7m6cMvUGZtMPYqJysWfKY7LW");
}

#[test]
fn the_payment_encodes_to_xrplds_signing_data() {
    let f = fixture();
    let data = encode_for_signing(&unsigned(&f)).unwrap();
    assert_eq!(hex::encode_upper(&data), text(&f, "signingData"));
    assert!(data.starts_with(b"STX\0"));
    // The same through the signing path, which sets SigningPubKey itself.
    let signed = sign_transaction(&f["transaction"], &keys(&f)).unwrap();
    assert_eq!(encode_for_signing(&signed).unwrap(), data);
}

#[test]
fn xrplds_signature_verifies() {
    let f = fixture();
    let (public_key, data, signature) = (
        bytes(&f, "publicKey"),
        bytes(&f, "signingData"),
        bytes(&f, "signature"),
    );
    assert_eq!(signature.len(), dilithium::SIGNATURE_LEN);
    assert!(dilithium::verify(&public_key, &data, &signature).unwrap());
    assert!(verify_signing_data(&public_key, &data, &signature).unwrap());
    // Over the raw signing data, not its hash.
    let digest = xrpl_core::crypto::sha512_half(&data);
    assert!(!dilithium::verify_digest(&public_key, &digest, &signature).unwrap());
    // As the signed transaction.
    let mut signed = unsigned(&f);
    signed["TxnSignature"] = Value::String(text(&f, "signature").to_string());
    assert!(verify_transaction(&signed).unwrap());
}

#[test]
fn xrplds_signed_blob_decodes_and_verifies() {
    let f = fixture();
    let blob = bytes(&f, "signedBlob");
    let decoded = decode_transaction_binary(&blob).unwrap();
    assert_eq!(text(&decoded, "SigningPubKey"), text(&f, "publicKey"));
    assert_eq!(text(&decoded, "TxnSignature"), text(&f, "signature"));
    let mut expected = unsigned(&f);
    expected["TxnSignature"] = Value::String(text(&f, "signature").to_string());
    assert_eq!(decoded, expected);
    assert!(verify_transaction(&decoded).unwrap());
    assert_eq!(encode_transaction_json(&decoded).unwrap(), blob);
    assert_eq!(
        transaction_id(&blob).to_string(),
        text(&f, "transactionHash")
    );
}

#[test]
fn the_sdks_own_signature_verifies_and_makes_xrplds_blob_layout() {
    let f = fixture();
    let keys = keys(&f);
    let signed = sign_transaction(&f["transaction"], &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let ours = hex::decode(text(&signed, "TxnSignature")).unwrap();
    assert!(dilithium::verify(keys.public_key(), &bytes(&f, "signingData"), &ours).unwrap());

    // The blobs are the same byte for byte except the 2420 signature bytes:
    // the same fields, in the same order, with the same VL prefixes.
    let blob = encode_transaction_json(&signed).unwrap();
    let theirs = bytes(&f, "signedBlob");
    let xrplds = bytes(&f, "signature");
    assert_eq!(blob.len(), theirs.len());
    let at = theirs
        .windows(xrplds.len())
        .position(|w| w == xrplds.as_slice())
        .unwrap();
    assert_eq!(&theirs[at - 3..at], [0x74, 0xC9, 0xB3]);
    assert_eq!(blob[..at], theirs[..at]);
    assert_eq!(blob[at + 2420..], theirs[at + 2420..]);
    assert_eq!(blob[at..at + 2420], ours[..]);

    // The signatures differ, and so do the transaction IDs: rippled and the
    // SDK both sign hedged (FIPS 204 `rnd` is 32 fresh random bytes per
    // signature), so no two signatures of the same payment are the same
    // bytes, and the ID hashes the whole signed blob, signature included.
    assert_ne!(ours, xrplds);
    assert_ne!(
        transaction_id(&blob).to_string(),
        text(&f, "transactionHash")
    );
}
