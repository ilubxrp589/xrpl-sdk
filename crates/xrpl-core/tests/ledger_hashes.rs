//! Ledger hashes against a real ledger: mainnet ledger 107852951 (34
//! transactions), recorded from `rippled` 3.4.1's `ledger` method (API
//! version 2), both as binary with the transactions expanded and as JSON.

// The codec and the ledger module need the `std` feature.
#![cfg(feature = "std")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::hashes::transaction_id;
use xrpl_core::ledger::{
    transaction_tree_hash, transaction_tree_hash_with_ids, verify_ledger_response,
    witness_separated_blob, LedgerHeader,
};
use xrpl_core::types::Hash256;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/mainnet_ledger_107852951.json")).unwrap()
}

#[test]
fn the_json_header_hashes_to_the_ledger_hash() {
    let json = &fixture()["json"];
    let header = LedgerHeader::from_json(&json["ledger"]).unwrap();
    assert_eq!(
        header.hash().to_string(),
        json["ledger_hash"].as_str().unwrap()
    );
    // The binary header is the same header.
    let binary = &fixture()["binary"]["ledger"]["ledger_data"];
    assert_eq!(
        hex::encode_upper(header.to_bytes()),
        binary.as_str().unwrap()
    );
}

#[test]
fn the_transactions_rebuild_the_transaction_hash() {
    let verified = verify_ledger_response(&fixture()["binary"]).unwrap();
    assert_eq!(verified.transactions.len(), 34);
    assert_eq!(verified.header.ledger_index, 107_852_951);
    assert!(verified.validated);
    let tx = verified.transactions[0].tx_json().unwrap();
    assert!(tx.get("TransactionType").is_some());
    assert!(verified.transactions[0]
        .meta_json()
        .unwrap()
        .get("TransactionResult")
        .is_some());
}

/// Metadata decoded from a real ledger's bytes is `rippled`'s JSON, so it
/// reads as `TransactionMetadata` (the result by name, as `rippled` writes it).
#[test]
fn decoded_metadata_is_rippleds_json() {
    let verified = verify_ledger_response(&fixture()["binary"]).unwrap();
    for tx in &verified.transactions {
        let meta = tx.meta_json().unwrap();
        assert!(meta["TransactionResult"]
            .as_str()
            .unwrap()
            .starts_with("te"));
        let typed: xrpl_core::transaction::TransactionMetadata =
            serde_json::from_value(meta).unwrap();
        assert!(!typed.affected_nodes.is_empty());
    }
}

#[test]
fn a_missing_or_changed_transaction_is_caught() {
    let mut answer = fixture()["binary"].clone();
    let txs = answer["ledger"]["transactions"].as_array_mut().unwrap();
    let removed = txs.pop().unwrap();
    let err = verify_ledger_response(&answer).unwrap_err();
    assert!(err.to_string().contains("transaction_hash"), "{err}");

    // Changed metadata changes the tree too.
    let mut answer = fixture()["binary"].clone();
    let meta = answer["ledger"]["transactions"][0]["meta_blob"]
        .as_str()
        .unwrap()
        .to_string();
    let last = if meta.ends_with('0') { "1" } else { "0" };
    answer["ledger"]["transactions"][0]["meta_blob"] =
        Value::from(format!("{}{last}", &meta[..meta.len() - 1]));
    assert!(verify_ledger_response(&answer).is_err());

    // A transaction that is not the one its hash names.
    let mut answer = fixture()["binary"].clone();
    answer["ledger"]["transactions"][0]["hash"] = Value::from("11".repeat(32));
    assert!(verify_ledger_response(&answer)
        .unwrap_err()
        .to_string()
        .contains("written beside it"));

    // A header that does not hash to the ledger_hash named.
    let mut answer = fixture()["binary"].clone();
    answer["ledger_hash"] = Value::from("00".repeat(32));
    assert!(verify_ledger_response(&answer)
        .unwrap_err()
        .to_string()
        .contains("ledger_hash"));
    drop(removed);
}

#[test]
fn order_does_not_matter() {
    let verified = verify_ledger_response(&fixture()["binary"]).unwrap();
    let mut pairs: Vec<(&[u8], &[u8])> = verified
        .transactions
        .iter()
        .map(|t| (t.tx_blob.as_slice(), t.meta.as_slice()))
        .collect();
    pairs.reverse();
    assert_eq!(
        transaction_tree_hash(pairs).unwrap(),
        verified.header.transaction_hash
    );
    assert_eq!(transaction_tree_hash([]).unwrap(), Hash256::ZERO);
}

