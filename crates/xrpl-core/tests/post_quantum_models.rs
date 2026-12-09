//! The typed post-quantum transactions and ledger entries (`PQKeySet`,
//! `PublicKeySet`, `SetManifest`; `PQPublicKey`, `PublishedKey`,
//! `Manifest`), their checks under each numbering, the result codes by
//! meaning, and the helpers that came with them: multi-signed sponsor
//! signatures and API version 1 ledger answers.
// The codec, the typed models and the manifests need the `std` feature.
#![cfg(feature = "std")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use xrpl_core::codec::definitions::{PqResult, Profile};
use xrpl_core::codec::{decode_transaction_binary, encode_transaction_json, Definitions};
use xrpl_core::hashes::hash_signed_tx;
use xrpl_core::ledger::verify_ledger_response;
use xrpl_core::transaction::models::{
    PQKeySet, PublicKeySet, SetManifest, SignedManifest, Tx, TxModel, POST_QUANTUM_NAMES,
};
use xrpl_core::types::ledger_object;
use xrpl_core::types::{Hash160, LedgerObject};

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Every transaction a real `xrpld` of `xrplf/quantum` @`683bd971f0` applied
/// in the WitnessSeparation run (its `PQKeySet`s and `SetManifest` among
/// them) parses strictly into its typed model, writes back the same JSON,
/// encodes to the submitted bytes and hashes to its ID. The `SetManifest`
/// passes its own checks and is exactly `SetManifest::envelope` of its
/// manifest.
#[test]
fn xrpld_applied_post_quantum_transactions_round_trip_through_their_types() {
    let submitted = fixture("witness_separation_683bd97.json")["submitted"].clone();
    let (mut key_sets, mut manifests) = (0, 0);
    for (id, blob) in submitted.as_object().unwrap() {
        let bytes = hex::decode(blob.as_str().unwrap()).unwrap();
        let json = decode_transaction_binary(&bytes).unwrap();
        let typed = Tx::from_value(json.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(
            !matches!(typed, Tx::Other(_) | Tx::Unparsed { .. }),
            "{id}: {} is not typed",
            typed.transaction_type()
        );
        let back = typed.to_value().unwrap();
        assert_eq!(back, json, "{id}");
        assert_eq!(encode_transaction_json(&back).unwrap(), bytes, "{id}");
        assert_eq!(hash_signed_tx(&back).unwrap().to_string(), *id);
        match &typed {
            Tx::PQKeySet(tx) => {
                key_sets += 1;
                tx.validate().unwrap();
                assert_eq!(tx.is_publishing(), tx.pq_public_key.is_some());
            }
            Tx::SetManifest(tx) => {
                manifests += 1;
                tx.validate().unwrap();
                // The canonical envelope, at the standalone server's 10-drop base fee.
                let manifest = tx.manifest.to_bytes().unwrap();
                let rebuilt =
                    SetManifest::envelope(&manifest, tx.common.sequence.unwrap(), 0, 10).unwrap();
                assert_eq!(&rebuilt, tx);
                assert_eq!(tx.canonical_fee_drops(10).unwrap(), Some(749_200));
                assert_eq!(tx.common.fee.as_deref(), Some("749200"));
                // Its keys are ML-DSA-44: the `pq` feature verifies them.
                #[cfg(feature = "pq")]
                assert!(tx.manifest.verify().unwrap());
            }
            _ => {}
        }
    }
    assert!(key_sets >= 3, "{key_sets} PQKeySets");
    assert_eq!(manifests, 1);
}

/// What real `xrpld`s answered and applied in the SDK's end-to-end runs
/// (`tests/fixtures/pq_xrpld_e2e.json`, recorded by
/// `crates/xrpl-sdk/tests/pq_xrpld.rs` against `xrplf/quantum` @`683bd971f0`
/// and AlphaNet's code @`8b755aec22`): each ledger entry, as `ledger_entry`
/// returned it, parses strictly into its typed model and writes back
/// exactly the same JSON; each applied transaction, decoded with its
/// server's numbering, parses typed, writes back the same JSON, encodes to
/// the same bytes and hashes to its ID; a `SetManifest` is exactly
/// `SetManifest::envelope` of its manifest.
#[test]
fn what_xrpld_returned_and_applied_reads_typed() {
    let fixture = fixture("pq_xrpld_e2e.json");
    let mut seen = std::collections::BTreeSet::new();
    for (numbering, server) in fixture["servers"].as_object().unwrap() {
        let profile = match numbering.as_str() {
            "AlphaNet" => Profile::AlphaNet,
            "Quantum" => Profile::Quantum,
            other => panic!("{other}"),
        };
        let defs = profile.definitions();
        for node in server["entries"].as_array().unwrap() {
            let typed = LedgerObject::from_value(node.clone())
                .unwrap_or_else(|e| panic!("{numbering}: {e}"));
            assert!(
                !matches!(
                    typed,
                    LedgerObject::Other(_) | LedgerObject::Unparsed { .. }
                ),
                "{numbering}: {} is not typed",
                typed.entry_type()
            );
            assert_eq!(&typed.to_value().unwrap(), node, "{numbering}");
            match &typed {
                LedgerObject::PQPublicKey(entry) => {
                    assert_eq!(
                        entry.pq_public_key_type,
                        profile.published_key_type(),
                        "{numbering}"
                    );
                    #[cfg(feature = "pq")]
                    {
                        let id = entry.key_id().unwrap();
                        let index = defs.scope(|| xrpl_core::hashes::keylet::pq_public_key(&id));
                        assert_eq!(entry.index, Some(index), "{numbering}");
                        assert!(entry.to_entry().unwrap().verifying_key_for(&id).is_some());
                    }
                }
                LedgerObject::Manifest(entry) => {
                    let bytes = entry.manifest_bytes().unwrap();
                    assert!(SignedManifest::from_bytes(&bytes).is_ok(), "{numbering}");
                    #[cfg(feature = "pq")]
                    assert!(
                        defs.scope(|| xrpl_core::manifest::verify_manifest(&bytes))
                            .unwrap(),
                        "{numbering}"
                    );
                }
                _ => {}
            }
            seen.insert(format!("{numbering} {}", typed.entry_type()));
        }
        for tx in server["transactions"].as_array().unwrap() {
            let blob = hex::decode(tx["blob"].as_str().unwrap()).unwrap();
            defs.scope(|| {
                let json = decode_transaction_binary(&blob).unwrap();
                let typed =
                    Tx::from_value(json.clone()).unwrap_or_else(|e| panic!("{numbering}: {e}"));
                assert_eq!(typed.to_value().unwrap(), json, "{numbering}");
                assert_eq!(encode_transaction_json(&json).unwrap(), blob, "{numbering}");
                assert_eq!(
                    hash_signed_tx(&json).unwrap().to_string(),
                    tx["hash"],
                    "{numbering}"
                );
                typed.validate().unwrap();
                match &typed {
                    Tx::PQKeySet(_) => {}
                    Tx::SetManifest(envelope) => {
                        let manifest = envelope.manifest.to_bytes().unwrap();
                        let network = envelope.common.network_id.unwrap_or(0);
                        let rebuilt = SetManifest::envelope(
                            &manifest,
                            envelope.common.sequence.unwrap(),
                            network,
                            10,
                        )
                        .unwrap();
                        assert_eq!(&rebuilt, envelope, "{numbering}");
                    }
                    other => panic!("{numbering}: {}", other.transaction_type()),
                }
                seen.insert(format!("{numbering} {}", typed.transaction_type()));
            });
        }
    }
    for wanted in [
        "AlphaNet PQPublicKey",
        "AlphaNet Manifest",
        "AlphaNet PQKeySet",
        "AlphaNet SetManifest",
        "Quantum PQPublicKey",
        "Quantum Manifest",
        "Quantum PQKeySet",
        "Quantum SetManifest",
    ] {
        assert!(seen.contains(wanted), "{wanted}: {seen:?}");
    }
}

/// Every post-quantum type is typed, by `TransactionType` or
/// `LedgerEntryType`, beside `rippled`'s.
#[test]
fn every_post_quantum_type_has_a_model() {
    for name in POST_QUANTUM_NAMES {
        let tx = Tx::from_value(json!({"TransactionType": name,
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh"}));
        assert!(!matches!(tx, Ok(Tx::Other(_))), "{name}");
    }
    for name in ledger_object::POST_QUANTUM_NAMES {
        let entry = LedgerObject::from_value(json!({"LedgerEntryType": name}));
        // Required fields missing: an error, never `Other`.
        assert!(!matches!(entry, Ok(LedgerObject::Other(_))), "{name}");
    }
}

/// `validate` applies `PQKeySet::preflight`'s rules that need no ledger, by
/// the active numbering's profile.
#[test]
fn a_key_publishing_transaction_is_checked_by_the_active_profile() {
    let account = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    let form = |key_type: u8, len: usize| {
        let mut form = vec![0xF0, key_type];
        form.extend(std::iter::repeat_n(7u8, len));
        form
    };
    let (ml_dsa, uov) = (form(0x02, 1312), form(0x01, 46_591));
    let develop = PQKeySet::publish(account, &ml_dsa);
    develop.validate().unwrap();
    // Under AlphaNet's numbers the same transaction publishes UOV keys only.
    assert!(Definitions::alphanet()
        .scope(|| develop.validate())
        .unwrap_err()
        .to_string()
        .contains("F0 01 and a 46591-byte UOV key"));
    let alphanet = PQKeySet::publish(account, &uov);
    Definitions::alphanet()
        .scope(|| alphanet.validate())
        .unwrap();
    assert!(alphanet.validate().is_err()); // develop publishes ML-DSA-44 keys
                                           // Exactly one of the key and the key id; the proof only with the key.
    let neither = PQKeySet::new(account);
    assert!(neither
        .validate()
        .unwrap_err()
        .to_string()
        .contains("exactly one"));
    let both = PQKeySet::publish(account, &ml_dsa).with_pq_key_id(Hash160([1; 20]));
    assert!(both.validate().is_err());
    let proof_on_delete = PQKeySet::delete(account, [1; 20]).with_pq_key_signature("AB");
    assert!(proof_on_delete.validate().is_err());
    // The proof's length is the algorithm's.
    let short = PQKeySet::publish(account, &ml_dsa).with_pq_key_signature("AB".repeat(2419));
    assert!(short.validate().unwrap_err().to_string().contains("2420"));
    let right = PQKeySet::publish(account, &ml_dsa).with_pq_key_signature("AB".repeat(2420));
    right.validate().unwrap();
    let uov_proof = PQKeySet::publish(account, &uov).with_pq_key_signature("AB".repeat(135));
    Definitions::alphanet()
        .scope(|| uov_proof.validate())
        .unwrap();
    // PublicKeySet exists only in xrplf/uov's numbering, and the other way round.
    let renamed = PublicKeySet::publish(account, &uov);
    Definitions::uov_develop()
        .scope(|| renamed.validate())
        .unwrap();
    let err = renamed.validate().unwrap_err().to_string();
    assert!(err.contains("no PublicKeySet"), "{err}");
    let err = Definitions::uov_develop()
        .scope(|| alphanet.validate())
        .unwrap_err()
        .to_string();
    assert!(err.contains("PublicKeySet"), "{err}");
    // The fee beyond the base cost, by profile.
    assert_eq!(develop.publication_fee_drops(10).unwrap(), 1314);
    assert_eq!(develop.publication_fee_drops(12).unwrap(), 1576);
    assert_eq!(
        Definitions::alphanet()
            .scope(|| alphanet.publication_fee_drops(12))
            .unwrap(),
        46_593
    );
    assert_eq!(renamed.publication_fee_drops(12).unwrap(), 55_911);
    assert_eq!(
        PQKeySet::delete(account, [1; 20])
            .publication_fee_drops(10)
            .unwrap(),
        0
    );
    // Serde: the names, both ways.
    let json = PublicKeySet::delete(account, [0xAB; 20]).to_json().unwrap();
    assert_eq!(json["KeyID"], "AB".repeat(20));
    let back: PublicKeySet = serde_json::from_value(json).unwrap();
    assert_eq!(back, PublicKeySet::delete(account, [0xAB; 20]));
}

/// `validate` holds a `SetManifest` to its one canonical form.
#[test]
fn a_set_manifest_is_held_to_its_canonical_form() {
    use xrpl_core::crypto::{KeyType, Keypair, Seed};
    let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519)).unwrap();
    let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1)).unwrap();
    let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, 1, None).unwrap();
    let envelope = SetManifest::envelope(&bytes, 4, 1, 10).unwrap();
    envelope.validate().unwrap();
    assert_eq!(envelope.common.network_id, None); // network 1: no NetworkID
    assert_eq!(
        SetManifest::envelope(&bytes, 4, 24199, 10)
            .unwrap()
            .common
            .network_id,
        Some(24199)
    );
    let manifest = SignedManifest::from_bytes(&bytes).unwrap();
    assert_eq!(manifest.to_bytes().unwrap(), bytes);
    assert!(!manifest.is_revocation());

    let mut late = envelope.clone().with_last_ledger_sequence(100);
    assert!(late
        .validate()
        .unwrap_err()
        .to_string()
        .contains("LastLedgerSequence"));
    late.common.last_ledger_sequence = None;
    late.validate().unwrap();
    let mut signed = envelope.clone();
    signed.common.signing_pub_key = Some(hex::encode_upper(master.public_key()));
    assert!(signed
        .validate()
        .unwrap_err()
        .to_string()
        .contains("SigningPubKey"));
    let mut other = envelope.clone();
    other.common.account = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe".into();
    assert!(other
        .validate()
        .unwrap_err()
        .to_string()
        .contains("master key's account"));
    // AlphaNet's envelope carries Sequence 0.
    assert!(Definitions::alphanet()
        .scope(|| envelope.validate())
        .is_err());
    let zero = SetManifest::envelope(&bytes, 0, 24100, 10).unwrap();
    Definitions::alphanet().scope(|| zero.validate()).unwrap();
    // No canonical fee at a zero base fee.
    assert!(SetManifest::envelope(&bytes, 0, 1, 0).is_err());
    // Strict: a field a manifest does not have is refused.
    let mut json = xrpl_core::manifest::decode_manifest(&bytes).unwrap();
    json["Flags"] = json!(0);
    let extra = encode_transaction_json(&json).unwrap();
    assert!(SignedManifest::from_bytes(&extra).is_err());
}

