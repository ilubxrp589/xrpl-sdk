//! A sphincs (SLH-DSA-SHA2-128s) wallet and payment from xrpl.js's
//! `xrplf/sphincs` branch (@`422442b001`), stored unchanged in
//! `tests/vectors/slhdsa_xrpljs.json` with their sources and SHA-256:
//!
//! - `keypairs` (`packages/ripple-keypairs/test/fixtures/sphincs.json`): the
//!   key slhdsa-c (the code `xrpld` compiles) derives from the seed of
//!   entropy 00..0F, a payment's signing data and slhdsa-c's signature over
//!   it, and `xrpld`'s cross-implementation vector (`Sphincs.cpp`,
//!   `kSeededPublicKeyHash` and `kSeededSignatureHash`: the signature of
//!   the bytes 00..1F with `addrnd` = 0x5A × 16);
//! - `payment` (`packages/xrpl/test/fixtures/rippled/sphincsPayment.json`):
//!   the payment as JSON, xrpl.js's signed blob, and the blob and hash a
//!   standalone `xrpld` of `xrplf/sphincs` made by signing it offline.
//!
//! The SDK derives the same seed, key, address and tokens, encodes the
//! payment to the same signing data, verifies slhdsa-c's and `xrpld`'s
//! signatures, gives `xrpld`'s hash, and makes the cross-implementation
//! signature byte for byte (its SHA-512Half is the one `xrpld` pins).

#![cfg(feature = "slhdsa")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::address::{encode_key_token, encode_seed, KeyToken};
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::slhdsa::{self, test_vectors};
use xrpl_core::crypto::{
    sha512_half, sign_transaction, verify_signing_data, verify_transaction, KeyType, Keypair, Seed,
};
use xrpl_core::hashes::transaction_id;

