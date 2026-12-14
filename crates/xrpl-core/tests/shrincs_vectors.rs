//! SHRINCS against the vectors of the draft and of XRPLF's two
//! implementations (`tests/vectors/shrincs_xrpld_xrpljs.json`, with sources):
//!
//! - the draft's (SHRINCS/shrincs-bip `f6ec72b`) two vector CSVs, as
//!   xrpl.js's fixture carries them, pinned by their SHA-256s (the same
//!   bytes AppliedPQC/shrincs-rs `4bef57d3b9` and `xrpld` test against): all
//!   six key generations, all six signatures verified, and the stateless one
//!   signed again byte for byte, as `xrpld`'s test does;
//! - `xrpld`'s XRPL vectors (`Shrincs.cpp:450-478` at `a867de5e66`): the
//!   account key and address of a seed, a validator signing key, the depth-0
//!   key of a validator token's SHRINCS seed, and a stateful signature at
//!   counter 0 over SHA-512Half of a message;
//! - xrpl.js's account key of the seed of entropy `00..0F`;
//! - the lengths `xrpld` refuses, and a flipped byte anywhere.

#![cfg(feature = "shrincs")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_core::address::{encode_key_token, KeyToken};
use xrpl_core::crypto::shrincs::{self, test_vectors, Role, SignaturePath};
use xrpl_core::crypto::{sha512_half, verify_signing_data, KeyType, Keypair, Seed};

/// The SHA-256s of the draft's two CSVs (`test_vectors/*.csv` at `f6ec72b`).
const KEYGEN_CSV_SHA256: &str = "bb95274a3fdcca72c7743fe0f4336827e62bab92f8a048320edacfc0548f672a";
const SIGNATURES_CSV_SHA256: &str =
    "d63891b6bbc7076b8e7b2b7e8c8e6a8ed346d45f1b2f77c2d37f49a9e21c364a";

