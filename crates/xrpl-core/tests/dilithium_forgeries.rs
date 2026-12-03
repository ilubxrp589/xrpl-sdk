//! Forgeries fail. For a signed transaction (ML-DSA-44 over its raw signing
//! data) and for a validation-style signature (over a 32-byte digest):
//!
//! - every single byte of the signature (all 2420), of the public key (all
//!   1312) and of the message, changed in turn, makes verification fail;
//! - signatures and keys of the wrong length are refused, without a panic;
//! - a dilithium signature under a secp256k1 or Ed25519 key, and theirs
//!   under a dilithium key, are refused;
//! - a signature over the digest is not one over the raw message, nor the
//!   other way round.
//!
//! Each byte is changed by flipping all its bits (`^ 0xFF`) and, separately,
//! its lowest bit (`^ 0x01`). Run with `--nocapture` to see the counts.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use xrpl_core::codec::encode_for_signing;
use xrpl_core::crypto::{
    dilithium, sha512_half, sign_transaction, verify_signing_data, verify_transaction, KeyType,
    Keypair, Seed,
};

fn dilithium_keys(seed: u8) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes([seed; 16], KeyType::Dilithium)).unwrap()
}

/// How many of `0..n` `accepted` says yes to, over a few threads (each
/// check decodes a key and verifies a signature, so thousands of them add
/// up). Three at most: the two flip tests may run at once, and the build
/// machines are shared.
fn count_accepted(n: usize, accepted: impl Fn(usize) -> bool + Sync) -> usize {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(3));
    let accepted = &accepted;
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|t| scope.spawn(move || (t..n).step_by(threads).filter(|&i| accepted(i)).count()))
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    })
}

fn flipped(bytes: &[u8], at: usize, mask: u8) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] ^= mask;
    out
}

/// Every byte of the signature, the key and the message, flipped in turn
/// (both masks); none may verify. `verify` must answer `Ok(false)`: every
/// input here is a well-formed length.
fn every_flip_fails(
    what: &str,
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
    verify: impl Fn(&[u8], &[u8], &[u8]) -> Result<bool, xrpl_core::CoreError> + Sync,
) {
    assert!(
        verify(public_key, message, signature).unwrap(),
        "{what}: the original verifies"
    );
    let refused = |r: Result<bool, _>| matches!(r, Ok(false));
    for mask in [0xFF, 0x01] {
        let sig = count_accepted(signature.len(), |i| {
            !refused(verify(public_key, message, &flipped(signature, i, mask)))
        });
        let key = count_accepted(public_key.len(), |i| {
            !refused(verify(&flipped(public_key, i, mask), message, signature))
        });
        let msg = count_accepted(message.len(), |i| {
            !refused(verify(public_key, &flipped(message, i, mask), signature))
        });
        println!(
            "{what}, ^{mask:#04X}: signature {}/{} flips rejected, public key {}/{}, message {}/{}",
            signature.len() - sig,
            signature.len(),
            public_key.len() - key,
            public_key.len(),
            message.len() - msg,
            message.len()
        );
        assert_eq!(
            (sig, key, msg),
            (0, 0, 0),
            "{what}: a changed byte verified"
        );
    }
}