fn file() -> Value {
    let file: Value = serde_json::from_str(include_str!("vectors/slhdsa_xrpljs.json")).unwrap();
    assert_eq!(file["commit"], "422442b0019b3fd9bc8bc72659152a2029bb8827");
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

fn wallet() -> Keypair {
    let fixture = &file()["keypairs"];
    Keypair::from_seed(
        &Seed::from_base58_with_type(text(fixture, "seed"), KeyType::Sphincs).unwrap(),
    )
    .unwrap()
}

/// Seed → key → address → tokens, as slhdsa-c and xrpl.js give them, and
/// as rippled's own test pins (`SphincsAmendment_test.cpp:760-778`).
#[test]
fn the_seed_gives_the_fixture_key_address_and_tokens() {
    let fixture = &file()["keypairs"];
    let seed_hex: [u8; 16] = bytes(fixture, "seedHex").try_into().unwrap();
    assert_eq!(
        encode_seed(&seed_hex, KeyType::Sphincs),
        text(fixture, "seed")
    );
    let keys = wallet();
    assert_eq!(keys.public_key(), bytes(fixture, "publicKey"));
    assert_eq!(
        keys.public_key(),
        hex::decode("F52E3163E853BA48FAF24874FCB9FFC10E724D2A89AD0637E16D7D191C6FA1B80C").unwrap()
    );
    // xrpl.js writes the private key as F5 ‖ the 64-byte FIPS 205 secret key;
    // xrpld and the SDK keep the 64 bytes.
    let js_private = bytes(fixture, "privateKey");
    assert_eq!((js_private.len(), js_private[0]), (65, 0xF5));
    assert_eq!(keys.private_key(), &js_private[1..]);
    assert_eq!(keys.classic_address(), text(fixture, "address"));
    assert_eq!(keys.classic_address(), "rttzSwqc7szsNFgPoRFk1qgwMajehKCXV");
    assert_eq!(
        hex::encode_upper(sha512_half(keys.public_key())),
        text(fixture, "publicKeySha512Half")
    );
    assert_eq!(
        encode_key_token(KeyToken::AccountPublic, keys.public_key())
            .unwrap()
            .as_str(),
        "aKWCjojZHXQq4W4RGrQepWYU4dbC7SkNYuKFEKgbAoMQ4Xv7UNT3"
    );
    assert_eq!(
        encode_key_token(KeyToken::NodePublic, keys.public_key())
            .unwrap()
            .as_str(),
        "nHTEjgDGhSz1YtHsP7ePTH18dbUadWi9QoxuL9EAWTnRQDcXzJRp"
    );
    // The keygen input of the seed (spec §C, reproduced there).
    assert_eq!(
        hex::encode_upper(*test_vectors::keygen_seed(&seed_hex)),
        "F37DE1C0705C46BED73D2EE73B595FA4B10598306C17EE6D91E92FA836E32C44\
         2E3163E853BA48FAF24874FCB9FFC10E"
    );
}

/// `xrpld`'s cross-implementation vector: the SDK's own signing code, with
/// `addrnd` = 0x5A × 16 in place of the random bytes, signs 00..1F to the
/// signature whose SHA-512Half `xrpld` (`kSeededSignatureHash`), slhdsa-c
/// and @noble/post-quantum pin: the same 7,856 bytes.
#[test]
fn the_cross_implementation_signature_is_byte_identical() {
    let fixture = &file()["keypairs"];
    let keys = wallet();
    let message = bytes(fixture, "crossMessage");
    assert_eq!(message, (0u8..32).collect::<Vec<_>>());
    let addrnd: [u8; 16] = bytes(fixture, "crossAddrnd").try_into().unwrap();
    assert_eq!(addrnd, [0x5A; 16]);
    let signature = test_vectors::sign_with_addrnd(keys.private_key(), &message, &addrnd).unwrap();
    assert_eq!(signature.len(), slhdsa::SIGNATURE_LEN);
    assert_eq!(
        hex::encode_upper(sha512_half(&signature)),
        text(fixture, "crossSignatureSha512Half")
    );
    assert_eq!(
        hex::encode_upper(sha512_half(&signature)),
        "A00B2D3A6B5A75B659A23D322BF04EF326E9F7453D7A4CE866C9D461B75E544A"
    );
    assert!(slhdsa::verify(keys.public_key(), &message, &signature).unwrap());
}

/// slhdsa-c's signature over the payment's signing data verifies; over
/// other data it does not.
#[test]
fn the_slhdsa_c_signature_verifies() {
    let fixture = &file()["keypairs"];
    let keys = wallet();
    let data = bytes(fixture, "signingData");
    let signature = bytes(fixture, "signature");
    assert_eq!(signature.len(), slhdsa::SIGNATURE_LEN);
    assert!(verify_signing_data(keys.public_key(), &data, &signature).unwrap());
    let mut other = data.clone();
    *other.last_mut().unwrap() ^= 1;
    assert!(!verify_signing_data(keys.public_key(), &other, &signature).unwrap());
    // The payment's JSON encodes to the same signing data.
    let payment = &file()["payment"];
    let tx = &payment["transaction"];
    let mut unsigned = tx.clone();
    unsigned["SigningPubKey"] = Value::String(hex::encode_upper(keys.public_key()));
    assert_eq!(encode_for_signing(&unsigned).unwrap(), data);
}

/// Both signed blobs (xrpl.js's with slhdsa-c's signature, and `xrpld`'s)
/// decode, verify, re-encode to themselves; `xrpld`'s hashes to
/// `xrpldHash` (EA94D628…). A flipped signature byte is refused.
#[test]
fn the_signed_payments_verify() {
    let payment = &file()["payment"];
    let keys = wallet();
    for name in ["signedBlob", "xrpldSignedBlob"] {
        let blob = bytes(payment, name);
        let tx = decode_transaction_binary(&blob).unwrap();
        assert_eq!(tx["SigningPubKey"], hex::encode_upper(keys.public_key()));
        assert_eq!(tx["Account"], text(payment, "address"));
        assert!(verify_transaction(&tx).unwrap(), "{name}");
        assert_eq!(encode_transaction_json(&tx).unwrap(), blob);
        let mut flipped = tx.clone();
        let mut signature = hex::decode(text(&tx, "TxnSignature")).unwrap();
        signature[100] ^= 0x01;
        flipped["TxnSignature"] = Value::String(hex::encode_upper(&signature));
        assert!(!verify_transaction(&flipped).unwrap());
    }
    let blob = bytes(payment, "xrpldSignedBlob");
    assert_eq!(
        transaction_id(&blob).to_string(),
        text(payment, "xrpldHash")
    );
    assert_eq!(
        text(payment, "xrpldHash"),
        "EA94D6288733A6ECC49BE99772D06342A9069EA08CA7BF84EA3795AB8D94FD1E"
    );
}

/// The SDK signs the same payment: hedged, so another signature, laid out
/// exactly as `xrpld`'s (same length, same fields, same order).
#[test]
fn the_sdk_signs_the_payment_as_xrpld_lays_it_out() {
    let payment = &file()["payment"];
    let keys = wallet();
    let signed = sign_transaction(&payment["transaction"], &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let ours = encode_transaction_json(&signed).unwrap();
    let theirs = bytes(payment, "xrpldSignedBlob");
    assert_eq!(ours.len(), theirs.len());
    // ... SigningPubKey, then TxnSignature (74 DE EF and 7,856 bytes), then
    // Account and Destination (81 14 and 83 14, 20 bytes each).
    let tail = 2 * 22;
    let head = ours.len() - tail - slhdsa::SIGNATURE_LEN;
    assert_eq!(ours[..head], theirs[..head]);
    assert_eq!(ours[head - 3..head], [0x74, 0xDE, 0xEF]);
    assert_eq!(ours[ours.len() - tail..], theirs[theirs.len() - tail..]);
    assert_ne!(
        ours[head..ours.len() - tail],
        theirs[head..theirs.len() - tail]
    );
}
