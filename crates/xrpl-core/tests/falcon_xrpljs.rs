//! A falcon (Falcon-512) wallet and payment from xrpl.js's `xrplf/falcon`
//! branch (@`3522e88f8f`), stored unchanged in
//! `tests/vectors/falcon_xrpljs.json` with their sources and SHA-256:
//!
//! - `keypairs` (`packages/ripple-keypairs/test/fixtures/falcon.json`): the
//!   key PQClean derives from the seed of entropy 00..0F, a payment's signing
//!   data, and PQClean's signature over it;
//! - `payment` (`packages/xrpl/test/fixtures/rippled/falconPayment.json`):
//!   the same payment as JSON, its PQClean-signed blob, and the blob a
//!   standalone `xrpld` of XRPLF's `xrplf/falcon` made by signing the same
//!   payment with that seed and `key_type: falcon`, with its hash.
//!
//! The seed is also `xrpld`'s own seeded test vector (`Falcon.cpp:166-190`
//! of `xrplf/falcon`, `kSeededPublicKeyHash`): the SDK derives the same key,
//! encodes the payment to the same signing data, verifies PQClean's and
//! `xrpld`'s signatures, regenerates PQClean's signature byte for byte from
//! the byte-counter random stream that made it, and its own signature makes
//! a blob laid out exactly as `xrpld`'s.

#![cfg(feature = "falcon")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::{
    falcon, sha512_half, sign_transaction, verify_signing_data, verify_transaction, KeyType,
    Keypair, Seed,
};
use xrpl_core::hashes::transaction_id;