/// The results by meaning, under every bundled numbering.
#[test]
fn post_quantum_results_have_each_numberings_name_and_code() {
    for profile in [Profile::Quantum, Profile::AlphaNet, Profile::UovDevelop] {
        let defs = profile.definitions();
        for result in PqResult::ALL {
            match result.name(profile) {
                Some(name) => {
                    let code = defs.transaction_result_code(name).unwrap();
                    assert_eq!(result.code(profile), Some(code), "{profile:?} {name}");
                    assert_eq!(PqResult::from_code(profile, code), Some(result));
                    assert_eq!(PqResult::from_name(name), Some(result));
                    assert_eq!(defs.transaction_result_name(code), Some(name));
                }
                None => assert_eq!(result.code(profile), None),
            }
            assert!(!result.message().is_empty());
        }
    }
    assert_eq!(PqResult::NoPublishedKey.code(Profile::Quantum), Some(-80));
    assert_eq!(PqResult::NoPublishedKey.code(Profile::AlphaNet), Some(-1));
    assert_eq!(
        PqResult::ManifestFeeMismatch.code(Profile::AlphaNet),
        Some(-301)
    );
    assert_eq!(
        PqResult::ManifestKeyInUse.code(Profile::Quantum),
        Some(-169)
    );
}

/// `verify_ledger_response` reads API version 1's binary answer: the
/// metadata in `meta` (hex), and no `hash` beside the blob (as `rippled`
/// 3.4.1 writes it). Asked without `binary`, the error says so.
#[test]
fn an_api_version_1_ledger_answer_verifies() {
    let v2 = fixture("mainnet_ledger_107852951.json")["binary"].clone();
    let mut v1 = v2.clone();
    for tx in v1["ledger"]["transactions"].as_array_mut().unwrap() {
        let tx = tx.as_object_mut().unwrap();
        let meta = tx.remove("meta_blob").unwrap();
        tx.insert("meta".into(), meta);
        tx.remove("hash");
    }
    let (a, b) = (
        verify_ledger_response(&v2).unwrap(),
        verify_ledger_response(&v1).unwrap(),
    );
    assert_eq!(a, b);
    assert_eq!(b.transactions.len(), 34);
    // JSON metadata (an object): not the binary answer.
    let mut json_meta = v1.clone();
    json_meta["ledger"]["transactions"][0]["meta"] = json!({"TransactionResult": "tesSUCCESS"});
    let err = verify_ledger_response(&json_meta).unwrap_err().to_string();
    assert!(err.contains("binary"), "{err}");
}

