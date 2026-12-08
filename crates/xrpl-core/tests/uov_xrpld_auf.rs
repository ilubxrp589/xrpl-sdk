//! UOV against an `xrpld` of the commit AlphaNet runs: a standalone, offline
//! `xrpld` built from XRPLF's `xrplf/alphanet-uov-falcon` @`8b755aec22`
//! (127.0.0.1 only, `QuantumUOV` enabled at genesis) answered
//! `wallet_propose`, `validation_create`, an offline `sign`,
//! `channel_authorize` and `server_definitions` with `key_type: uov`
//! (`tests/vectors/uov_xrpld_auf.json`; nothing was submitted). The SDK
//! derives the same keys from the same seeds, verifies `xrpld`'s signature,
//! and holds the same post-quantum numbers.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_core::codec::definitions::{Definitions, Profile, ALPHANET_DEFINITIONS_JSON};
use xrpl_core::crypto::pq_key::{self, PqKeys};
use xrpl_core::crypto::{verify_transaction_with_keys, KeyType, Keypair, Seed, SignatureCheck};

fn fixture() -> Value {
    serde_json::from_str(include_str!("vectors/uov_xrpld_auf.json")).unwrap()
}

/// The UOV key pair of a 16-byte family seed, given in hex.
fn keys(seed_hex: &Value) -> Keypair {
    let bytes: [u8; 16] = hex::decode(seed_hex.as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    Keypair::from_seed(&Seed::from_bytes(bytes, KeyType::Uov)).unwrap()
}

/// `wallet_propose key_type=uov`: the address, the 21-byte reference and the
/// key form, from the same family seed.
#[test]
fn wallet_propose() {
    let f = fixture();
    let wallets = f["wallet_propose"].as_array().unwrap();
    assert!(wallets.len() >= 20);
    for w in wallets {
        let k = keys(&w["master_seed_hex"]);
        assert_eq!(w["key_type"], "uov");
        assert_eq!(k.classic_address(), w["account_id"].as_str().unwrap());
        assert_eq!(
            hex::encode_upper(k.public_key()),
            w["public_key"].as_str().unwrap()
        );
        assert_eq!(w["public_key"], w["public_key_hex"]);
        assert_eq!(w["key_form_len"], 46_593);
        assert_eq!(
            hex::encode_upper(Sha256::digest(k.verifying_key())),
            w["key_form_sha256"].as_str().unwrap()
        );
    }
}

/// `validation_create key_type=uov`: the validator reference and the 32-byte
/// seed (no base58 form).
#[test]
fn validation_create() {
    let f = fixture();
    for v in f["validation_create"].as_array().unwrap() {
        let k = keys(&v["seed_hex"]);
        assert_eq!(
            hex::encode_upper(k.private_key()),
            v["validation_private_key"].as_str().unwrap()
        );
        let reference = pq_key::validator_reference(k.verifying_key()).unwrap();
        assert_eq!(
            hex::encode_upper(reference),
            v["validation_public_key"].as_str().unwrap()
        );
        assert_eq!(
            hex::encode_upper(Sha256::digest(k.verifying_key())),
            v["key_form_sha256"].as_str().unwrap()
        );
    }
}

/// An offline `sign` by `xrpld` (its own random salt): the transaction
/// carries the reference, and the SDK verifies `xrpld`'s signature with the
/// key form, as a `PQPublicKey` entry holds it. AlphaNet's numbers, without
/// AlphaNet's network (the standalone server's network is 0).
#[test]
fn xrpld_signatures_verify() {
    let f = fixture();
    let numbers = Definitions::from_server_definitions(
        &serde_json::from_str::<Value>(ALPHANET_DEFINITIONS_JSON).unwrap(),
    )
    .unwrap();
    assert_eq!(numbers.profile(), Some(Profile::AlphaNet));
    let mut verified = 0;
    for s in f["sign"].as_array().unwrap() {
        if s["status"] != "success" {
            println!(
                "xrpld refused to sign: {} {}",
                s["error"], s["error_message"]
            );
            continue;
        }
        let k = keys(&s["seed_hex"]);
        assert_eq!(
            s["key_form"].as_str().unwrap(),
            hex::encode_upper(k.verifying_key())
        );
        let tx = numbers
            .decode(&hex::decode(s["tx_blob"].as_str().unwrap()).unwrap())
            .unwrap();
        assert_eq!(
            tx["SigningPubKey"].as_str().unwrap(),
            hex::encode_upper(k.public_key())
        );
        assert_eq!(tx["TxnSignature"].as_str().unwrap().len(), 2 * 135);
        let published = PqKeys::new([k.verifying_key().to_vec()]);
        let check = numbers
            .scope(|| verify_transaction_with_keys(&tx, &published))
            .unwrap();
        assert_eq!(check, SignatureCheck::Valid);
        // One byte changed: invalid.
        let mut forged = tx.clone();
        let mut signature = hex::decode(tx["TxnSignature"].as_str().unwrap()).unwrap();
        signature[3] ^= 1;
        forged["TxnSignature"] = Value::String(hex::encode_upper(signature));
        let check = numbers
            .scope(|| verify_transaction_with_keys(&forged, &published))
            .unwrap();
        assert_eq!(check, SignatureCheck::Invalid);
        verified += 1;
    }
    println!("{verified} xrpld UOV signatures verified");
}

/// `channel_authorize` refuses a UOV key (a claim names its key in full,
/// and a UOV key has no such form there).
#[test]
fn channel_claims_are_refused() {
    let f = fixture();
    assert_ne!(f["channel_authorize"]["status"], "success");
}

/// The build's `server_definitions` holds exactly AlphaNet's post-quantum
/// numbers (its hash differs: AlphaNet's build carries 24 more branches).
#[test]
fn the_post_quantum_numbers_are_alphanets() {
    let f = fixture();
    let pq = &f["server_definitions"]["post_quantum"];
    let alphanet = Definitions::alphanet();
    for (name, code) in pq["TRANSACTION_TYPES"].as_object().unwrap() {
        assert_eq!(
            i64::from(alphanet.transaction_type_code(name).unwrap()),
            code.as_i64().unwrap(),
            "{name}"
        );
    }
    for (name, code) in pq["LEDGER_ENTRY_TYPES"].as_object().unwrap() {
        assert_eq!(
            i64::from(alphanet.ledger_entry_type_code(name).unwrap()),
            code.as_i64().unwrap(),
            "{name}"
        );
    }
    for (name, code) in pq["TRANSACTION_RESULTS"].as_object().unwrap() {
        assert_eq!(
            i64::from(alphanet.transaction_result_code(name).unwrap()),
            code.as_i64().unwrap(),
            "{name}"
        );
    }
    let fields = pq["FIELDS"].as_array().unwrap();
    assert_eq!(fields.len(), 7);
    for field in fields {
        let def = alphanet.field(field[0].as_str().unwrap()).unwrap();
        assert_eq!(i64::from(def.field_code), field[1]["nth"].as_i64().unwrap());
        assert_eq!(
            def.is_signing,
            field[1]["isSigningField"].as_bool().unwrap()
        );
    }
    assert_eq!(pq["TRANSACTION_TYPES"].as_object().unwrap().len(), 2);
    assert_eq!(pq["TRANSACTION_RESULTS"].as_object().unwrap().len(), 5);
}
