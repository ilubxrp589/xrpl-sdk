//! Numbering profiles (`codec::Definitions`): the numbers of each bundled
//! profile, xrpl.js's AlphaNet codec test, and the refusals that keep a
//! transaction from being written or read with another network's numbers.
//! None of this needs the `pq` feature.

// The codec, the hashes and the transaction models need the `std` feature.
#![cfg(feature = "std")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use xrpl_core::codec::definitions::{Definitions, Profile, ALPHANET_DEFINITIONS_JSON};
use xrpl_core::crypto::{
    sign_transaction, sign_transaction_async, verify_transaction, KeyType, Keypair, Seed,
};
use xrpl_core::CoreError;

/// Poll a future to completion on this thread (it never waits on I/O here).
fn block_on<F: core::future::Future>(f: F) -> F::Output {
    use core::task::{Context, Poll, Waker};
    let mut f = core::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return v;
        }
    }
}

/// xrpl.js `xrplf/alphanet-quantum-uov`'s codec test, with AlphaNet's numbers:
/// the transaction type 242 (`12 00 F2`), the fields' headers, and
/// `PQKeySignature` left out of the signing data.
#[test]
fn alphanet_codec_matches_xrpl_js() {
    let key_form = format!("F001{}", "AB".repeat(46_591));
    let key_id = "6CC356BC0F87F99450C66C29043BC4EC314B4CDD";
    let publish = json!({"Account": "r9LqNeG6qHxjeUocjvVki2XR35weJ9mZgQ", "Fee": "46603",
        "Flags": 0, "Sequence": 1, "SigningPubKey": format!("F1{key_id}"),
        "TransactionType": "PQKeySet", "PQPublicKey": key_form, "PQKeySignature": "CD".repeat(135),
        "NetworkID": 24100});
    let alphanet = Definitions::alphanet();
    let blob = alphanet.encode(&publish).unwrap();
    assert_eq!(blob[..3], [0x12, 0x00, 0xF2]);
    assert_eq!(alphanet.decode(&blob).unwrap(), publish);
    let text = hex::encode_upper(&blob);
    // PQPublicKey: Blob 246 (70 F6), length 46,593 (F1 85 40).
    assert!(text.contains(&format!("70F6F18540{}", &key_form[..8])));
    // PQKeySignature: Blob 247 (70 F7), length 135 (87).
    assert!(text.contains(&format!("70F787{}", "CD".repeat(4))));
    // Signing data: no PQKeySignature.
    let signing = alphanet.encode_for_signing(&publish).unwrap();
    assert_eq!(signing[..4], *b"STX\0");
    let signed: Value = alphanet.decode(&signing[4..]).unwrap();
    assert!(signed.get("PQKeySignature").is_none());
    assert_eq!(signed["PQPublicKey"], key_form);

    let delete = json!({"Account": "r9LqNeG6qHxjeUocjvVki2XR35weJ9mZgQ", "Fee": "12", "Flags": 0,
        "Sequence": 2, "SigningPubKey": format!("F1{key_id}"), "TransactionType": "PQKeySet",
        "PQKeyID": key_id, "NetworkID": 24100});
    let blob = alphanet.encode(&delete).unwrap();
    assert!(hex::encode_upper(&blob).contains(&format!("0011FE{key_id}")));
    assert_eq!(alphanet.decode(&blob).unwrap(), delete);

    let entry = json!({"Flags": 0, "LedgerEntryType": "PQPublicKey",
        "Owner": "r9LqNeG6qHxjeUocjvVki2XR35weJ9mZgQ", "OwnerNode": "0000000000000000",
        "PQPublicKeyData": "AB".repeat(46_591), "PQPublicKeyType": 1,
        "PreviousTxnID": "E".repeat(64), "PreviousTxnLgrSeq": 7});
    let blob = alphanet.encode(&entry).unwrap();
    // LedgerEntryType 0x0214, PQPublicKeyType UInt8 247 (00 10 F7) = 1.
    assert_eq!(blob[..3], [0x11, 0x02, 0x14]);
    assert!(hex::encode_upper(&blob).contains("0010F701"));
    assert_eq!(alphanet.decode(&blob).unwrap(), entry);
    // The develop definitions refuse it, loudly: 0x0214 is no entry type
    // there, and nth 247 no UInt8 field.
    assert!(Definitions::develop().decode(&blob).is_err());
}