/// The typed `Manifest` entry reads `xrplf/quantum`'s layout and rebuilds
/// the signed manifest; `PQPublicKey` and `PublishedKey` read their
/// fields and give the key form.
#[test]
fn post_quantum_ledger_entries_read_typed() {
    use xrpl_core::crypto::{KeyType, Keypair, Seed};
    let master = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Ed25519)).unwrap();
    let signing = Keypair::from_seed(&Seed::from_bytes([4; 16], KeyType::Secp256k1)).unwrap();
    let bytes =
        xrpl_core::manifest::sign_manifest(&master, &signing, 9, Some("example.com")).unwrap();
    let mut node = xrpl_core::manifest::decode_manifest(&bytes).unwrap();
    for (k, v) in [
        ("LedgerEntryType", json!("Manifest")),
        ("Flags", json!(0)),
        ("Account", json!(master.classic_address())),
        ("ManifestID", json!("AB".repeat(32))),
        ("OwnerNode", json!("0")),
        ("PreviousTxnID", json!("CD".repeat(32))),
        ("PreviousTxnLgrSeq", json!(7)),
        ("index", json!("EF".repeat(32))),
    ] {
        node[k] = v;
    }
    let LedgerObject::Manifest(entry) = LedgerObject::from_value(node.clone()).unwrap() else {
        panic!("not typed")
    };
    assert_eq!(entry.manifest_bytes().unwrap(), bytes);
    assert_eq!(
        entry.domain.as_deref(),
        Some(hex::encode_upper("example.com").as_str())
    );
    assert!(!entry.is_revocation());
    assert_eq!(LedgerObject::Manifest(entry).to_value().unwrap(), node);
    // Encoded with the develop numbers (`index` is the entry's key, not a
    // field), it decodes to the same entry.
    let mut fields = node.clone();
    fields.as_object_mut().unwrap().remove("index");
    let stored = encode_transaction_json(&fields).unwrap();
    assert_eq!(stored[..3], [0x11, 0x00, 0x4D]);
    let decoded = LedgerObject::from_value(decode_transaction_binary(&stored).unwrap()).unwrap();
    let LedgerObject::Manifest(decoded) = decoded else {
        panic!("not typed")
    };
    assert_eq!(decoded.manifest_bytes().unwrap(), bytes);

    let key = json!({"LedgerEntryType": "PQPublicKey", "Flags": 0,
        "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "PQPublicKeyType": 2,
        "PQPublicKeyData": "0A".repeat(1312), "OwnerNode": "0", "PreviousTxnLgrSeq": 5,
        "PreviousTxnID": "CD".repeat(32)});
    let LedgerObject::PQPublicKey(entry) = LedgerObject::from_value(key.clone()).unwrap() else {
        panic!("not typed")
    };
    assert_eq!(entry.key_form().unwrap().len(), 1314);
    assert_eq!(entry.key_form().unwrap()[..2], [0xF0, 0x02]);
    // A field the entry does not have is an error (strict), and a typed
    // entry inside a response stays readable as `Unparsed`.
    let mut extra = key.clone();
    extra["Extra"] = json!(1);
    assert!(LedgerObject::from_value(extra.clone()).is_err());
    let lenient: LedgerObject = serde_json::from_value(extra).unwrap();
    assert!(matches!(lenient, LedgerObject::Unparsed { .. }));
}

