//! A contract's parameters: fields of the two serialized types AlphaNet adds, `Data` (a value and what type it is of) and
//! `DataType` (only the type), as `STData` and `STDataType` write them in xrpld's `xrplf/smart-contracts` code.
// The codec needs the `std` feature, AlphaNet's definitions `pq`.
#![cfg(all(feature = "std", feature = "pq"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use serde_json::{json, Value};
use xrpl_core::codec::definitions::Definitions;

fn call(value: Value) -> Value {
    json!({"TransactionType": "ContractCall", "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "12", "Sequence": 1, "Flags": 0, "NetworkID": 24100,
           "ContractAccount": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "FunctionName": "676F", "Gas": 5,
           "Parameters": [{"Parameter": {"ParameterFlag": 65536, "ParameterValue": value}}]})
}

/// Each type a value may be of: its JSON, and the bytes after the field's header (`011B`): the type's number, then the value as
/// a field of that type writes it.
#[test]
fn a_value_and_the_type_it_is_of() {
    let defs = Definitions::alphanet();
    let account = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
    let id = "F667B0CA50CC7709A220B0561B85E53A48461FA8";
    for (kind, value, bytes) in [
        ("UINT8", json!(7), "001007".to_string()),
        ("UINT16", json!(7), "00010007".into()),
        ("UINT32", json!(7), "000200000007".into()),
        (
            "UINT64",
            json!("00000000000000FF"),
            "000300000000000000FF".into(),
        ),
        (
            "UINT128",
            json!("AB".repeat(16)),
            format!("0004{}", "AB".repeat(16)),
        ),
        (
            "UINT160",
            json!("AB".repeat(20)),
            format!("0011{}", "AB".repeat(20)),
        ),
        (
            "UINT192",
            json!("AB".repeat(24)),
            format!("0015{}", "AB".repeat(24)),
        ),
        (
            "UINT256",
            json!("AB".repeat(32)),
            format!("0005{}", "AB".repeat(32)),
        ),
        ("VL", json!("ABCD"), "000702ABCD".into()),
        ("ACCOUNT", json!(account), format!("000814{id}")),
        ("AMOUNT", json!("5"), "00064000000000000005".into()),
        (
            "ISSUE",
            json!({"currency": "XRP"}),
            format!("0018{}", "00".repeat(20)),
        ),
        (
            "CURRENCY",
            json!("USD"),
            "001A0000000000000000000000005553440000000000".into(),
        ),
    ] {
        let tx = call(json!({"type": kind, "value": value}));
        let blob = defs.encode(&tx).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let hex = hex::encode_upper(&blob);
        assert!(
            hex.contains(&format!("205600010000011B{bytes}E1F1")),
            "{kind}: {hex}"
        );
        assert_eq!(defs.decode(&blob).unwrap(), tx, "{kind}");
    }
}

/// A function that asks for a payment, as ContractCreate declares it.
#[test]
fn only_the_type() {
    let defs = Definitions::alphanet();
    let tx = json!({"TransactionType": "ContractCreate", "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "12", "Sequence": 1, "Flags": 0, "NetworkID": 24100,
        "ContractCode": "0061", "Functions": [{"Function": {"FunctionName": "676F", "Parameters": [
            {"Parameter": {"ParameterFlag": 65536, "ParameterType": {"type": "AMOUNT"}}}]}}]});
    let blob = defs.encode(&tx).unwrap();
    let hex = hex::encode_upper(&blob);
    assert!(hex.contains("205600010000011C0006E1F1"), "{hex}");
    assert_eq!(defs.decode(&blob).unwrap(), tx);
}

#[test]
fn what_is_refused() {
    let defs = Definitions::alphanet();
    for (why, value) in [
        (
            "a type there is not",
            json!({"type": "PATHSET", "value": "5"}),
        ),
        ("no type", json!({"value": "5"})),
        ("no value", json!({"type": "AMOUNT"})),
        ("not an object", json!("5")),
        (
            "a value that is not of the type",
            json!({"type": "UINT8", "value": 256}),
        ),
    ] {
        assert!(defs.encode(&call(value)).is_err(), "{why}");
    }
    let good = defs
        .encode(&call(json!({"type": "UINT8", "value": 7})))
        .unwrap();
    let at = good
        .windows(3)
        .position(|w| w == [0x00, 0x10, 0x07])
        .unwrap();
    let mut bad = good.clone();
    bad[at + 1] = 0x12;
    assert!(
        defs.decode(&bad).is_err(),
        "a type whose length no reader knows"
    );
}