/// The mainnet ledger re-built as a ledger with WitnessSeparation would hold
/// it (`xrpld` `xrplf/quantum` @`683bd971f0`, `Ledger.cpp:582-593`): each
/// leaf holds the transaction without its signatures, keyed by the full
/// transaction's ID, and the header carries that tree's root. (The real
/// ledger did not have the amendment; this ledger is made here, with its own
/// header and hash, to test the rule on 34 real transactions. A ledger an
/// `xrpld` made under the amendment is checked in `witness_separation.rs`.)
fn witness_separated(answer: &Value) -> Value {
    let mut answer = answer.clone();
    let txs = answer["ledger"]["transactions"].as_array_mut().unwrap();
    let mut leaves = Vec::new();
    for tx in txs.iter_mut() {
        let blob = hex::decode(tx["tx_blob"].as_str().unwrap()).unwrap();
        let meta = hex::decode(tx["meta_blob"].as_str().unwrap()).unwrap();
        let stored = witness_separated_blob(&blob).unwrap();
        // A Batch inner transaction carries no signature: it is stored as it is.
        let inner = xrpl_core::codec::decode_transaction_binary(&blob).unwrap()["Flags"]
            .as_u64()
            .is_some_and(|f| f & 0x4000_0000 != 0);
        assert_eq!(stored == blob, inner);
        leaves.push((transaction_id(&blob), stored.clone(), meta));
        tx["tx_blob"] = Value::String(hex::encode_upper(&stored));
    }
    let root = transaction_tree_hash_with_ids(
        leaves
            .iter()
            .map(|(id, tx, meta)| (*id, tx.as_slice(), meta.as_slice())),
    )
    .unwrap();
    let data = hex::decode(answer["ledger"]["ledger_data"].as_str().unwrap()).unwrap();
    let mut header = LedgerHeader::from_bytes(&data).unwrap();
    header.transaction_hash = root;
    answer["ledger"]["ledger_data"] = Value::String(hex::encode_upper(header.to_bytes()));
    answer["ledger_hash"] = Value::String(header.hash().to_string());
    answer
}

#[test]
fn a_ledger_that_stores_transactions_without_signatures_verifies_by_hash() {
    let original = verify_ledger_response(&fixture()["binary"]).unwrap();
    let answer = witness_separated(&fixture()["binary"]);
    let verified = verify_ledger_response(&answer).unwrap();
    assert_eq!(verified.transactions.len(), 34);
    let mut omitted = 0;
    for (stored, full) in verified.transactions.iter().zip(&original.transactions) {
        // The ID is the full transaction's, proven by the tree.
        assert_eq!(stored.id, full.id);
        assert!(!full.signatures_omitted);
        assert_eq!(
            stored.tx_blob,
            witness_separated_blob(&full.tx_blob).unwrap()
        );
        let json = stored.tx_json().unwrap();
        assert!(json.get("TxnSignature").is_none() && json.get("Signers").is_none());
        if stored.signatures_omitted {
            omitted += 1;
            assert_ne!(transaction_id(&stored.tx_blob), stored.id);
            assert!(xrpl_core::ledger::signatures_omitted(&json));
        } else {
            // A Batch inner transaction: unchanged, and not "omitted" by xrpld's rule.
            assert_eq!(stored.tx_blob, full.tx_blob);
            assert!(!xrpl_core::ledger::signatures_omitted(&json));
        }
    }
    assert!(omitted > 20 && omitted < 34, "{omitted}");
    // The old leaf rule (each leaf keyed by its blob's own hash) does not
    // rebuild this ledger's root.
    let header_root = verified.header.transaction_hash;
    let old_rule = transaction_tree_hash(
        verified
            .transactions
            .iter()
            .map(|t| (t.tx_blob.as_slice(), t.meta.as_slice())),
    )
    .unwrap();
    assert_ne!(old_rule, header_root);
}

#[test]
fn a_witness_separated_ledger_with_a_wrong_hash_is_refused() {
    let answer = witness_separated(&fixture()["binary"]);
    // The transactions stored without their signatures (not Batch inner ones).
    let stripped: Vec<usize> = (0..34)
        .filter(|&i| {
            answer["ledger"]["transactions"][i]["tx_blob"]
                != fixture()["binary"]["ledger"]["transactions"][i]["tx_blob"]
        })
        .collect();
    let (first, second) = (stripped[0], stripped[1]);
    // A stored transaction named by another ID: the tree no longer rebuilds.
    let mut renamed = answer.clone();
    renamed["ledger"]["transactions"][first]["hash"] = Value::String("AB".repeat(32));
    let err = verify_ledger_response(&renamed).unwrap_err().to_string();
    assert!(err.contains("rebuild"), "{err}");
    // Two stored transactions swapped IDs: refused too.
    let mut swapped = answer.clone();
    let (a, b) = (
        swapped["ledger"]["transactions"][first]["hash"].clone(),
        swapped["ledger"]["transactions"][second]["hash"].clone(),
    );
    swapped["ledger"]["transactions"][first]["hash"] = b;
    swapped["ledger"]["transactions"][second]["hash"] = a;
    assert!(verify_ledger_response(&swapped).is_err());
    // No ID beside a stored transaction: it cannot be keyed, and the error says why.
    let mut unnamed = answer.clone();
    unnamed["ledger"]["transactions"][second]
        .as_object_mut()
        .unwrap()
        .remove("hash");
    let err = verify_ledger_response(&unnamed).unwrap_err().to_string();
    assert!(err.contains("WitnessSeparation"), "{err}");
    // A full (signed) transaction under a hash that is not its own is still refused.
    let mut wrong = fixture()["binary"].clone();
    wrong["ledger"]["transactions"][first]["hash"] = Value::String("CD".repeat(32));
    let err = verify_ledger_response(&wrong).unwrap_err().to_string();
    assert!(err.contains("not stored without its signatures"), "{err}");
}