fn file() -> Value {
    serde_json::from_str(include_str!("vectors/shrincs_xrpld_xrpljs.json")).unwrap()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

fn unhex(text: &str) -> Vec<u8> {
    hex::decode(text).unwrap()
}

/// A CSV of the draft, checked against its SHA-256: its rows (header
/// dropped), each a list of fields.
fn csv(name: &str, sha256: &str) -> Vec<Vec<String>> {
    let file = file();
    let csv = text(&file["xrpljs"], name);
    assert_eq!(
        hex::encode(Sha256::digest(csv.as_bytes())),
        sha256,
        "{name}"
    );
    let mut lines = csv.lines().filter(|l| !l.is_empty());
    lines.next().unwrap();
    lines
        .map(|l| l.split(',').map(str::to_owned).collect())
        .collect()
}

/// The leaf a stateful signature at `counter` uses (the draft's
/// `shrincs_sf_leaf_select`): for an unbalanced tree of depth `d`, counter
/// `k` < `d` is index 1 at height 254 − `k`, and `d` index 0 at 255 − `d`;
/// for a balanced one of depth `D`, index `k` at 255 − `D`.
fn leaf(structure: [u8; 2], counter: u64) -> SignaturePath {
    let depth = u64::from(structure[1]);
    let (leaf_height, leaf_index) = match structure[0] {
        0 if counter < depth => (254 - counter, 1),
        0 => (255 - depth, 0),
        _ => (255 - depth, counter),
    };
    SignaturePath::Stateful {
        leaf_height: u8::try_from(leaf_height).unwrap(),
        leaf_index,
    }
}

fn with_header(key: &[u8]) -> Vec<u8> {
    let mut out = vec![shrincs::PUBLIC_KEY_HEADER];
    out.extend_from_slice(key);
    out
}

/// Every row of the draft's `keygen.csv`: `shrincs_keygen` of the seed and
/// structure gives the row's 82-byte secret key and 48-byte public key.
#[test]
fn the_drafts_key_generation_rows() {
    let rows = csv("bipKeygenCsv", KEYGEN_CSV_SHA256);
    assert_eq!(rows.len(), 6);
    for row in rows {
        let seed: [u8; 48] = unhex(&row[0]).try_into().unwrap();
        let structure: [u8; 2] = unhex(&row[1]).try_into().unwrap();
        let (secret, public_key) = test_vectors::keygen(&seed, structure).unwrap();
        assert_eq!(*secret, unhex(&row[2]), "{}", row[1]);
        assert_eq!(public_key, with_header(&unhex(&row[3])), "{}", row[1]);
        // The secret key reads back to the same public key.
        assert_eq!(shrincs::public_key(&secret).unwrap(), public_key);
    }
}

/// Every row of the draft's `signatures_valid.csv` verifies (empty context,
/// no added randomness, the message itself), its leaf is the one its counter
/// names, and the stateless row is signed again byte for byte, as `xrpld`'s
/// `Shrincs.cpp` does with `rs::shrincs::sign`. The stateful rows are
/// signed again by the library's own known answers (`halcyon-xrpl-shrincs`,
/// `tests/kat.rs`); the SDK's stateful signer meets `xrpld`'s stateful
/// vector byte for byte in `shrincs_stateful.rs`.
#[test]
fn the_drafts_signature_rows() {
    let rows = csv("bipSignaturesCsv", SIGNATURES_CSV_SHA256);
    assert_eq!(rows.len(), 6);
    let mut stateless = 0;
    for row in &rows {
        let (secret, public_key, message) = (unhex(&row[0]), unhex(&row[1]), unhex(&row[2]));
        assert!(
            row[3].is_empty() && row[4].is_empty(),
            "ctx and opt_rand are empty"
        );
        let signature = unhex(&row[6]);
        let key = with_header(&public_key);
        assert_eq!(shrincs::public_key(&secret).unwrap(), key);
        assert!(test_vectors::verify_raw(&key, &message, &signature).unwrap());
        // Over SHA-512Half of the message it is another message.
        assert!(!test_vectors::verify_raw(&key, &sha512_half(&message), &signature).unwrap());
        let structure: [u8; 2] = secret[64..66].try_into().unwrap();
        if row[5].is_empty() {
            assert_eq!(
                shrincs::signature_path(&signature),
                Some(SignaturePath::Stateless)
            );
            let again = test_vectors::sign_stateless_raw(&secret, &message).unwrap();
            assert_eq!(again, signature);
            stateless += 1;
        } else {
            let counter: u64 = row[5].parse().unwrap();
            assert_eq!(
                shrincs::signature_path(&signature),
                Some(leaf(structure, counter)),
                "counter {counter}"
            );
        }
        for at in (0..signature.len()).step_by(97) {
            let mut changed = signature.clone();
            changed[at] ^= 0x01;
            assert!(!test_vectors::verify_raw(&key, &message, &changed).unwrap());
        }
    }
    assert_eq!(stateless, 1);
    let lengths: Vec<usize> = rows.iter().map(|r| r[6].len() / 2).collect();
    assert_eq!(lengths, [548, 580, 612, 5777, 1579, 4619]);
}

/// `xrpld`'s account vector: the seed's `shrincs` key (tag `XRPL SHRINCS
/// account`, structure `00 1F`) and its address.
#[test]
fn xrplds_account_key() {
    let v = &file()["xrpld"]["account"];
    let seed = Seed::from_base58_with_type(text(v, "seed"), KeyType::Shrincs).unwrap();
    assert_eq!(
        hex::encode_upper(seed.as_bytes()),
        "BE6A670A19B209E112146D0A7ED2AAD7"
    );
    let keys = Keypair::from_seed(&seed).unwrap();
    assert_eq!(hex::encode_upper(keys.public_key()), text(v, "public_key"));
    assert_eq!(keys.classic_address(), text(v, "address"));
    assert_eq!(keys.key_type(), KeyType::Shrincs);
    assert_eq!(keys.private_key().len(), shrincs::SECRET_KEY_LEN);
    assert_eq!(&keys.private_key()[64..66], &[0x00, 0x1F]);
    assert_eq!(
        &keys.private_key()[..48],
        shrincs::shrincs_seed(seed.as_bytes(), Role::Account).as_slice()
    );
    assert_eq!(text(v, "role_tag").as_bytes(), Role::Account.tag());
    let again = Keypair::from_private_key(KeyType::Shrincs, keys.private_key()).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    assert_eq!(again.classic_address(), keys.classic_address());
}

/// `xrpld`'s validator signing vector: tag `XRPL SHRINCS validator
/// signing`, structure `00 00`.
#[test]
fn xrplds_validator_signing_key() {
    let v = &file()["xrpld"]["validator_signing"];
    let seed = Seed::from_base58_with_type(text(v, "seed"), KeyType::Shrincs).unwrap();
    let (secret, public_key) =
        shrincs::derive_role_keypair(seed.as_bytes(), Role::ValidatorSigning).unwrap();
    assert_eq!(hex::encode_upper(&public_key), text(v, "public_key"));
    assert_eq!(&secret[64..66], &[0x00, 0x00]);
    let keys = shrincs::keypair(&seed, Role::ValidatorSigning).unwrap();
    assert_eq!(keys.public_key(), public_key);
    // Not the seed's account key.
    assert_ne!(Keypair::from_seed(&seed).unwrap().public_key(), public_key);
    // A depth-0 key signs, statelessly.
    let signature = keys.sign_message(b"VAL\0").unwrap();
    assert_eq!(signature.len(), shrincs::STATELESS_SIGNATURE_LEN);
    assert!(shrincs::verify(&public_key, b"VAL\0", &signature).unwrap());
    // A validator master key of the same seed is a third key.
    let master = shrincs::keypair(&seed, Role::ValidatorMaster).unwrap();
    assert_ne!(master.public_key(), public_key);
    assert_eq!(&master.private_key()[64..66], &[0x00, 0x1F]);
}

/// `xrpld`'s token vector: a `[validator_token]`'s 48-byte
/// `validation_secret_key` is the SHRINCS seed of a depth-0 key.
#[test]
fn xrplds_validator_token_key() {
    let v = &file()["xrpld"]["token_seed"];
    let seed = unhex(text(v, "shrincs_seed"));
    assert_eq!(seed, (0u8..48).collect::<Vec<_>>());
    let (secret, public_key) = shrincs::validator_token_keypair(&seed).unwrap();
    assert_eq!(hex::encode_upper(&public_key), text(v, "public_key"));
    assert_eq!(&secret[..48], &seed[..]);
    assert_eq!(&secret[64..66], &[0x00, 0x00]);
    // The public key starts with the seed's pk_seed (bytes 32..48).
    assert_eq!(&public_key[1..17], &seed[32..48]);
    for len in [0, 32, 47, 49, 82] {
        assert!(shrincs::validator_token_keypair(&vec![0; len]).is_err());
    }
}

/// `xrpld`'s stateful vector: the account key's signature at counter 0 over
/// SHA-512Half(`"SHRINCS stateful"`), 548 bytes, leaf 1 at height 254.
#[test]
fn xrplds_stateful_signature() {
    let file = file();
    let v = &file["xrpld"]["stateful"];
    let key = unhex(text(&file["xrpld"]["account"], "public_key"));
    let message = text(v, "message").as_bytes();
    let signature = unhex(text(v, "signature"));
    assert_eq!(signature.len(), shrincs::MIN_SIGNATURE_LEN);
    assert_eq!(
        shrincs::signature_path(&signature),
        Some(leaf([0x00, 0x1F], 0))
    );
    assert!(shrincs::verify(&key, message, &signature).unwrap());
    assert!(verify_signing_data(&key, message, &signature).unwrap());
    assert!(shrincs::verify_digest(&key, &sha512_half(message), &signature).unwrap());
    assert!(test_vectors::verify_raw(&key, &sha512_half(message), &signature).unwrap());
    // Over the raw message it is another message; so is one changed letter.
    assert!(!test_vectors::verify_raw(&key, message, &signature).unwrap());
    assert!(!shrincs::verify(&key, b"SHRINCS statefum", &signature).unwrap());
    assert!(!shrincs::verify(&key, message, &signature[..547]).unwrap());
    for at in (0..signature.len()).step_by(97) {
        let mut changed = signature.clone();
        changed[at] ^= 0x01;
        assert!(
            !shrincs::verify(&key, message, &changed).unwrap(),
            "byte {at}"
        );
    }
    let other = unhex(text(&file["xrpld"]["validator_signing"], "public_key"));
    assert!(!shrincs::verify(&other, message, &signature).unwrap());
}

/// xrpl.js's fixture key: the seed of entropy `00..0F`, its account key;
/// xrpl.js writes the secret key with `F7` in front (83 bytes), the SDK and
/// `xrpld` hold the 82.
#[test]
fn xrpljs_account_key() {
    let js = &file()["xrpljs"];
    let seed = Seed::from_base58_with_type(text(js, "seed"), KeyType::Shrincs).unwrap();
    assert_eq!(hex::encode_upper(seed.as_bytes()), text(js, "seedHex"));
    let keys = Keypair::from_seed(&seed).unwrap();
    assert_eq!(hex::encode_upper(keys.public_key()), text(js, "publicKey"));
    let js_private = unhex(text(js, "privateKey"));
    assert_eq!(js_private.len(), 83);
    assert_eq!(js_private[0], 0xF7);
    assert_eq!(&js_private[1..], keys.private_key());
    assert_eq!(&js_private[65..67], &[0x00, 0x1F]);
    assert!(Keypair::from_private_key(KeyType::Shrincs, &js_private).is_err());
    assert_eq!(
        hex::encode_upper(sha512_half(&[0xAB; 40])),
        text(js, "messageSha512Half")
    );
    // What xrpl.js's stateless path signs for a message, the SDK signs too.
    let signature = keys.sign_message(&[0xAB; 40]).unwrap();
    assert_eq!(
        signature,
        test_vectors::sign_stateless_raw(keys.private_key(), &sha512_half(&[0xAB; 40])).unwrap()
    );
}

/// The lengths `xrpld` refuses before it reads a byte (`Shrincs.cpp:637-647`),
/// through every way in.
#[test]
fn the_lengths_xrpld_refuses() {
    let keys = Keypair::from_seed(&Seed::from_bytes([0x31; 16], KeyType::Shrincs)).unwrap();
    let signature = keys.sign_message(b"message").unwrap();
    assert!(shrincs::verify(keys.public_key(), b"message", &signature).unwrap());
    let mut longer = signature.clone();
    longer.push(0);
    let mut cases: Vec<&[u8]> = [0, 547, 4620, 5776]
        .iter()
        .map(|&n| &signature[..n])
        .collect();
    cases.push(&longer);
    for bad in cases {
        assert!(!shrincs::is_signature_len(bad.len()));
        assert!(!shrincs::verify(keys.public_key(), b"message", bad).unwrap());
        assert!(!verify_signing_data(keys.public_key(), b"message", bad).unwrap());
    }
}

/// A SHRINCS key's four tokens: 74 characters for the 49-byte key, 119 for
/// the 82-byte secret key.
#[test]
fn key_tokens() {
    let keys = Keypair::from_seed(&Seed::from_bytes([0x32; 16], KeyType::Shrincs)).unwrap();
    for (kind, len, start) in [
        (KeyToken::NodePublic, 74, "sL"),
        (KeyToken::AccountPublic, 74, "su"),
    ] {
        let token = encode_key_token(kind, keys.public_key()).unwrap();
        assert_eq!(token.len(), len);
        assert!(token.starts_with(start));
        assert_eq!(
            *xrpl_core::address::decode_key_token(kind, &token).unwrap(),
            keys.public_key()
        );
    }
    for kind in [KeyToken::NodePrivate, KeyToken::AccountSecret] {
        let token = encode_key_token(kind, keys.private_key()).unwrap();
        assert_eq!(token.len(), 119);
        assert!(token.starts_with('h'));
        assert_eq!(
            *xrpl_core::address::decode_key_token(kind, &token).unwrap(),
            keys.private_key()
        );
    }
    // A 49-byte key that does not start F7 has no token.
    let mut other = keys.public_key().to_vec();
    other[0] = 0xF6;
    assert!(encode_key_token(KeyToken::NodePublic, &other).is_err());
}