/// The numbers of every profile, side by side (`rippled-uov-spec.md` H;
/// AlphaNet's live server_definitions).
#[test]
fn the_numbers_of_each_profile() {
    let field = |d: &Definitions, n: &str| {
        let f = d.field(n).unwrap();
        (f.type_code, f.field_code, f.is_signing)
    };
    let (develop, alphanet, uov_dev) = (
        Definitions::develop(),
        Definitions::alphanet(),
        Definitions::uov_develop(),
    );
    assert_eq!(develop.transaction_type_code("PQKeySet").unwrap(), 96);
    assert_eq!(alphanet.transaction_type_code("PQKeySet").unwrap(), 242);
    assert_eq!(uov_dev.transaction_type_code("PublicKeySet").unwrap(), 96);
    assert_eq!(develop.transaction_type_code("SetManifest").unwrap(), 97);
    assert_eq!(alphanet.transaction_type_code("SetManifest").unwrap(), 253);
    assert_eq!(
        develop.ledger_entry_type_code("PQPublicKey").unwrap(),
        0x0092
    );
    assert_eq!(
        alphanet.ledger_entry_type_code("PQPublicKey").unwrap(),
        0x0214
    );
    assert_eq!(
        uov_dev.ledger_entry_type_code("PublishedKey").unwrap(),
        0x0092
    );
    assert_eq!(alphanet.ledger_entry_type_code("Manifest").unwrap(), 0x021A);
    assert_eq!(field(alphanet, "PQPublicKeyType"), (16, 247, true));
    assert_eq!(field(alphanet, "PQKeyID"), (17, 254, true));
    assert_eq!(field(alphanet, "PQPublicKeyData"), (7, 245, true));
    assert_eq!(field(alphanet, "PQPublicKey"), (7, 246, true));
    assert_eq!(field(alphanet, "PQKeySignature"), (7, 247, false));
    assert_eq!(field(alphanet, "ManifestID"), (5, 239, true));
    assert_eq!(field(alphanet, "Manifest"), (14, 240, true));
    assert_eq!(field(uov_dev, "PublicKeyType"), (16, 23, true));
    assert_eq!(field(uov_dev, "KeyID"), (17, 5, true));
    assert_eq!(field(uov_dev, "KeyForm"), (7, 52, true));
    assert_eq!(field(uov_dev, "KeySignature"), (7, 53, false));
    assert_eq!(field(uov_dev, "MasterKeyForm"), (7, 54, true));
    assert_eq!(field(uov_dev, "SigningKeyForm"), (7, 55, true));
    assert!(uov_dev.field("PQPublicKey").is_none());
    for (defs, results) in [
        (
            develop,
            [
                ("terNO_PQ_KEY", -80),
                ("telMANIFEST_FEE_MISMATCH", -382),
                ("tefPAST_MANIFEST_SEQ", -171),
            ],
        ),
        (
            alphanet,
            [
                ("terNO_PQ_KEY", -1),
                ("telMANIFEST_FEE_MISMATCH", -301),
                ("tefPAST_MANIFEST_SEQ", -103),
            ],
        ),
        (
            uov_dev,
            [
                ("terNO_PUBLISHED_KEY", -80),
                ("telMANIFEST_FEE_MISMATCH", -382),
                ("tefPAST_MANIFEST_SEQ", -171),
            ],
        ),
    ] {
        for (name, code) in results {
            assert_eq!(
                defs.transaction_result_code(name).unwrap(),
                code,
                "{} {name}",
                defs.name()
            );
            assert_eq!(defs.transaction_result_name(code), Some(name));
        }
    }
    assert_eq!(
        alphanet
            .transaction_result_code("tefREVOKED_MANIFEST")
            .unwrap(),
        -104
    );
    assert_eq!(
        alphanet
            .transaction_result_code("tefMANIFEST_KEY_IN_USE")
            .unwrap(),
        -105
    );
    assert!(alphanet
        .transaction_result_code("terINSUF_RESERVE")
        .is_err());
}

