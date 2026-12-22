//! The lattice confidential MPT transactions of XRPLF's
//! `ConfidentialTransferLattice` amendment, against AlphaNet itself:
//!
//! - its live `server_definitions` (fetched 2026-12-14, hash `42FEACC3…`,
//!   `5f17c29`; since 2026-12-21 the SDK bundles `c755b98`'s `2E6A6538…`,
//!   which only adds to it);
//! - XRPLF's lattice drill on AlphaNet (2026-12-11: 13 transactions, 7 of
//!   them confidential, every one `tesSUCCESS`), kept as the `tx` answers
//!   were recorded in `tests/vectors/lattice_drill_alphanet_2026-12-11.json`:
//!   every transaction re-serializes to its size and hash, the 7
//!   confidential ones parse into the lattice models and pass their checks,
//!   their fees are what the lattice rules charge, the 16 ciphertext updates
//!   of their metadata are the crate's arithmetic, and the three register
//!   contexts are the ones their proofs were made for.
#![cfg(feature = "lattice")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use xrpl_core::codec::definitions::{Definitions, ALPHANET_DEFINITIONS_HASH};
use xrpl_core::hashes::{amendment_id, transaction_id};
use xrpl_core::lattice::{context, params, wire};
use xrpl_core::transaction::cost::{transaction_cost, transaction_cost_with_rules, FeeRules};
use xrpl_core::transaction::models::lattice::{LatticeTx, TemCode};
use xrpl_core::types::LedgerObject;

const DRILL: &str = include_str!("vectors/lattice_drill_alphanet_2026-12-11.json");
const DRILL_SHA256: &str = "82465cba9e32ea1ca64be0475b5a7d6ef20f323a5c51cc01e7e9ac272ee7e5bb";

/// The fields of a `tx` answer that are not the transaction's (API v2
/// writes a Payment's `Amount` also as `DeliverMax`, which is not
/// serialized).
const ANSWER_FIELDS: [&str; 9] = [
    "ctid",
    "date",
    "hash",
    "inLedger",
    "ledger_index",
    "meta",
    "status",
    "validated",
    "DeliverMax",
];

const CONFIDENTIAL: [&str; 7] = [
    "issuance-set",
    "convert-alice",
    "convert-bob",
    "merge-alice",
    "send",
    "merge-bob",
    "convertback",
];

fn drill() -> Value {
    assert_eq!(hex::encode(Sha256::digest(DRILL.as_bytes())), DRILL_SHA256);
    serde_json::from_str(DRILL).unwrap()
}

/// The transaction of step `name`, without the answer's own fields.
fn tx_of(d: &Value, name: &str) -> (Value, Value) {
    let step = d["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap();
    let answer = d["transactions"][step["hash"].as_str().unwrap()].clone();
    let mut tx = answer.clone();
    for f in ANSWER_FIELDS {
        tx.as_object_mut().unwrap().remove(f);
    }
    (tx, answer)
}

/// The definitions are AlphaNet's live answer: 2E6A6538 (`c755b98`; the
/// drill ran under 42FEACC3, `5f17c29`, which it only adds to), with the
/// lattice fields.
#[test]
fn the_alphanet_definitions_are_its_live_answer() {
    assert_eq!(
        ALPHANET_DEFINITIONS_HASH,
        "2E6A6538037E37F408722A0553C1A120C6E38DFBB927886E1B99A0D1C1824065"
    );
    let alphanet = Definitions::alphanet();
    assert_eq!(alphanet.hash(), Some(ALPHANET_DEFINITIONS_HASH));
    let adds = alphanet
        .field("ConfidentialAdds")
        .expect("ConfidentialAdds");
    assert_eq!((adds.type_code, adds.field_code), (16, 245)); // UInt8 245
                                                              // Its header: type 16 and field 245 both need their own bytes.
    let entry = json!({"LedgerEntryType": "MPToken", "ConfidentialAdds": 3});
    let bytes = alphanet.encode(&entry).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == [0x00, 0x10, 0xF5, 0x03]),
        "{}",
        hex::encode(&bytes)
    );
    assert_eq!(alphanet.decode(&bytes).unwrap(), entry);
    // The develop numbers have no such field.
    assert!(Definitions::develop().field("ConfidentialAdds").is_none());
}

