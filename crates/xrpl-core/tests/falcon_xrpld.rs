//! Falcon keys and signatures from a real `xrpld`: a standalone, offline
//! build of XRPLF's `xrplf/alphanet-uov-falcon` @`8b755aec22` (the branch
//! AlphaNet composes; `xrpld --version` `0.0.0-dev+8b755ae`), with
//! `QuantumFalcon` enabled, answering `wallet_propose`, `validation_create`,
//! `sign` and `channel_authorize` with `key_type: falcon`
//! (`tests/vectors/falcon_xrpld.json`, made 2026-12-08; throwaway keys).
//!
//! - 100 seeds: the SDK derives `xrpld`'s 897-byte public key, its address
//!   and its `ht…` account token for each, byte for byte. These are the
//!   multi-seed vectors `xrpld`'s and xrpl.js's tests lack (spec §L.1:
//!   only seed 00..0F was cross-checked before); the first is that seed.
//! - 8 of them as node keys: the `hf…` NodePublic token and the 1756-character
//!   `L9…` NodePrivate token `validation_create` gives hold the SDK's keys,
//!   the **secret key byte for byte** included.
//! - 8 payments `xrpld` signed offline (`STX\0`, raw) and 8 payment channel
//!   claims (`CLM\0`, raw) verify, and the SDK's own signatures make the
//!   same blobs but for the signature bytes.
//!
//! To add vectors: run `scripts/record_falcon_xrpld.py` (`collect`, then
//! `shape`; it holds the `xrpld` config too) against an `xrpld` of a later
//! pin, or with more seeds; every row is checked.

#![cfg(feature = "falcon")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::address::{decode_key_token, encode_key_token, KeyToken};
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::{
    falcon, sha512_half, sign_transaction, verify_payment_channel_claim, verify_signing_data,
    verify_transaction, KeyType, Keypair, Seed,
};
use xrpl_core::hashes::transaction_id;

fn file() -> Value {
    let file: Value = serde_json::from_str(include_str!("vectors/falcon_xrpld.json")).unwrap();
    assert_eq!(file["xrpld_version"], "xrpld version 0.0.0-dev+8b755ae");
    file
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

fn keys(seed_hex: &str) -> Keypair {
    let seed: [u8; 16] = hex::decode(seed_hex).unwrap().try_into().unwrap();
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Falcon)).unwrap()
}

#[test]
fn all_100_wallet_propose_answers_match() {
    let file = file();
    let wallets = file["wallets"].as_array().unwrap();
    assert_eq!(wallets.len(), 100);
    for wallet in wallets {
        let seed = text(wallet, "seed_hex");
        assert_eq!(text(wallet, "key_type"), "falcon");
        let keys = keys(seed);
        assert_eq!(
            hex::encode_upper(keys.public_key()),
            text(wallet, "public_key_hex"),
            "seed {seed}"
        );
        assert_eq!(
            keys.classic_address(),
            text(wallet, "account_id"),
            "seed {seed}"
        );
        let token = encode_key_token(KeyToken::AccountPublic, keys.public_key()).unwrap();
        assert_eq!(token.as_str(), text(wallet, "public_key"), "seed {seed}");
        assert!(token.starts_with("ht") && token.len() == 1232);
        // And the token reads back to the key.
        let decoded =
            decode_key_token(KeyToken::AccountPublic, text(wallet, "public_key")).unwrap();
        assert_eq!(&*decoded, keys.public_key());
    }
    // The first seed is rippled's and xrpl.js's (00..0F).
    assert_eq!(
        text(&wallets[0], "seed_hex"),
        "000102030405060708090A0B0C0D0E0F"
    );
    let first = hex::decode(text(&wallets[0], "public_key_hex")).unwrap();
    assert_eq!(
        hex::encode_upper(sha512_half(&first)),
        "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE"
    );
}