/// Wrong numbers fail: an AlphaNet transaction under the develop numbers, a
/// transaction without AlphaNet's NetworkID under AlphaNet's, either way.
#[test]
fn wrong_numbers_fail_loudly() {
    let tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Fee": "10", "Sequence": 1, "NetworkID": 24100});
    let wrong = |r: Result<Vec<u8>, CoreError>| matches!(r, Err(CoreError::WrongDefinitions(_)));
    assert!(wrong(Definitions::develop().encode(&tx)));
    assert!(wrong(Definitions::uov_develop().encode(&tx)));
    assert!(wrong(Definitions::develop().encode_for_signing(&tx)));
    assert!(wrong(xrpl_core::codec::encode_for_multisigning(
        &tx,
        "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe"
    )));
    let blob = Definitions::alphanet().encode(&tx).unwrap();
    assert!(matches!(
        Definitions::develop().decode(&blob),
        Err(CoreError::WrongDefinitions(_))
    ));
    // AlphaNet's numbers without its NetworkID.
    let mut testnet = tx.clone();
    testnet["NetworkID"] = json!(1);
    assert!(wrong(Definitions::alphanet().encode(&testnet)));
    testnet.as_object_mut().unwrap().remove("NetworkID");
    assert!(wrong(Definitions::alphanet().encode(&testnet)));
    // Signing inside the wrong scope is refused too, before anything is signed.
    let keys = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Ed25519)).unwrap();
    assert!(matches!(
        sign_transaction(&tx, &keys),
        Err(CoreError::WrongDefinitions(_))
    ));
    let signed = Definitions::alphanet()
        .scope(|| sign_transaction(&tx, &keys))
        .unwrap();
    assert!(Definitions::alphanet()
        .scope(|| verify_transaction(&signed))
        .unwrap());
    // The same tx_blob hashes the same under the right numbers only.
    assert!(xrpl_core::hashes::hash_signed_tx(&signed).is_err());
    // A pseudo-transaction needs no NetworkID.
    let pseudo = json!({"TransactionType": "EnableAmendment", "Account": "rrrrrrrrrrrrrrrrrrrrrhoLvTp",
        "Amendment": "B397C96A6B1C48824278F0D850D0A8C28CFDCFB0C6CB1225E29B2853674D542C",
        "Fee": "0", "LedgerSequence": 2, "Sequence": 0, "SigningPubKey": ""});
    assert!(Definitions::alphanet().encode(&pseudo).is_ok());
}

/// An `async` signer encodes when it is called: a future made inside a
/// scope keeps that scope's numbers wherever (and on whichever thread) it is
/// polled.
#[test]
fn an_async_signer_keeps_the_definitions_it_was_called_with() {
    let keys = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Ed25519)).unwrap();
    let tx = json!({"TransactionType": "AccountSet", "Account": keys.classic_address(),
        "Fee": "10", "Sequence": 1, "NetworkID": 24100});
    let future = Definitions::alphanet().scope(|| sign_transaction_async(&tx, &keys));
    let signed = std::thread::scope(|s| s.spawn(|| block_on(future)).join().unwrap()).unwrap();
    assert!(Definitions::alphanet()
        .scope(|| verify_transaction(&signed))
        .unwrap());
    assert_eq!(
        signed,
        Definitions::alphanet()
            .scope(|| sign_transaction(&tx, &keys))
            .unwrap()
    );
    // Called outside the scope, it is refused, though polled inside one.
    let outside = sign_transaction_async(&tx, &keys);
    assert!(matches!(
        Definitions::alphanet().scope(|| block_on(outside)),
        Err(CoreError::WrongDefinitions(_))
    ));
}

