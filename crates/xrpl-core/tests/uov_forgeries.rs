//! UOV forgeries fail. For a signature over raw signing data and one over a
//! 32-byte digest (a validation's or proposal's signing hash):
//!
//! - every byte of the signature (all 135: the 119 bytes of `w` and the
//!   16-byte salt), of the message, and of the public key's 16-byte seed,
//!   changed in turn, makes verification fail;
//! - signatures of the wrong length, and keys of the wrong length or type,
//!   are refused without a panic;
//! - a UOV signature under a secp256k1 or Ed25519 key, and theirs under a UOV
//!   key form, are refused;
//! - a signature over the digest is not one over the raw message;
//! - a transaction signed by reference with one byte of its signature
//!   changed is `Invalid`, not `Unresolved`.
//!
//! A byte of `P3` (the rest of the public key) is not in this list: it is
//! multiplied by the coefficient wᵢ·wⱼ of its entry, so where that is zero
//! the change does not reach the result, and pqov accepts the signature too.
//! The `uov-oracle` tests compare such verdicts with pqov's own.
//!
//! Each byte is changed by flipping all its bits (`^ 0xFF`) and, separately,
//! its lowest bit (`^ 0x01`).

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::json;
use xrpl_core::codec::Definitions;
use xrpl_core::crypto::pq_key::{self, PqKeys};
use xrpl_core::crypto::{
    sha512_half, sign_transaction, uov, verify_signing_data, verify_transaction_with_keys, KeyType,
    Keypair, Seed, SignatureCheck,
};

fn flipped(bytes: &[u8], at: usize, mask: u8) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] ^= mask;
    out
}

/// Every byte of `signature`, of `message` and of the key's seed (its first
/// 16 bytes), flipped in turn with both masks: none verifies.
fn every_flip_fails(public_key: &[u8], message: &[u8], signature: &[u8]) -> usize {
    assert!(uov::verify(public_key, message, signature).unwrap());
    let mut tried = 0;
    for mask in [0xFF, 0x01] {
        for at in 0..signature.len() {
            assert!(
                !uov::verify(public_key, message, &flipped(signature, at, mask)).unwrap(),
                "signature byte {at} ^ {mask:#04x}"
            );
            tried += 1;
        }
        for at in 0..message.len() {
            assert!(
                !uov::verify(public_key, &flipped(message, at, mask), signature).unwrap(),
                "message byte {at} ^ {mask:#04x}"
            );
            tried += 1;
        }
        for at in 0..16 {
            assert!(
                !uov::verify(&flipped(public_key, at, mask), message, signature).unwrap(),
                "key seed byte {at} ^ {mask:#04x}"
            );
            tried += 1;
        }
    }
    tried
}

#[test]
fn a_flipped_byte_never_verifies() {
    let seed = [0x5A; uov::SEED_LEN];
    let (public_key, secret) = uov::keypair(&seed);
    let message: Vec<u8> = b"STX\0"
        .iter()
        .copied()
        .chain((0u8..60).map(|b| b.wrapping_mul(7)))
        .collect();
    let signature = secret
        .sign_with_salt(&message, &[0x3C; uov::SALT_LEN])
        .unwrap();
    let raw = every_flip_fails(&public_key, &message, &signature);
    // A validation signs its 32-byte signing hash itself.
    let digest = sha512_half(b"VAL\0...the fields...");
    let signature = secret
        .sign_with_salt(&digest, &[0xC3; uov::SALT_LEN])
        .unwrap();
    let digested = every_flip_fails(&public_key, &digest, &signature);
    // Not the raw message's: the digest is the message.
    assert!(!uov::verify(&public_key, b"VAL\0...the fields...", &signature).unwrap());
    println!("UOV forgeries: {} flipped inputs refused", raw + digested);
}

#[test]
fn wrong_lengths_and_types_are_refused() {
    let seed = [0x21; uov::SEED_LEN];
    let public_key = uov::public_key(&seed).unwrap();
    let signature = uov::sign_with_salt(&seed, b"m", &[1; uov::SALT_LEN]).unwrap();
    for len in (0..uov::SIGNATURE_LEN).chain([uov::SIGNATURE_LEN + 1, 2420]) {
        let mut wrong = signature.clone();
        wrong.resize(len, 0);
        assert!(
            !uov::verify(&public_key, b"m", &wrong).unwrap(),
            "{len}-byte signature"
        );
    }
    for len in [0, 16, 46_590, 46_592, 46_593] {
        assert!(
            uov::verify(&vec![7; len], b"m", &signature).is_err(),
            "{len}-byte key"
        );
    }
    let form = pq_key::key_form(&public_key).unwrap();
    assert!(verify_signing_data(&form, b"m", &signature).unwrap());
    // Another type byte, or a byte short: not a UOV key form, so not a UOV key.
    assert!(verify_signing_data(&flipped(&form, 1, 0x03), b"m", &signature).is_err());
    assert!(verify_signing_data(&form[..form.len() - 1], b"m", &signature).is_err());
    // Across schemes.
    let ed = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519)).unwrap();
    let secp = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Secp256k1)).unwrap();
    assert!(!verify_signing_data(ed.public_key(), b"m", &signature).unwrap_or(false));
    assert!(!verify_signing_data(secp.public_key(), b"m", &signature).unwrap_or(false));
    assert!(!verify_signing_data(&form, b"m", &ed.sign_message(b"m").unwrap()).unwrap());
    assert!(!verify_signing_data(&form, b"m", &secp.sign_message(b"m").unwrap()).unwrap());
}

/// A transaction signed by reference with a changed signature byte is
/// `Invalid`: the reference resolves, and the signature fails.
#[test]
fn a_changed_signature_by_reference_is_invalid() {
    let keys = Keypair::from_seed(&Seed::from_bytes([0x77; 16], KeyType::Uov)).unwrap();
    let published = PqKeys::new([keys.verifying_key().to_vec()]);
    Definitions::alphanet().scope(|| {
        let tx = json!({"TransactionType": "AccountSet", "Account": keys.classic_address(),
            "Fee": "10", "Sequence": 1, "NetworkID": 24100});
        let signed = sign_transaction(&tx, &keys).unwrap();
        assert_eq!(
            verify_transaction_with_keys(&signed, &published).unwrap(),
            SignatureCheck::Valid
        );
        let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
        for at in [0, 60, 118, 119, 134] {
            let mut forged = signed.clone();
            forged["TxnSignature"] = json!(hex::encode_upper(flipped(&signature, at, 0x01)));
            assert_eq!(
                verify_transaction_with_keys(&forged, &published).unwrap(),
                SignatureCheck::Invalid,
                "byte {at}"
            );
        }
    });
}