/// 13/13: each transaction, written with AlphaNet's numbers, is its
/// recorded size and hashes to its recorded hash.
#[test]
fn every_drill_transaction_re_serializes_to_its_hash() {
    let d = drill();
    let alphanet = Definitions::alphanet();
    let mut done = 0;
    for step in d["steps"].as_array().unwrap() {
        let name = step["name"].as_str().unwrap();
        let (tx, _) = tx_of(&d, name);
        let bytes = alphanet
            .encode(&tx)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            bytes.len() as u64,
            step["tx_bytes"].as_u64().unwrap(),
            "{name}"
        );
        assert_eq!(
            transaction_id(&bytes).to_string(),
            step["hash"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(step["result"], "tesSUCCESS");
        // And reads back to the same transaction.
        assert_eq!(alphanet.decode(&bytes).unwrap(), tx, "{name}");
        done += 1;
    }
    assert_eq!(done, 13);
}

/// 7/7: the confidential transactions parse, strictly, into the lattice
/// models, write back to the same JSON, and pass the checks xrpld's
/// preflight makes.
#[test]
fn the_confidential_drill_transactions_parse_into_the_lattice_models() {
    let d = drill();
    let mut done = 0;
    for name in CONFIDENTIAL {
        let (tx, _) = tx_of(&d, name);
        let typed = LatticeTx::from_value(tx.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(typed.to_value().unwrap(), tx, "{name}");
        typed.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
        done += 1;
    }
    assert_eq!(done, 7);
}

/// 7/7: the fees the drill paid (base fee 10) are the lattice rules'.
#[test]
fn the_drill_s_fees_are_the_lattice_rules() {
    let d = drill();
    let on = FeeRules::from_enabled_amendments(&[amendment_id("ConfidentialTransferLattice")]);
    assert!(on.confidential_transfer_lattice);
    assert!(!FeeRules::default().confidential_transfer_lattice);
    let mut done = 0;
    for name in CONFIDENTIAL {
        let (tx, _) = tx_of(&d, name);
        let paid: u64 = tx["Fee"].as_str().unwrap().parse().unwrap();
        let cost = transaction_cost_with_rules(&tx, 0, on).unwrap();
        assert_eq!(cost.drops(10, 0), paid, "{name}");
        done += 1;
    }
    assert_eq!(done, 7);
}

#[test]
fn the_lattice_fee_rules() {
    let on = FeeRules::from_enabled_amendments(&[amendment_id("ConfidentialTransferLattice")]);
    let off = FeeRules::default();
    let base = |tx: Value, rules: FeeRules| {
        transaction_cost_with_rules(&tx, 0, rules)
            .unwrap()
            .base_fees
    };
    let t = |kind: &str| json!({"TransactionType": kind, "Account": "rA"});
    let with_proof =
        |kind: &str| json!({"TransactionType": kind, "Account": "rA", "ZKProof": "00"});
    for kind in [
        "ConfidentialMPTSend",
        "ConfidentialMPTConvertBack",
        "ConfidentialMPTClawback",
    ] {
        assert_eq!(base(t(kind), on), 35, "{kind}");
        assert_eq!(base(t(kind), off), 10, "{kind}");
    }
    assert_eq!(base(with_proof("ConfidentialMPTMergeInbox"), on), 35);
    assert_eq!(base(t("ConfidentialMPTMergeInbox"), on), 10);
    assert_eq!(base(with_proof("ConfidentialMPTMergeInbox"), off), 10);
    assert_eq!(base(with_proof("ConfidentialMPTConvert"), on), 10);
    for kind in [
        "ConfidentialMPTHolderKeyUpdate",
        "ConfidentialMPTMirrorUpdate",
    ] {
        assert_eq!(base(t(kind), on), 10, "{kind}");
    }
    assert_eq!(base(with_proof("MPTokenIssuanceSet"), on), 10);
    assert_eq!(base(t("MPTokenIssuanceSet"), on), 1);
    assert_eq!(base(with_proof("MPTokenIssuanceSet"), off), 1);
    // Signers add one base fee each, as ever.
    assert_eq!(
        transaction_cost_with_rules(&t("ConfidentialMPTSend"), 2, on)
            .unwrap()
            .base_fees,
        37
    );
    // Off is today's table, which transaction_cost keeps.
    for tx in [
        t("ConfidentialMPTSend"),
        with_proof("MPTokenIssuanceSet"),
        with_proof("ConfidentialMPTMergeInbox"),
    ] {
        assert_eq!(
            transaction_cost_with_rules(&tx, 1, off).unwrap(),
            transaction_cost(&tx, 1).unwrap()
        );
    }
    // A Batch prices its inner transactions under the same rules.
    let batch = json!({"TransactionType": "Batch", "Account": "rA",
        "RawTransactions": [{"RawTransaction": t("ConfidentialMPTSend")}]});
    assert_eq!(base(batch.clone(), on), 1 + 1 + 35);
    assert_eq!(base(batch, off), 1 + 1 + 10);
}

/// 3/3: the register proofs of the drill were made for these contexts.
#[test]
fn the_drill_s_register_contexts() {
    let d = drill();
    let raw =
        |address: &str| -> [u8; 20] { xrpl_core::address::decode_account_id(address).unwrap() };
    let issuance: [u8; 24] = hex::decode(d["issuance"].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let mut done = 0;
    for (name, want) in [
        (
            "issuance-set",
            "121CD0E625850C2C21C73638474F7672D070A408560D7CB94239807DF9681533",
        ),
        (
            "convert-alice",
            "F8605605CF285C07990F6DF3CE1FB322D27A83285A9F8A4E69744BE252D9D03F",
        ),
        (
            "convert-bob",
            "97C5137C8E4E1A5ED7E083CF7C6658650E3704A30C9EBE897B81F86A8D4F0E77",
        ),
    ] {
        let (tx, _) = tx_of(&d, name);
        let account = raw(tx["Account"].as_str().unwrap());
        let seq = u32::try_from(tx["Sequence"].as_u64().unwrap()).unwrap();
        let got = if tx["TransactionType"] == "MPTokenIssuanceSet" {
            context::issuance_set(&account, &issuance, seq)
        } else {
            context::convert(&account, &issuance, seq)
        };
        assert_eq!(hex::encode_upper(got), want, "{name}");
        done += 1;
    }
    assert_eq!(done, 3);
}

/// The MPToken entries of the drill's metadata, read strictly: with
/// `ConfidentialAdds`.
#[test]
fn the_drill_s_mptokens_parse_with_confidential_adds() {
    let d = drill();
    let mut adds = Vec::new();
    for name in CONFIDENTIAL {
        let (_, answer) = tx_of(&d, name);
        for node in answer["meta"]["AffectedNodes"].as_array().unwrap() {
            let Some(modified) = node.get("ModifiedNode") else {
                continue;
            };
            if modified["LedgerEntryType"] != "MPToken" {
                continue;
            }
            let mut entry = modified["FinalFields"].clone();
            let obj = entry.as_object_mut().unwrap();
            obj.insert("LedgerEntryType".into(), json!("MPToken"));
            obj.insert("index".into(), modified["LedgerIndex"].clone());
            obj.insert("PreviousTxnID".into(), json!("00".repeat(32)));
            obj.insert("PreviousTxnLgrSeq".into(), json!(1));
            let LedgerObject::MPToken(token) = LedgerObject::from_value(entry).unwrap() else {
                panic!("{name}: not an MPToken")
            };
            adds.push((name, token.confidential_adds));
        }
    }
    assert_eq!(
        adds,
        vec![
            ("convert-alice", Some(1)),
            ("convert-bob", Some(1)),
            ("merge-alice", Some(1)),
            ("send", Some(2)), // Bob's
            ("send", Some(2)), // Alice's
            ("merge-bob", Some(2)),
            ("convertback", Some(3)),
        ]
    );
}

/// 16/16: every ciphertext the drill's transactions wrote is the crate's
/// arithmetic on what was there before and what the transaction carried, as
/// xrpld's transactors compute it.
#[test]
fn the_drill_s_ciphertext_updates_are_the_crate_s_arithmetic() {
    let d = drill();
    let ct = |v: &Value| -> wire::Ciphertext {
        wire::decode_ciphertext(&hex::decode(v.as_str().unwrap()).unwrap()).unwrap()
    };
    // (account, field) -> its value before and after one transaction.
    let changes = |name: &str, account: &str| -> (Value, Value) {
        let (_, answer) = tx_of(&d, name);
        for node in answer["meta"]["AffectedNodes"].as_array().unwrap() {
            let Some(m) = node.get("ModifiedNode") else {
                continue;
            };
            if m["LedgerEntryType"] == "MPToken" && m["FinalFields"]["Account"] == account {
                let fin = m["FinalFields"].clone();
                let mut before = fin.clone();
                if let Some(prev) = m["PreviousFields"].as_object() {
                    for (k, v) in prev {
                        before[k] = v.clone();
                    }
                }
                return (before, fin);
            }
        }
        panic!("{name}: no MPToken of {account}")
    };
    let alice = "rNtceTV9Q8xeNTCU4Gkcx8SCDHF2H1DtJN";
    let bob = "rBAW5TE652zbRV3dMUc5WpGyNhrvt8Y3dT";
    let mut checked = 0;
    let mut check = |what: &str, got: wire::Ciphertext, want: &Value| {
        assert_eq!(
            got.encode(),
            hex::decode(want.as_str().unwrap()).unwrap(),
            "{what}"
        );
        checked += 1;
    };
    let trivial = |amount: u32| wire::trivial(&wire::amount_message(amount));

    // First Converts: spending = zero balance, inbox = (0, Δ amount),
    // mirror = zero balance + (0, Δ amount).
    for (name, who, amount) in [("convert-alice", alice, 100), ("convert-bob", bob, 0)] {
        let (_, after) = changes(name, who);
        // A first Convert: the balances are new (no PreviousFields of them),
        // and the count of adds starts at 1.
        assert_eq!(after["ConfidentialAdds"], 1, "{name}");
        check(
            name,
            wire::zero_balance(),
            &after["ConfidentialBalanceSpending"],
        );
        check(name, trivial(amount), &after["ConfidentialBalanceInbox"]);
        check(
            name,
            wire::add(&wire::zero_balance(), &trivial(amount)),
            &after["IssuerEncryptedBalance"],
        );
    }
    // A plain merge: spending + inbox, and an empty inbox.
    for (name, who) in [("merge-alice", alice), ("merge-bob", bob)] {
        let (before, after) = changes(name, who);
        let sum = wire::add(
            &ct(&before["ConfidentialBalanceSpending"]),
            &ct(&before["ConfidentialBalanceInbox"]),
        );
        check(name, sum, &after["ConfidentialBalanceSpending"]);
        check(
            name,
            wire::zero_transfer(),
            &after["ConfidentialBalanceInbox"],
        );
    }
    // Send: the sender's part 0 adds to its spending (it encrypts −m), the
    // issuer's part leaves the sender's mirror and joins the destination's,
    // and part 1 joins the destination's inbox.
    let (send, _) = tx_of(&d, "send");
    let joined: Vec<u8> = [
        "SenderEncryptedAmount",
        "DestinationEncryptedAmount",
        "IssuerEncryptedAmount",
    ]
    .iter()
    .flat_map(|f| hex::decode(send[f].as_str().unwrap()).unwrap())
    .collect();
    assert_eq!(joined.len(), params::SEND_ENCRYPTION_BYTES);
    let enc = wire::decode_encryption(&joined, params::SEND_PARTS).unwrap();
    let part = |i| wire::part_of(&enc, i).unwrap();
    let (before, after) = changes("send", alice);
    check(
        "send: sender spending",
        wire::add(&ct(&before["ConfidentialBalanceSpending"]), &part(0)),
        &after["ConfidentialBalanceSpending"],
    );
    check(
        "send: sender mirror",
        wire::subtract(&ct(&before["IssuerEncryptedBalance"]), &part(2)),
        &after["IssuerEncryptedBalance"],
    );
    let (before, after) = changes("send", bob);
    check(
        "send: destination inbox",
        wire::add(&ct(&before["ConfidentialBalanceInbox"]), &part(1)),
        &after["ConfidentialBalanceInbox"],
    );
    check(
        "send: destination mirror",
        wire::add(&ct(&before["IssuerEncryptedBalance"]), &part(2)),
        &after["IssuerEncryptedBalance"],
    );
    // ConvertBack 15: (0, Δ 15) leaves the spending balance and the mirror.
    let (before, after) = changes("convertback", bob);
    check(
        "convertback: spending",
        wire::subtract(&ct(&before["ConfidentialBalanceSpending"]), &trivial(15)),
        &after["ConfidentialBalanceSpending"],
    );
    check(
        "convertback: mirror",
        wire::subtract(&ct(&before["IssuerEncryptedBalance"]), &trivial(15)),
        &after["IssuerEncryptedBalance"],
    );
    assert_eq!(checked, 16);
}

/// The checks xrpld's preflight makes, each refused with its `tem` code.
#[test]
fn the_lattice_checks_refuse_what_xrpld_refuses() {
    let d = drill();
    let refuse = |tx: Value| -> TemCode {
        match LatticeTx::from_value(tx.clone()) {
            Ok(typed) => typed.validate().expect_err("refused").code,
            Err(e) => panic!("does not parse: {e}"),
        }
    };
    let hex_of = |n: usize, byte: u8| hex::encode_upper(vec![byte; n]);

    // Send.
    let (send, _) = tx_of(&d, "send");
    let mut t = send.clone();
    t["DestinationEncryptedAmount"] = json!(hex_of(351, 0));
    assert_eq!(
        refuse(t),
        TemCode::BadCiphertext,
        "a destination part of 351 bytes"
    );
    let mut t = send.clone();
    t["IssuerEncryptedAmount"] = json!(hex_of(352, 0xFF)); // coefficients of 2^44 − 1
    assert_eq!(
        refuse(t),
        TemCode::BadCiphertext,
        "an unreduced coefficient"
    );
    let mut t = send.clone();
    t["SenderEncryptedAmount"] = json!(hex_of(10_207, 0));
    assert_eq!(
        refuse(t),
        TemCode::BadCiphertext,
        "a sender part a byte short"
    );
    let mut t = send.clone();
    t["AmountCommitment"] = json!("00");
    assert_eq!(refuse(t), TemCode::Malformed, "an EC commitment");
    let mut t = send.clone();
    t["AuditorEncryptedAmount"] = json!("00");
    assert_eq!(refuse(t), TemCode::Malformed);
    let mut t = send.clone();
    t["ZKProof"] = json!(hex_of(49_153, 0));
    assert_eq!(refuse(t), TemCode::Malformed, "a proof over the maximum");
    let mut t = send.clone();
    t["ZKProof"] = json!(hex_of(49_152, 0));
    LatticeTx::from_value(t).unwrap().validate().unwrap();
    let mut t = send.clone();
    t["Destination"] = t["Account"].clone();
    assert_eq!(refuse(t), TemCode::Malformed, "to itself");
    let mut t = send.clone();
    t["Destination"] = json!("rNGZVveXUTKg9sFUsFJMzQ5LwNKEoo1QbL");
    assert_eq!(refuse(t), TemCode::Malformed, "to the issuer");
    let mut t = send.clone();
    t["Account"] = json!("rNGZVveXUTKg9sFUsFJMzQ5LwNKEoo1QbL");
    assert_eq!(refuse(t), TemCode::Malformed, "from the issuer");

    // Convert.
    let (convert, _) = tx_of(&d, "convert-alice");
    let mut t = convert.clone();
    t["MPTAmount"] = json!("4294967296");
    assert_eq!(refuse(t), TemCode::BadAmount, "2^32");
    let mut t = convert.clone();
    t["MPTAmount"] = json!("4294967295");
    LatticeTx::from_value(t).unwrap().validate().unwrap();
    let mut t = convert.clone();
    t.as_object_mut().unwrap().remove("ZKProof");
    assert_eq!(refuse(t), TemCode::Malformed, "a key without a proof");
    let mut t = convert.clone();
    t["HolderEncryptionKey"] = json!(hex_of(8_799, 0));
    assert_eq!(refuse(t), TemCode::Malformed, "a key a byte short");
    let mut t = convert.clone();
    t["BlindingFactor"] = json!("00".repeat(32));
    assert_eq!(refuse(t), TemCode::Malformed, "an EC field");
    let mut t = convert.clone();
    t["Account"] = json!("rNGZVveXUTKg9sFUsFJMzQ5LwNKEoo1QbL");
    assert_eq!(refuse(t), TemCode::Malformed, "by the issuer");
    // A later Convert: no key, no proof.
    let mut t = convert.clone();
    t.as_object_mut().unwrap().remove("ZKProof");
    t.as_object_mut().unwrap().remove("HolderEncryptionKey");
    LatticeTx::from_value(t).unwrap().validate().unwrap();

    // ConvertBack.
    let (back, _) = tx_of(&d, "convertback");
    let mut t = back.clone();
    t["MPTAmount"] = json!("0");
    assert_eq!(refuse(t), TemCode::BadAmount);
    let mut t = back.clone();
    t["BalanceCommitment"] = json!("00");
    assert_eq!(refuse(t), TemCode::Malformed);
    let mut t = back.clone();
    t["ZKProof"] = json!("");
    assert_eq!(refuse(t), TemCode::Malformed, "an empty proof");

    // MergeInbox: all three or none.
    let (merge, _) = tx_of(&d, "merge-alice");
    let mut t = merge.clone();
    t["ZKProof"] = json!("00");
    assert_eq!(refuse(t), TemCode::Malformed, "a proof alone");
    let mut t = merge.clone();
    t["HolderEncryptedAmount"] = json!(hex_of(params::CIPHERTEXT_BYTES, 0));
    t["IssuerEncryptedAmount"] = json!(hex_of(params::POLY_BYTES, 0));
    t["ZKProof"] = json!("00");
    LatticeTx::from_value(t.clone())
        .unwrap()
        .validate()
        .unwrap();
    t["IssuerEncryptedAmount"] = json!(hex_of(params::POLY_BYTES + 1, 0));
    assert_eq!(refuse(t), TemCode::BadCiphertext);

    // IssuanceSet.
    let (set, _) = tx_of(&d, "issuance-set");
    let mut t = set.clone();
    t["AuditorEncryptionKey"] = json!(hex_of(33, 2));
    assert_eq!(refuse(t), TemCode::Malformed, "an auditor key");
    let mut t = set.clone();
    t.as_object_mut().unwrap().remove("IssuerEncryptionKey");
    assert_eq!(refuse(t), TemCode::Malformed, "a proof without a key");

    // Clawback: the issuer claws back what the message says.
    let mut message = vec![23u8; params::MESSAGE_BYTES];
    message[0] = 24; // 1
    message[3] = 24; // + 8
    let proof = |message: &[u8]| format!("{}{}", hex_of(100, 7), hex::encode_upper(message));
    let clawback = json!({"TransactionType": "ConfidentialMPTClawback",
        "Account": "rNGZVveXUTKg9sFUsFJMzQ5LwNKEoo1QbL",
        "Holder": "rBAW5TE652zbRV3dMUc5WpGyNhrvt8Y3dT",
        "MPTokenIssuanceID": "000FD01A918B00CFB79D277E49DE7D0C751D63C008FE16E2",
        "MPTAmount": "9", "ZKProof": proof(&message), "Fee": "350", "Sequence": 1});
    LatticeTx::from_value(clawback.clone())
        .unwrap()
        .validate()
        .unwrap();
    let mut t = clawback.clone();
    t["MPTAmount"] = json!("10");
    assert_eq!(refuse(t), TemCode::BadAmount, "not the message's value");
    let mut t = clawback.clone();
    let mut over = message.clone();
    over[40] = 47;
    t["ZKProof"] = json!(proof(&over));
    assert_eq!(refuse(t), TemCode::Malformed, "a message byte over 2t");
    let mut t = clawback.clone();
    t["ZKProof"] = json!(hex::encode_upper(&message));
    assert_eq!(refuse(t), TemCode::Malformed, "no proof before the message");
    let mut t = clawback.clone();
    t["Account"] = json!("rNtceTV9Q8xeNTCU4Gkcx8SCDHF2H1DtJN");
    assert_eq!(refuse(t), TemCode::Malformed, "not the issuer");
    let mut t = clawback.clone();
    t["Holder"] = t["Account"].clone();
    assert_eq!(refuse(t), TemCode::Malformed, "from itself");

    // MirrorUpdate and HolderKeyUpdate are disabled under the amendment.
    for kind in [
        "ConfidentialMPTMirrorUpdate",
        "ConfidentialMPTHolderKeyUpdate",
    ] {
        let tx =
            json!({"TransactionType": kind, "Account": "rA", "MPTokenIssuanceID": "00".repeat(24)});
        let err = LatticeTx::from_value(tx).expect_err(kind);
        assert!(err.to_string().contains("temDISABLED"), "{kind}: {err}");
    }
    // Another type is not a lattice transaction.
    assert!(LatticeTx::from_value(json!({"TransactionType": "Payment", "Account": "rA"})).is_err());
    // And a field the lattice form does not have is refused when read.
    let mut t = merge.clone();
    t["BlindingFactor"] = json!("00".repeat(32));
    assert!(LatticeTx::from_value(t).is_err());
}