/// `validation_create` derives the same key pair from the same seed
/// (`ValidationCreate.cpp:46-65` of `xrplf/falcon`) and writes it as node
/// tokens: the secret key in it is the SDK's, byte for byte.
#[test]
fn validation_create_holds_the_same_keys_as_node_tokens() {
    let file = file();
    let extras = file["extras"].as_array().unwrap();
    assert_eq!(extras.len(), 8);
    for extra in extras {
        let keys = keys(text(extra, "seed_hex"));
        let answer = &extra["validation_create"];
        assert_eq!(text(answer, "key_type"), "falcon");
        let public = text(answer, "validation_public_key");
        assert_eq!((public.len(), &public[..2]), (1232, "hf"));
        assert_eq!(
            encode_key_token(KeyToken::NodePublic, keys.public_key())
                .unwrap()
                .as_str(),
            public
        );
        let secret = text(answer, "validation_private_key");
        assert_eq!((secret.len(), &secret[..2]), (1756, "L9"));
        let decoded = decode_key_token(KeyToken::NodePrivate, secret).unwrap();
        assert_eq!(&*decoded, keys.private_key());
        assert_eq!(
            encode_key_token(KeyToken::NodePrivate, keys.private_key())
                .unwrap()
                .as_str(),
            secret
        );
        // The secret token alone gives the key pair.
        let again = Keypair::from_private_key(KeyType::Falcon, &decoded).unwrap();
        assert_eq!(again.public_key(), keys.public_key());
    }
}

#[test]
fn xrplds_signed_payments_verify() {
    let file = file();
    for extra in file["extras"].as_array().unwrap() {
        let keys = keys(text(extra, "seed_hex"));
        let answer = &extra["sign"];
        let blob = hex::decode(text(answer, "tx_blob")).unwrap();
        assert_eq!(blob.len(), 1644);
        let decoded = decode_transaction_binary(&blob).unwrap();
        assert!(verify_transaction(&decoded).unwrap());
        assert_eq!(transaction_id(&blob).to_string(), text(answer, "hash"));
        assert_eq!(encode_transaction_json(&decoded).unwrap(), blob);
        assert_eq!(
            text(&decoded, "SigningPubKey"),
            hex::encode_upper(keys.public_key())
        );
        let theirs = hex::decode(text(&decoded, "TxnSignature")).unwrap();
        assert_eq!((theirs.len(), theirs[0]), (666, 0x39));
        // Over the raw signing data of the payment as it was given.
        let mut unsigned = answer["tx_json"].clone();
        unsigned["SigningPubKey"] = Value::String(hex::encode_upper(keys.public_key()));
        let data = encode_for_signing(&unsigned).unwrap();
        assert!(falcon::verify(keys.public_key(), &data, &theirs).unwrap());
        // The SDK's own signature: the same blob but for the 666 bytes.
        let ours = sign_transaction(&answer["tx_json"], &keys).unwrap();
        let ours_blob = encode_transaction_json(&ours).unwrap();
        assert_eq!(ours_blob.len(), blob.len());
        let at = blob
            .windows(666)
            .position(|w| w == theirs.as_slice())
            .unwrap();
        assert_eq!(ours_blob[..at], blob[..at]);
        assert_eq!(ours_blob[at + 666..], blob[at + 666..]);
    }
}

#[test]
fn xrplds_channel_claims_verify() {
    let file = file();
    for extra in file["extras"].as_array().unwrap() {
        let keys = keys(text(extra, "seed_hex"));
        let answer = &extra["channel_authorize"];
        let channel = text(answer, "channel_id");
        let amount: u64 = text(answer, "amount").parse().unwrap();
        let signature = text(answer, "signature");
        assert_eq!(signature.len(), 2 * 666);
        let public_key = hex::encode_upper(keys.public_key());
        assert!(verify_payment_channel_claim(channel, amount, signature, &public_key).unwrap());
        assert!(
            !verify_payment_channel_claim(channel, amount + 1, signature, &public_key).unwrap()
        );
        // CLM\0 ‖ channel ‖ drops, raw.
        let mut data = b"CLM\0".to_vec();
        data.extend_from_slice(&hex::decode(channel).unwrap());
        data.extend_from_slice(&amount.to_be_bytes());
        let signature = hex::decode(signature).unwrap();
        assert!(verify_signing_data(keys.public_key(), &data, &signature).unwrap());
    }
}