/// `from_server_definitions` takes the RPC response, its result, or a bare
/// object; it reads the profile from the key-publishing transaction; a set
/// bound to a network wants that NetworkID.
#[test]
fn server_definitions_in_every_shape() {
    let result: Value = serde_json::from_str(ALPHANET_DEFINITIONS_JSON).unwrap();
    let mut with_status = result.clone();
    with_status["status"] = json!("success");
    for answer in [
        json!({"result": with_status.clone()}),
        with_status,
        result.clone(),
    ] {
        let defs = Definitions::from_server_definitions(&answer).unwrap();
        assert_eq!(defs.profile(), Some(Profile::AlphaNet));
        assert_eq!(defs.name(), "server");
        assert_eq!(defs.transaction_type_code("PQKeySet").unwrap(), 242);
    }
    // Without a hash, nothing to check; a malformed hash is refused.
    let mut bare = result.clone();
    bare.as_object_mut().unwrap().remove("hash");
    assert!(Definitions::from_server_definitions(&bare)
        .unwrap()
        .hash()
        .is_none());
    let mut wrong = result.clone();
    wrong["hash"] = json!("00".repeat(32));
    assert!(matches!(
        Definitions::from_server_definitions(&wrong),
        Err(CoreError::WrongDefinitions(_))
    ));
    // A server answer of AlphaNet's numbers encodes an AlphaNet transaction
    // exactly as the bundled set does.
    let defs = Definitions::from_server_definitions(&result).unwrap();
    let tx = json!({"TransactionType": "PQKeySet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "PQKeyID": "AB".repeat(20), "Fee": "10", "Sequence": 1, "NetworkID": 24100});
    assert_eq!(
        defs.encode(&tx).unwrap(),
        Definitions::alphanet().encode(&tx).unwrap()
    );
    // Without a key-publishing transaction: no profile.
    let mut plain = bare.clone();
    plain["TRANSACTION_TYPES"]
        .as_object_mut()
        .unwrap()
        .remove("PQKeySet");
    assert_eq!(
        Definitions::from_server_definitions(&plain)
            .unwrap()
            .profile(),
        None
    );
}

/// The develop definitions are what the SDK always used: every field, type
/// and result, and the free lookup functions, unchanged.
#[test]
fn the_default_is_unchanged() {
    let develop: Value =
        serde_json::from_str(xrpl_core::codec::definitions::DEFINITIONS_JSON).unwrap();
    let defs = Definitions::develop();
    for entry in develop["FIELDS"].as_array().unwrap() {
        let name = entry[0].as_str().unwrap();
        let Some(def) = defs.field(name) else {
            continue; // fields of a negative type (Unknown, Done) are never coded
        };
        assert_eq!(xrpl_core::codec::lookup_field_def(name), Some(def));
        assert_eq!(
            i64::from(def.field_code),
            entry[1]["nth"].as_i64().unwrap(),
            "{name}"
        );
    }
    for (name, code) in develop["TRANSACTION_TYPES"].as_object().unwrap() {
        if code.as_i64().unwrap() >= 0 {
            assert_eq!(
                i64::from(defs.transaction_type_code(name).unwrap()),
                code.as_i64().unwrap()
            );
        }
    }
    for (name, code) in develop["TRANSACTION_RESULTS"].as_object().unwrap() {
        assert_eq!(
            i64::from(defs.transaction_result_code(name).unwrap()),
            code.as_i64().unwrap()
        );
    }
    assert_eq!(Definitions::active().name(), "develop");
}