fn file() -> Value {
    let file: Value = serde_json::from_str(include_str!("vectors/falcon_xrpljs.json")).unwrap();
    assert_eq!(file["commit"], "3522e88f8f02dc5b046b426a06dcacf6cc85de10");
    file
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

fn bytes(v: &Value, key: &str) -> Vec<u8> {
    hex::decode(text(v, key)).unwrap()
}

fn keys(f: &Value) -> Keypair {
    Keypair::from_seed(&Seed::from_base58_with_type(text(f, "seed"), KeyType::Falcon).unwrap())
        .unwrap()
}

/// The fixture's payment as it is signed: its fields and its key.
fn unsigned(payment: &Value) -> Value {
    let mut tx = payment["transaction"].clone();
    tx["SigningPubKey"] = Value::String(text(payment, "publicKey").to_string());
    tx
}

#[test]
fn the_seed_derives_xrplds_and_xrpljss_key_and_address() {
    let file = file();
    let (kp, payment) = (&file["keypairs"], &file["payment"]);
    assert_eq!(text(kp, "seed"), "sp6JdwovBCsiwnMhXuvZGZtPUoGVj");
    assert_eq!(text(kp, "seed"), text(payment, "seed"));
    let seed = Seed::from_base58_with_type(text(kp, "seed"), KeyType::Falcon).unwrap();
    assert_eq!(hex::encode_upper(seed.as_bytes()), text(kp, "seedHex"));
    let keys = keys(kp);
    assert_eq!(keys.public_key(), bytes(kp, "publicKey"));
    assert_eq!(keys.public_key(), bytes(payment, "publicKey"));
    assert_eq!(keys.public_key().len(), falcon::PUBLIC_KEY_LEN);
    assert_eq!(keys.classic_address(), text(kp, "address"));
    assert_eq!(keys.classic_address(), "rEhdoydvjTGJ5L3UQE2vn9Du2nQDNt1gtK");
    // rippled Falcon.cpp:171-172, kSeededPublicKeyHash: xrpld, xrpl.js and
    // the SDK agree on this seed byte for byte.
    assert_eq!(
        hex::encode_upper(sha512_half(keys.public_key())),
        "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE"
    );
}

#[test]
fn the_payment_encodes_to_the_fixtures_signing_data() {
    let file = file();
    let (kp, payment) = (&file["keypairs"], &file["payment"]);
    let data = encode_for_signing(&unsigned(payment)).unwrap();
    assert_eq!(hex::encode_upper(&data), text(kp, "signingData"));
    assert!(data.starts_with(b"STX\0"));
    // 979 bytes, the 897-byte key among them (spec §D).
    assert_eq!(data.len(), 979);
    // The same through the signing path, which sets SigningPubKey itself.
    let signed = sign_transaction(&payment["transaction"], &keys(kp)).unwrap();
    assert_eq!(encode_for_signing(&signed).unwrap(), data);
}

#[test]
fn pqcleans_signature_verifies() {
    let file = file();
    let (kp, payment) = (&file["keypairs"], &file["payment"]);
    let (public_key, data, signature) = (
        bytes(kp, "publicKey"),
        bytes(kp, "signingData"),
        bytes(kp, "signature"),
    );
    assert_eq!(
        (signature.len(), signature[0]),
        (falcon::SIGNATURE_LEN, 0x39)
    );
    assert!(falcon::verify(&public_key, &data, &signature).unwrap());
    assert!(verify_signing_data(&public_key, &data, &signature).unwrap());
    // Over the raw signing data, not its hash.
    assert!(!falcon::verify_digest(&public_key, &sha512_half(&data), &signature).unwrap());
    let mut other = data.clone();
    *other.last_mut().unwrap() ^= 1;
    assert!(!falcon::verify(&public_key, &other, &signature).unwrap());
    // As the signed transaction, and as the fixture's blob.
    let blob = bytes(payment, "signedBlob");
    let decoded = decode_transaction_binary(&blob).unwrap();
    assert_eq!(text(&decoded, "TxnSignature"), text(kp, "signature"));
    assert!(verify_transaction(&decoded).unwrap());
    assert_eq!(encode_transaction_json(&decoded).unwrap(), blob);
}

/// A payment a standalone `xrpld` of `xrplf/falcon` signed: 1,644 bytes,
/// with the hash `xrpld` gave.
#[test]
fn xrplds_signed_payment_decodes_and_verifies() {
    let file = file();
    let (kp, payment) = (&file["keypairs"], &file["payment"]);
    let blob = bytes(payment, "xrpldSignedBlob");
    assert_eq!(blob.len(), 1644);
    let decoded = decode_transaction_binary(&blob).unwrap();
    assert_eq!(text(&decoded, "Account"), text(payment, "address"));
    assert_eq!(text(&decoded, "SigningPubKey"), text(payment, "publicKey"));
    let signature = bytes(&decoded, "TxnSignature");
    assert_eq!((signature.len(), signature[0]), (666, 0x39));
    assert!(verify_transaction(&decoded).unwrap());
    // Its signing data is the fixture's: the same payment, the same key.
    assert_eq!(
        hex::encode_upper(encode_for_signing(&decoded).unwrap()),
        text(kp, "signingData")
    );
    assert_eq!(encode_transaction_json(&decoded).unwrap(), blob);
    assert_eq!(
        transaction_id(&blob).to_string(),
        text(payment, "xrpldHash")
    );
    // xrpld signs randomized too: its signature is not PQClean's in the
    // other fixture, and so its ID differs.
    assert_ne!(signature, bytes(kp, "signature"));
}

#[test]
fn the_sdks_own_signature_makes_xrplds_blob_layout() {
    let file = file();
    let (kp, payment) = (&file["keypairs"], &file["payment"]);
    let keys = keys(kp);
    let signed = sign_transaction(&payment["transaction"], &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let ours = bytes(&signed, "TxnSignature");
    assert!(falcon::verify(keys.public_key(), &bytes(kp, "signingData"), &ours).unwrap());

    // The blobs are the same byte for byte except the 666 signature bytes:
    // the same fields, in the same order, with the same VL prefixes.
    let blob = encode_transaction_json(&signed).unwrap();
    let theirs = bytes(payment, "xrpldSignedBlob");
    let xrplds = bytes(&decode_transaction_binary(&theirs).unwrap(), "TxnSignature");
    assert_eq!(blob.len(), theirs.len());
    let at = theirs
        .windows(xrplds.len())
        .position(|w| w == xrplds.as_slice())
        .unwrap();
    assert_eq!(&theirs[at - 3..at], [0x74, 0xC2, 0xD9]);
    assert_eq!(blob[..at], theirs[..at]);
    assert_eq!(blob[at + 666..], theirs[at + 666..]);
    assert_eq!(blob[at..at + 666], ours[..]);
}

/// The fixture's PQClean signature regenerates byte for byte: the harness
/// that made it fed `randombytes` a byte counter, so the nonce is 00 01 .. 27
/// (the signature's bytes 1..41, `pqclean.c:286-299`) and the sampler seed,
/// drawn next, 28 29 .. 57 (`pqclean.c:176, 191`). Signing with those 88
/// bytes gives exactly its 666 bytes: the SDK's signing path is PQClean's,
/// and the random bytes reach it in PQClean's order. (The spec, §L.3, left
/// this signature verify-only; a counter that restarts at 0 for the seed
/// does not give it.)
#[test]
fn the_fixtures_pqclean_signature_regenerates_from_a_byte_counter() {
    let file = file();
    let kp = &file["keypairs"];
    let keys = keys(kp);
    let data = bytes(kp, "signingData");
    let theirs = bytes(kp, "signature");
    let counter: [u8; 88] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let (nonce, sampler_seed) = counter.split_at(40);
    let nonce: [u8; 40] = nonce.try_into().unwrap();
    let sampler_seed: [u8; 48] = sampler_seed.try_into().unwrap();
    assert_eq!(theirs[1..41], nonce);
    let ours = falcon::test_vectors::sign_with_randomness(
        keys.private_key(),
        &data,
        &nonce,
        &sampler_seed,
    )
    .unwrap();
    assert_eq!(ours, theirs);
    // A sampler seed that restarts the counter is another signature (which
    // verifies too).
    let restarted: [u8; 48] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let other = falcon::test_vectors::sign_with_randomness(
        keys.private_key(),
        &data,
        &nonce,
        &restarted,
    )
    .unwrap();
    assert_ne!(other, theirs);
    assert!(falcon::verify(keys.public_key(), &data, &other).unwrap());
}