#[test]
fn every_flip_of_a_signed_transaction_fails() {
    let keys = dilithium_keys(21);
    let tx = serde_json::json!({"TransactionType": "Payment",
        "Account": keys.classic_address(), "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Amount": "1000000", "Fee": "12", "Sequence": 3});
    let signed = sign_transaction(&tx, &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let data = encode_for_signing(&signed).unwrap();
    let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
    assert_eq!(signature.len(), 2420);
    every_flip_fails(
        "transaction (raw STX\\0 signing data)",
        keys.public_key(),
        &data,
        &signature,
        verify_signing_data,
    );
    // And as a whole transaction: a changed field, or another key's
    // signature, fails verify_transaction.
    let mut changed = signed.clone();
    changed["Amount"] = serde_json::json!("1000001");
    assert!(!verify_transaction(&changed).unwrap());
    let other = dilithium_keys(22);
    let mut swapped = signed.clone();
    swapped["TxnSignature"] =
        serde_json::json!(hex::encode_upper(other.sign_message(&data).unwrap()));
    assert!(!verify_transaction(&swapped).unwrap());
}

#[test]
fn every_flip_of_a_digest_signature_fails() {
    let keys = dilithium_keys(23);
    let digest = sha512_half(b"VAL\0 a validation's fields");
    let signature = dilithium::sign_digest(keys.private_key(), &digest).unwrap();
    every_flip_fails(
        "validation-style (32-byte digest)",
        keys.public_key(),
        &digest,
        &signature,
        |k, m, s| dilithium::verify_digest(k, m.try_into().unwrap(), s),
    );
}

#[test]
fn wrong_lengths_are_refused_without_a_panic() {
    let keys = dilithium_keys(24);
    let message = b"STX\0 some fields";
    let signature = keys.sign_message(message).unwrap();
    let mut refused = 0;
    for len in [0usize, 1, 2419, 2421, 4840] {
        let mut wrong = signature.repeat(2);
        wrong.truncate(len);
        assert!(!dilithium::verify(keys.public_key(), message, &wrong).unwrap());
        assert!(!verify_signing_data(keys.public_key(), message, &wrong).unwrap());
        refused += 1;
    }
    println!("signatures of 0, 1, 2419, 2421 and 4840 bytes: {refused}/5 refused");
    // A key of any length but 1312 is not a dilithium key: an error from
    // dilithium::verify, and never a yes from verify_signing_data (which
    // reads 33 bytes as secp256k1 or Ed25519, anything else as an error).
    let mut keys_refused = 0;
    let lengths = [0usize, 1, 32, 33, 64, 1311, 1313, 2560, 2624];
    for len in lengths {
        let mut wrong = keys.public_key().repeat(2);
        wrong.truncate(len);
        for first in [None, Some(0xED), Some(0x02)] {
            if let (Some(b), Some(slot)) = (first, wrong.first_mut()) {
                *slot = b;
            }
            assert!(matches!(
                dilithium::verify(&wrong, message, &signature),
                Err(xrpl_core::CoreError::InvalidKeyLength { expected: 1312, .. })
            ));
            assert!(!matches!(
                verify_signing_data(&wrong, message, &signature),
                Ok(true)
            ));
        }
        keys_refused += 1;
    }
    println!(
        "keys of {lengths:?} bytes: {keys_refused}/{} refused",
        lengths.len()
    );
    // Through verify_transaction: a dilithium signature with a key cut short.
    let tx = serde_json::json!({"TransactionType": "AccountSet",
        "Account": keys.classic_address(), "Fee": "12", "Sequence": 1});
    let mut signed = sign_transaction(&tx, &keys).unwrap();
    let key = signed["SigningPubKey"].as_str().unwrap().to_string();
    signed["SigningPubKey"] = serde_json::json!(key[..2 * 1311]);
    assert!(!matches!(verify_transaction(&signed), Ok(true)));
}

#[test]
fn a_signature_under_the_wrong_key_type_is_refused() {
    let pq = dilithium_keys(25);
    let secp =
        Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5").unwrap()).unwrap();
    let ed =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    let message = b"STX\0 some fields";
    let pq_signature = pq.sign_message(message).unwrap();
    let mut cases = 0;
    // A dilithium signature under a secp256k1 or an Ed25519 key.
    for classic in [&secp, &ed] {
        assert!(!matches!(
            verify_signing_data(classic.public_key(), message, &pq_signature),
            Ok(true)
        ));
        cases += 1;
    }
    // Their signatures under the dilithium key.
    for classic in [&secp, &ed] {
        let signature = classic.sign_message(message).unwrap();
        assert!(verify_signing_data(classic.public_key(), message, &signature).unwrap());
        assert!(!verify_signing_data(pq.public_key(), message, &signature).unwrap());
        assert!(!dilithium::verify(pq.public_key(), message, &signature).unwrap());
        // Padded to 2420 bytes, still refused.
        let mut padded = signature.clone();
        padded.resize(2420, 0);
        assert!(!dilithium::verify(pq.public_key(), message, &padded).unwrap());
        cases += 1;
    }
    // Another dilithium key's signature.
    let other = dilithium_keys(26);
    assert!(!verify_signing_data(other.public_key(), message, &pq_signature).unwrap());
    cases += 1;
    println!("signatures under the wrong key or key type: {cases}/5 refused");
}

#[test]
fn a_digest_signature_is_not_a_message_signature() {
    let keys = dilithium_keys(27);
    let data = b"STX\0 the transaction's fields".to_vec();
    let digest = sha512_half(&data);
    let over_data = dilithium::sign(keys.private_key(), &data).unwrap();
    let over_digest = dilithium::sign_digest(keys.private_key(), &digest).unwrap();
    assert!(dilithium::verify(keys.public_key(), &data, &over_data).unwrap());
    assert!(dilithium::verify_digest(keys.public_key(), &digest, &over_digest).unwrap());
    // Crossed: refused both ways.
    assert!(!dilithium::verify_digest(keys.public_key(), &digest, &over_data).unwrap());
    assert!(!dilithium::verify(keys.public_key(), &data, &over_digest).unwrap());
    assert!(!verify_signing_data(keys.public_key(), &data, &over_digest).unwrap());
    println!("digest signature as a message signature, and the reverse: 2/2 refused");
}
