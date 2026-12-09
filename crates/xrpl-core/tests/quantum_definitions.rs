//! The codec's definitions for XRPLF's `xrplf/quantum` branch at
//! `683bd971f0`: the `PQKeySet` and `SetManifest` transactions, the
//! `PQPublicKey` and `Manifest` ledger entries, their seven fields and six
//! result codes.
//!
//! Every number below was taken from the macros of that commit and checked
//! against what an `xrpld` built from it answers to `server_definitions`
//! (the entries in `src/codec/definitions.json` were copied from that
//! answer):
//!
//! | Item | Where in `xrplf/quantum` @`683bd971f0` |
//! |---|---|
//! | `PQKeySet` 96, `SetManifest` 97 | `include/xrpl/protocol/detail/transactions.macro:1090, 1104` |
//! | `Manifest` 0x004D, `PQPublicKey` 0x0092 | `include/xrpl/protocol/detail/ledger_entries.macro:643, 671` |
//! | `PQPublicKeyType` UInt8 23 | `include/xrpl/protocol/detail/sfields.macro:33` |
//! | `PQKeyID` Hash160 5 | `sfields.macro:174` |
//! | `ManifestID` Hash256 43 | `sfields.macro:226` |
//! | `PQPublicKeyData` Blob 51, `PQPublicKey` Blob 52 | `sfields.macro:340-341` |
//! | `PQKeySignature` Blob 53, not a signing field | `sfields.macro:342` (`kNotSigning`) |
//! | `Manifest` STObject 40 | `sfields.macro:424` |
//! | the six result codes | `include/xrpl/protocol/TER.h:55, 189-191, 241, 243` |
//!
//! These definitions are not behind the `pq` feature: the codec reads and
//! writes the bytes whether or not the crate signs with ML-DSA-44 keys.

// The codec needs the `std` feature.
#![cfg(feature = "std")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::json;
use xrpl_core::codec::definitions::{
    ledger_entry_type_code, transaction_result_code, transaction_result_name,
};
use xrpl_core::codec::{
    decode_transaction_binary, encode_for_signing, encode_transaction_json, lookup_field_def,
    transaction_type_code, FieldId,
};

#[test]
fn transaction_types() {
    assert_eq!(transaction_type_code("PQKeySet").unwrap(), 96);
    assert_eq!(transaction_type_code("SetManifest").unwrap(), 97);
}

#[test]
fn ledger_entry_types() {
    // 'M' and 0x92: the entry types, not the keylet namespaces ('M', 'k').
    assert_eq!(ledger_entry_type_code("Manifest").unwrap(), 0x004D);
    assert_eq!(ledger_entry_type_code("PQPublicKey").unwrap(), 0x0092);
}

#[test]
fn result_codes() {
    for (name, code) in [
        ("telMANIFEST_FEE_MISMATCH", -382),
        ("tefPAST_MANIFEST_SEQ", -171),
        ("tefREVOKED_MANIFEST", -170),
        ("tefMANIFEST_KEY_IN_USE", -169),
        ("terINSUF_RESERVE", -81),
        ("terNO_PQ_KEY", -80),
    ] {
        assert_eq!(transaction_result_code(name).unwrap(), code, "{name}");
        assert_eq!(transaction_result_name(code), Some(name), "{code}");
    }
}

/// Each field's type, code, flags and the header bytes it is written with.
#[test]
fn fields_and_their_headers() {
    for (name, type_code, field_code, vl, signing, header) in [
        (
            "PQPublicKeyType",
            16,
            23,
            false,
            true,
            &[0x00, 0x10, 0x17][..],
        ),
        ("PQKeyID", 17, 5, false, true, &[0x05, 0x11]),
        ("ManifestID", 5, 43, false, true, &[0x50, 0x2B]),
        ("PQPublicKeyData", 7, 51, true, true, &[0x70, 0x33]),
        ("PQPublicKey", 7, 52, true, true, &[0x70, 0x34]),
        ("PQKeySignature", 7, 53, true, false, &[0x70, 0x35]),
        ("Manifest", 14, 40, false, true, &[0xE0, 0x28]),
    ] {
        let def = lookup_field_def(name).unwrap();
        assert_eq!(
            (
                def.type_code,
                def.field_code,
                def.is_vl_encoded,
                def.is_serialized,
                def.is_signing
            ),
            (type_code, field_code, vl, true, signing),
            "{name}"
        );
        assert_eq!(
            FieldId::new(type_code, field_code).encode(),
            header,
            "{name}"
        );
    }
}