/// Two transactions as `xrpld` itself signed and applied them on a private
/// network of XRPLF's smart-contract code (23 December 2026): a contract with
/// a function that takes a payment, and a call that pays 5 drops. Read and
/// written again, byte for byte.
#[test]
fn as_xrpld_writes_them() {
    let answer = include_str!("../src/codec/definitions_alphanet.json");
    let defs =
        Definitions::from_server_definitions(&serde_json::from_str(answer).unwrap()).unwrap();
    for (kind, blob) in [
        ("ContractCreate", "1200672100005E8722000000002400000008201B000000736840000000000359767321025DD36629B51A5B63E9A9FDA4646FA8180CFA8C521D5CC05B54D16BCD96CC1FC474473045022100A4406B11629C065CF2462356A20CAE0FCE8BF7F8422903840820A8D848C6137502200733FB9B469E41BE51D7DCCCC9D87E162BBEED80EB04595D24CC11B42FE81C787033270061736D010000000105016000017F0302010007060102676F00000A0601040041010B0002016181144106EF973109B683FFB2E99F6B4624F6834D6277F020E028703402676FF023E02B205600010000011C0006E1F1E1F1"),
        ("ContractCall", "12006C2100005E8722000000002400000008201B00000082205400002710684000000000002AF8732103420C0C493781CCAB8A8780E6191589C11D6D4426E24190471496EA1D39ED2CAC74463044022060E635214C44CC9AC6F75F984435900E96EC3BDA5B97F1560E28DA95EBA4551602201A042227C82279CCA5C338E0F9FAE42275EB858E0B33B2D73D055C82BE9AB9E6703402676F8114E8E9D8899DA92BF79A94522890D49CF65FA83CE080211448F93452712082C6777AA1145B3DD372DC2FC15AF023E02B205600010000011B00064000000000000005E1F1"),
    ] {
        let bytes = hex::decode(blob).unwrap();
        let tx = defs.decode(&bytes).unwrap();
        assert_eq!(tx["TransactionType"], kind);
        assert_eq!(hex::encode_upper(defs.encode(&tx).unwrap()), blob);
    }
    let paid = defs.decode(&hex::decode("12006C2100005E8722000000002400000008201B00000082205400002710684000000000002AF8732103420C0C493781CCAB8A8780E6191589C11D6D4426E24190471496EA1D39ED2CAC74463044022060E635214C44CC9AC6F75F984435900E96EC3BDA5B97F1560E28DA95EBA4551602201A042227C82279CCA5C338E0F9FAE42275EB858E0B33B2D73D055C82BE9AB9E6703402676F8114E8E9D8899DA92BF79A94522890D49CF65FA83CE080211448F93452712082C6777AA1145B3DD372DC2FC15AF023E02B205600010000011B00064000000000000005E1F1").unwrap()).unwrap();
    let parameter = &paid["Parameters"][0]["Parameter"];
    assert_eq!(
        parameter["ParameterValue"],
        json!({"type": "AMOUNT", "value": "5"})
    );
}

/// What a contract keeps for an account (`ContractJson`, the type `Json`): read as its bytes in hex, since xrpld's own JSON
/// leaves out what type each value is of, and nothing could write the entry again from it. The bytes are `STJson::add`'s: 00
/// for an object, then each key and each value with its length; a value starts with its type.
#[test]
fn what_a_contract_keeps() {
    let defs = Definitions::alphanet();
    // {"total": the UInt32 5}
    let kept = "0005746F74616C050200000005";
    let entry = json!({"LedgerEntryType": "ContractData", "Flags": 0, "ContractJson": kept,
        "Owner": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "ContractAccount": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "OwnerNode": "0"});
    let bytes = defs.encode(&entry).unwrap();
    let written = hex::encode_upper(&bytes);
    assert!(
        written.contains(&format!("011D0D{kept}")),
        "type 29, field 1, thirteen bytes: {written}"
    );
    let again = defs.decode(&bytes).unwrap();
    assert_eq!(again["ContractJson"], kept);
    assert_eq!(defs.encode(&again).unwrap(), bytes);
    // A length past the end.
    let at = written.find("011D0D").unwrap() / 2 + 2;
    let mut bad = bytes;
    bad[at] = 0xC0;
    assert!(defs.decode(&bad).is_err());
}
