//! Ledgers an `xrpld` of XRPLF's `xrplf/quantum` branch made under the
//! `WitnessSeparation` amendment (commit `683bd971f0`, standalone, with
//! `Quantum`, `WitnessSeparation` and `OnChainManifests` enabled at genesis):
//! `tests/fixtures/witness_separation_683bd97.json`, recorded by the
//! post-quantum referee's second run on 2026-12-08.
//!
//! It holds the 20 ledgers of that run that have a transaction, as the
//! `ledger` method answers with `binary`, `transactions`, `expand` and API
//! version 2, and each of the 20 transactions as it was submitted (the
//! `tx_blob` `submit` or `submit_multisigned` answered). They cover single
//! and multi-signed ML-DSA-44 payments, payments signed by account reference
//! (21-byte `SigningPubKey`), both `PQKeySet` proofs and a delete by
//! `PQKeyID` (one `tecNO_PERMISSION`), a `SignerListSet`, a `SetRegularKey`
//! and a `SetManifest`.
//!
//! What this checks, against `Ledger.cpp:582-593` (`Ledger::rawTxInsert`):
//!
//! - [`verify_ledger_response`] verifies every ledger: each stored blob is
//!   keyed by the `hash` beside it, and the leaves rebuild the header's
//!   `transaction_hash`, whose hash is the `ledger_hash`.
//! - Each stored blob is exactly [`witness_separated_blob`] of the submitted
//!   transaction, whose ID is the leaf's key: the SDK strips the same fields
//!   `xrpld` does (`TxnSignature`, `Signers`, `PQKeySignature`, a
//!   `SetManifest`'s empty `TxnSignature`), and keeps the rest byte for byte.
//! - The old leaf rule (each leaf keyed by its blob's own hash) fails on every
//!   one of these ledgers.

// The codec, the hashes and the ledger module need the `std` feature.
#![cfg(feature = "std")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use std::collections::BTreeSet;
use xrpl_core::hashes::transaction_id;
use xrpl_core::ledger::{
    signatures_omitted, transaction_tree_hash, verify_ledger_response, witness_separated_blob,
};
use xrpl_core::types::Hash256;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/witness_separation_683bd97.json")).unwrap()
}

#[test]
fn every_ledger_verifies_by_the_hash_beside_each_stored_transaction() {
    let fixture = fixture();
    let ledgers = fixture["ledgers"].as_array().unwrap();
    assert_eq!(ledgers.len(), 20);
    let mut types = BTreeSet::new();
    let mut count = 0;
    for answer in ledgers {
        let ledger = verify_ledger_response(answer).unwrap();
        assert_eq!(
            ledger.hash.to_string(),
            answer["ledger_hash"].as_str().unwrap()
        );
        for tx in &ledger.transactions {
            count += 1;
            assert!(tx.signatures_omitted, "{}", tx.id);
            assert_ne!(transaction_id(&tx.tx_blob), tx.id);
            let json = tx.tx_json().unwrap();
            for field in ["TxnSignature", "Signers", "PQKeySignature"] {
                assert!(json.get(field).is_none(), "{}: {field}", tx.id);
            }
            assert!(signatures_omitted(&json));
            types.insert(json["TransactionType"].as_str().unwrap().to_string());
        }
        // The old rule: keyed by each blob's own hash, the leaves rebuild another root.
        let old_rule = transaction_tree_hash(
            ledger
                .transactions
                .iter()
                .map(|t| (t.tx_blob.as_slice(), t.meta.as_slice())),
        )
        .unwrap();
        assert_ne!(old_rule, ledger.header.transaction_hash);
    }
    assert_eq!(count, 20);
    let want: BTreeSet<String> = [
        "PQKeySet",
        "Payment",
        "SetManifest",
        "SetRegularKey",
        "SignerListSet",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(types, want);
}

#[test]
fn each_stored_blob_is_the_submitted_transaction_without_its_signatures() {
    let fixture = fixture();
    let submitted = fixture["submitted"].as_object().unwrap();
    let mut by_reference = 0;
    let mut by_reference_in_signers = 0;
    let mut with_key_signature = 0;
    let mut multi_signed = 0;
    for answer in fixture["ledgers"].as_array().unwrap() {
        for tx in verify_ledger_response(answer).unwrap().transactions {
            let full = hex::decode(submitted[&tx.id.to_string()].as_str().unwrap()).unwrap();
            assert_eq!(transaction_id(&full), tx.id);
            assert_eq!(
                witness_separated_blob(&full).unwrap(),
                tx.tx_blob,
                "{}",
                tx.id
            );
            let json = xrpl_core::codec::decode_transaction_binary(&full).unwrap();
            let is_reference = |v: &Value| v["SigningPubKey"].as_str().map(str::len) == Some(42);
            by_reference += usize::from(is_reference(&json));
            by_reference_in_signers += json["Signers"].as_array().map_or(0, |s| {
                s.iter().filter(|e| is_reference(&e["Signer"])).count()
            });
            with_key_signature += usize::from(json.get("PQKeySignature").is_some());
            multi_signed += usize::from(json.get("Signers").is_some());
        }
    }
    // Signed by reference: proof (a) and two payments (master key, regular
    // key), and one multi-signer; proof (b) once; two multi-signed payments.
    assert_eq!(
        (
            by_reference,
            by_reference_in_signers,
            with_key_signature,
            multi_signed
        ),
        (3, 1, 1, 2)
    );
}

#[test]
fn a_changed_stored_transaction_or_id_is_refused() {
    let fixture = fixture();
    let answer = fixture["ledgers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| {
            l["ledger"]["transactions"]
                .as_array()
                .is_some_and(|t| !t.is_empty())
        })
        .unwrap()
        .clone();
    // Another ID beside the stored blob: the tree does not rebuild.
    let mut renamed = answer.clone();
    renamed["ledger"]["transactions"][0]["hash"] = Value::String(Hash256([0x11; 32]).to_string());
    assert!(verify_ledger_response(&renamed).is_err());
    // One byte of the stored blob changed (its last, in an account ID): refused.
    let mut changed = answer.clone();
    let blob = changed["ledger"]["transactions"][0]["tx_blob"]
        .as_str()
        .unwrap()
        .to_string();
    let mut bytes = hex::decode(&blob).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    changed["ledger"]["transactions"][0]["tx_blob"] = Value::String(hex::encode_upper(&bytes));
    assert!(verify_ledger_response(&changed).is_err());
}