/// A `PQKeySet` that publishes a key (the 1314-byte key form `F0 02 ‖ key`)
/// with a `PQKeySignature` (2420 bytes) encodes, decodes back to the same
/// JSON, and its signing data leaves out `PQKeySignature` (and
/// `TxnSignature`), as `kNotSigning` says.
#[test]
fn a_pq_key_set_round_trips_and_signs_without_its_key_signature() {
    let mut key_form = vec![0xF0, 0x02];
    key_form.extend((0..1312u32).map(|i| (i % 251) as u8));
    let key_signature = vec![0xA5u8; 2420];
    let tx = json!({
        "TransactionType": "PQKeySet",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Fee": "1324",
        "Sequence": 7,
        "Flags": 0,
        "SigningPubKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020",
        "PQPublicKey": hex::encode_upper(&key_form),
        "PQKeySignature": hex::encode_upper(&key_signature),
        "TxnSignature": "3045022100AA",
    });
    let blob = encode_transaction_json(&tx).unwrap();
    // TransactionType 96: 12 00 60.
    assert_eq!(blob[..3], [0x12, 0x00, 0x60]);
    // PQPublicKey: 70 34, then the length 1314 as C5 61.
    let at = blob
        .windows(4)
        .position(|w| w == [0x70, 0x34, 0xC5, 0x61])
        .unwrap();
    assert_eq!(blob[at + 4..at + 4 + 1314], key_form[..]);
    // PQKeySignature: 70 35, then the length 2420 as C9 B3.
    assert!(blob.windows(4).any(|w| w == [0x70, 0x35, 0xC9, 0xB3]));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), tx);

    let signing = encode_for_signing(&tx).unwrap();
    assert!(
        !signing.windows(2).any(|w| w == [0x70, 0x35]),
        "PQKeySignature is not signed"
    );
    assert!(
        signing.windows(4).any(|w| w == [0x70, 0x34, 0xC5, 0x61]),
        "PQPublicKey is signed"
    );
}

/// The delete form names the entry by its key id (`PQKeyID`, 20 bytes).
#[test]
fn a_pq_key_set_that_deletes() {
    let tx = json!({
        "TransactionType": "PQKeySet",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Fee": "10",
        "Sequence": 8,
        "SigningPubKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020",
        "PQKeyID": "B5F762798A53D543A014CAF8B297CFF8F2F937E8",
    });
    let blob = encode_transaction_json(&tx).unwrap();
    let mut field = vec![0x05, 0x11];
    field.extend(hex::decode("B5F762798A53D543A014CAF8B297CFF8F2F937E8").unwrap());
    assert!(blob.windows(22).any(|w| w == field));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), tx);
}

/// A `PQPublicKey` ledger entry and a `Manifest` entry (the field layout of
/// `ledger_entries.macro:643-678`) encode and decode.
#[test]
fn the_new_ledger_entries_round_trip() {
    let pq_entry = json!({
        "LedgerEntryType": "PQPublicKey",
        "Flags": 0,
        "PQPublicKeyType": 2,
        "PQPublicKeyData": "AB".repeat(1312),
        "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "OwnerNode": "0000000000000000",
        "PreviousTxnID": "07C8AB7158FA9A7E6DA120FD6591D2C9396215AAC28E4C484E95CF94BEBC3E9C",
        "PreviousTxnLgrSeq": 5,
    });
    let bytes = encode_transaction_json(&pq_entry).unwrap();
    assert_eq!(bytes[..3], [0x11, 0x00, 0x92]);
    assert_eq!(decode_transaction_binary(&bytes).unwrap(), pq_entry);

    let manifest_entry = json!({
        "LedgerEntryType": "Manifest",
        "Flags": 0,
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "PublicKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020",
        "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A",
        "Sequence": 1,
        "MasterSignature": "AA",
        "Signature": "BB",
        "ManifestID": "07C8AB7158FA9A7E6DA120FD6591D2C9396215AAC28E4C484E95CF94BEBC3E9C",
        "OwnerNode": "0000000000000000",
        "PreviousTxnID": "07C8AB7158FA9A7E6DA120FD6591D2C9396215AAC28E4C484E95CF94BEBC3E9C",
        "PreviousTxnLgrSeq": 5,
    });
    let bytes = encode_transaction_json(&manifest_entry).unwrap();
    assert_eq!(bytes[..3], [0x11, 0x00, 0x4D]);
    assert_eq!(decode_transaction_binary(&bytes).unwrap(), manifest_entry);
}

/// A `SetManifest` carries the manifest's fields in the `Manifest` object
/// (`E0 28`), with an empty `SigningPubKey` and an empty `TxnSignature`
/// (`SetManifest.cpp:66-97`).
#[test]
fn a_set_manifest_envelope_round_trips() {
    let tx = json!({
        "TransactionType": "SetManifest",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Fee": "3863000",
        "Sequence": 3,
        "SigningPubKey": "",
        "TxnSignature": "",
        "Manifest": {
            "PublicKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020",
            "Sequence": 1,
            "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A",
            "MasterSignature": "AA",
            "Signature": "BB",
        },
    });
    let blob = encode_transaction_json(&tx).unwrap();
    assert_eq!(blob[..3], [0x12, 0x00, 0x61]);
    assert!(blob.windows(2).any(|w| w == [0xE0, 0x28]));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), tx);
}