/// With the `pq` feature: a sponsor's signer list with a member signing by
/// account reference (an ML-DSA-44 key). `verify_sponsor_signature` cannot
/// resolve the reference; `verify_transaction_with_keys` checks every
/// signature, the sponsor's members' included.
#[cfg(feature = "pq")]
#[test]
fn a_multisigned_sponsor_signature_with_a_member_by_reference() {
    use xrpl_core::crypto::pq_key::{AccountReference, PqKeys};
    use xrpl_core::crypto::{
        sign_transaction, verify_transaction_with_keys, KeyType, Keypair, Seed, SignatureCheck,
    };
    use xrpl_core::transaction::loan::SigningRules;
    use xrpl_core::transaction::sponsor;
    let sender = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::Ed25519)).unwrap();
    let carol = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Secp256k1)).unwrap();
    let dave = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Dilithium)).unwrap();
    let by_reference = AccountReference::new(dave.clone()).unwrap();
    let mut tx = json!({"TransactionType": "AccountSet", "Account": sender.classic_address(),
        "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "SponsorFlags": 1, "Fee": "30",
        "Sequence": 3, "SigningPubKey": hex::encode_upper(sender.public_key())});
    let rules = SigningRules::Current;
    let signatures = vec![
        sponsor::sign_for_sponsor(&tx, &dave.classic_address(), &by_reference, rules).unwrap(),
        sponsor::sign_for_sponsor(&tx, &carol.classic_address(), &carol, rules).unwrap(),
    ];
    sponsor::add_sponsor_signers(&mut tx, signatures).unwrap();
    let signers = tx["SponsorSignature"]["Signers"].as_array().unwrap();
    assert_eq!(signers.len(), 2);
    assert!(sponsor::verify_sponsor_signature(&tx, rules).is_err()); // a reference
    let signed = sign_transaction(&tx, &sender).unwrap();
    let keys = PqKeys::new([dave.public_key().to_vec()]);
    assert_eq!(
        verify_transaction_with_keys(&signed, &keys).unwrap(),
        SignatureCheck::Valid
    );
    // Changed after the members signed: invalid.
    let mut changed = signed.clone();
    changed["Fee"] = json!("31");
    assert_ne!(
        verify_transaction_with_keys(&changed, &keys).unwrap(),
        SignatureCheck::Valid
    );
    // A single-signed SponsorSignature cannot take signers, nor the other way round.
    let single =
        sponsor::sign_as_sponsor(&tx_without_sponsor_signature(&tx), &carol, rules).unwrap();
    assert!(sponsor::add_sponsor_signers(&mut single.clone(), vec![]).is_err());
    assert!(sponsor::sign_as_sponsor(&tx, &carol, rules).is_err());
}

#[cfg(feature = "pq")]
fn tx_without_sponsor_signature(tx: &Value) -> Value {
    let mut tx = tx.clone();
    tx.as_object_mut().unwrap().remove("SponsorSignature");
    tx
}

/// With the `pq` feature: a UOV key's `PQKeySet` under AlphaNet's numbers,
/// signed by proof (a), encodes as transaction 242 and reads back typed; the
/// typed constructors make the transaction `pq_key_set` makes.
#[cfg(feature = "pq")]
#[test]
fn an_alphanet_pq_key_set_reads_back_typed() {
    use xrpl_core::crypto::{KeyType, Keypair, Seed};
    use xrpl_core::transaction::pq_key_set;
    let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Uov)).unwrap();
    Definitions::alphanet().scope(|| {
        let typed = PQKeySet::publish_key(keys.classic_address(), keys.verifying_key())
            .unwrap()
            .with_fee(46_603)
            .with_sequence(5)
            .with_network_id(24100);
        typed.validate().unwrap();
        let mut json =
            pq_key_set::publish_key(&keys.classic_address(), keys.verifying_key()).unwrap();
        json["Fee"] = json!("46603");
        json["Sequence"] = json!(5);
        json["NetworkID"] = json!(24100);
        assert_eq!(typed.to_json().unwrap(), json);
        let signed = pq_key_set::sign_with_published_key(&json, &keys).unwrap();
        let blob = encode_transaction_json(&signed).unwrap();
        assert_eq!(blob[..3], [0x12, 0x00, 0xF2]);
        let back = Tx::from_value(decode_transaction_binary(&blob).unwrap()).unwrap();
        let Tx::PQKeySet(back) = back else {
            panic!("not typed")
        };
        assert!(back
            .common
            .signing_pub_key
            .as_deref()
            .is_some_and(|k| k.starts_with("F1")));
        // The UovDevelop numbering's transaction for the same key.
        let tx = pq_key_set::delete_key(&keys.classic_address(), &[9; 20]).unwrap();
        assert!(matches!(Tx::from_value(tx).unwrap(), Tx::PQKeySet(_)));
    });
    Definitions::uov_develop().scope(|| {
        let tx = pq_key_set::delete_key(&keys.classic_address(), &[9; 20]).unwrap();
        assert!(matches!(Tx::from_value(tx).unwrap(), Tx::PublicKeySet(_)));
    });
}
