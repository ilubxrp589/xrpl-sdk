//! AlphaNet's build `c755b98` (live since about 2026-12-18): its
//! `server_definitions` (`2E6A6538…`, fetched 2026-12-22 02:46Z) and the
//! rules of the three transactions it adds, from XRPLF's public branches:
//!
//! - `PaymentChannelRotate` (199), `xrplf/paychan-key-move` @`502f5027a2`;
//! - `QuantumRecover` (198) and `tefKEY_RETIRED`, `xrplf/quantum-sunset`
//!   @`49dc7caf65`;
//! - `ConfidentialMPTMigrate` (254), `xrplf/confidential-balance-move`
//!   @`fb83da2288` (the `lattice` feature).
//!
//! Each `validate` refusal is the one `xrpld`'s `preflight` (or a stateless
//! check of `preclaim`) gives, named by its code; each price is
//! `calculateBaseFee`'s.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use xrpl_core::address::encode_account_id;
use xrpl_core::codec::definitions::{Definitions, ALPHANET_DEFINITIONS_HASH};
use xrpl_core::transaction::cost::transaction_cost;
use xrpl_core::transaction::models::Tx;
use xrpl_core::types::AccountId;

const OWNER: &str = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
const ACCOUNT: &str = "rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67";
const CHANNEL: &str = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
const ED25519_KEY: &str = "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63";
const SECP256K1_KEY: &str = "030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435";

/// `tx` read and checked under AlphaNet's numbering.
fn check(tx: &Value) -> Result<(), String> {
    Definitions::alphanet().scope(|| {
        let typed = Tx::from_value(tx.clone()).map_err(|e| e.to_string())?;
        if matches!(typed, Tx::Other(_)) {
            return Err(format!("{} is not typed", typed.transaction_type()));
        }
        typed.validate().map_err(|e| e.to_string())
    })
}

/// The refusal of `tx` names `code`.
fn refused(tx: &Value, code: &str) {
    match check(tx) {
        Err(e) => assert!(e.contains(code), "{e} does not name {code}"),
        Ok(()) => panic!("accepted, but xrpld refuses it with {code}: {tx}"),
    }
}

/// A key of `len` bytes starting with `first`, as hex.
fn key(first: u8, len: usize) -> String {
    let mut k = vec![0x5Au8; len];
    k[0] = first;
    hex::encode_upper(k)
}

#[test]
fn the_alphanet_definitions_are_c755b98s_answer() {
    assert_eq!(
        ALPHANET_DEFINITIONS_HASH,
        "2E6A6538037E37F408722A0553C1A120C6E38DFBB927886E1B99A0D1C1824065"
    );
    let a = Definitions::alphanet();
    assert_eq!(a.hash(), Some(ALPHANET_DEFINITIONS_HASH));
    assert_eq!(a.transaction_type_code("QuantumRecover").unwrap(), 198);
    assert_eq!(
        a.transaction_type_code("PaymentChannelRotate").unwrap(),
        199
    );
    assert_eq!(
        a.transaction_type_code("ConfidentialMPTMigrate").unwrap(),
        254
    );
    let expiration = a
        .field("PreviousKeyExpiration")
        .expect("PreviousKeyExpiration");
    assert_eq!((expiration.type_code, expiration.field_code), (2, 186)); // UInt32 186
    let previous = a.field("PreviousPublicKey").expect("PreviousPublicKey");
    assert_eq!((previous.type_code, previous.field_code), (7, 244)); // Blob 244
                                                                     // The numbers of 5f17c29 are all still there: the drill's lattice field among them.
    let adds = a.field("ConfidentialAdds").expect("ConfidentialAdds");
    assert_eq!((adds.type_code, adds.field_code), (16, 245));
    assert_eq!(a.transaction_type_code("PQKeySet").unwrap(), 242);
    // tefKEY_RETIRED: -106.
    let defs: Value =
        serde_json::from_str(xrpl_core::codec::definitions::ALPHANET_DEFINITIONS_JSON).unwrap();
    assert_eq!(defs["TRANSACTION_RESULTS"]["tefKEY_RETIRED"], -106);
    // The develop numbers have none of them.
    let d = Definitions::develop();
    for name in [
        "QuantumRecover",
        "PaymentChannelRotate",
        "ConfidentialMPTMigrate",
    ] {
        assert!(d.transaction_type_code(name).is_err(), "{name}");
    }
}

/// A channel's two new fields, in their own headers: UInt32 186 is
/// `20 BA`, Blob 244 is `70 F4`; and the three types' codes.
#[test]
fn the_new_items_encode_with_their_numbers() {
    let a = Definitions::alphanet();
    let entry = json!({"LedgerEntryType": "PayChannel", "PreviousKeyExpiration": 843_322_252u32,
        "PreviousPublicKey": ED25519_KEY});
    let bytes = a.encode(&entry).unwrap();
    let hexed = hex::encode_upper(&bytes);
    assert!(hexed.contains("20BA3244138C"), "{hexed}");
    assert!(hexed.contains(&format!("70F421{ED25519_KEY}")), "{hexed}");
    assert_eq!(a.decode(&bytes).unwrap(), entry);
    for (kind, code) in [
        ("QuantumRecover", "1200C6"),
        ("PaymentChannelRotate", "1200C7"),
        ("ConfidentialMPTMigrate", "1200FE"),
    ] {
        let bytes = a
            .encode(&json!({"TransactionType": kind, "NetworkID": 24100}))
            .unwrap();
        assert!(hex::encode_upper(bytes).starts_with(code), "{kind}");
    }
}

fn rotate(channel: &str, public_key: &str) -> Value {
    json!({"TransactionType": "PaymentChannelRotate", "Account": OWNER, "Fee": "10",
           "Sequence": 5, "NetworkID": 24100, "Channel": channel, "PublicKey": public_key})
}

#[test]
fn payment_channel_rotate_is_checked_as_its_preflight() {
    for k in [
        ED25519_KEY.to_owned(),
        SECP256K1_KEY.to_owned(),
        key(0x00, 1312), // ML-DSA-44
        key(0xF6, 65),   // P-256
        key(0x09, 897),  // Falcon-512
        key(0xF7, 49),   // SHRINCS
        key(0xF5, 33),   // SLH-DSA
        key(0x00, 1952), // ML-DSA-65
    ] {
        check(&rotate(CHANNEL, &k)).unwrap_or_else(|e| panic!("{}: {e}", &k[..4]));
    }
    refused(&rotate(&"00".repeat(32), ED25519_KEY), "temMALFORMED");
    // A UOV reference is never a channel's key; nor bytes of no key type.
    refused(&rotate(CHANNEL, &key(0xF1, 21)), "temMALFORMED");
    refused(&rotate(CHANNEL, &key(0xF2, 33)), "temMALFORMED");
    refused(&rotate(CHANNEL, &key(0x04, 33)), "temMALFORMED");
    refused(&rotate(CHANNEL, &key(0xF6, 64)), "temMALFORMED");
    // Not a type the develop numbers have.
    let typed = Tx::from_value(rotate(CHANNEL, ED25519_KEY)).unwrap();
    assert!(!matches!(typed, Tx::Other(_)));
    assert!(typed.validate().is_err());
}

fn recover(account: &str, owner: &str, proof_len: usize) -> Value {
    json!({"TransactionType": "QuantumRecover", "Account": account, "Fee": "200000",
           "Sequence": 10, "NetworkID": 24100, "Owner": owner,
           "ZKProof": "AB".repeat(proof_len)})
}

#[test]
fn quantum_recover_is_checked_as_its_preflight() {
    check(&recover(ACCOUNT, OWNER, 223_330)).unwrap();
    check(&recover(ACCOUNT, OWNER, 245_663)).unwrap();
    refused(&recover(OWNER, OWNER, 223_330), "temMALFORMED");
    refused(&recover(ACCOUNT, OWNER, 0), "temMALFORMED");
    refused(&recover(ACCOUNT, OWNER, 245_664), "temMALFORMED");

    // The signer: a full key of Account's own master key, and no classical one.
    let pq_key = key(0x00, 1312);
    let pq_account =
        encode_account_id(AccountId::from_public_key(&hex::decode(&pq_key).unwrap()).as_bytes());
    let mut tx = recover(&pq_account, OWNER, 1000);
    tx["SigningPubKey"] = json!(pq_key);
    check(&tx).unwrap();
    let mut other = recover(ACCOUNT, OWNER, 1000);
    other["SigningPubKey"] = json!(pq_key);
    refused(&other, "tefBAD_AUTH");
    for (k, code) in [
        (ED25519_KEY.to_owned(), "tefKEY_RETIRED"),
        (SECP256K1_KEY.to_owned(), "tefKEY_RETIRED"),
        (key(0xF1, 21), "temBAD_SIGNATURE"),
        (String::new(), "temBAD_SIGNATURE"),
    ] {
        let mut t = recover(ACCOUNT, OWNER, 1000);
        t["SigningPubKey"] = json!(k);
        refused(&t, code);
    }
    let mut multi = recover(ACCOUNT, OWNER, 1000);
    multi["SigningPubKey"] = json!("");
    multi["Signers"] = json!([{"Signer": {"Account": OWNER, "SigningPubKey": pq_key,
        "TxnSignature": "00"}}]);
    refused(&multi, "temBAD_SIGNATURE");
}

/// `QuantumRecover` costs one owner reserve, whoever signs;
/// `ConfidentialMPTMigrate` 35 base fees (one, and `kLatticeFeeMultiplier`
/// 34), one more per multi-signer; `PaymentChannelRotate` one.
#[test]
fn the_new_types_cost_what_calculate_base_fee_charges() {
    let cost = |tx: Value, signers: usize| {
        let c = transaction_cost(&tx, signers).unwrap();
        (c.base_fees, c.owner_reserves)
    };
    assert_eq!(
        cost(json!({"TransactionType": "QuantumRecover"}), 0),
        (0, 1)
    );
    assert_eq!(
        cost(json!({"TransactionType": "QuantumRecover"}), 3),
        (0, 1)
    );
    assert_eq!(
        cost(json!({"TransactionType": "ConfidentialMPTMigrate"}), 0),
        (35, 0)
    );
    assert_eq!(
        cost(json!({"TransactionType": "ConfidentialMPTMigrate"}), 2),
        (37, 0)
    );
    assert_eq!(
        cost(json!({"TransactionType": "PaymentChannelRotate"}), 0),
        (1, 0)
    );
    // At AlphaNet's 10 drops and a 200,000-drop owner reserve.
    let drops = transaction_cost(&json!({"TransactionType": "QuantumRecover"}), 0)
        .unwrap()
        .drops(10, 200_000);
    assert_eq!(drops, 200_000);
}

#[cfg(feature = "lattice")]
mod migrate {
    use super::*;
    use xrpl_core::transaction::models::lattice::{LatticeTx, TemCode};

    /// The issuance ID of an issuer, sequence 7.
    fn issuance(issuer: &str) -> String {
        let id = xrpl_core::address::decode_account_id(issuer).unwrap();
        format!("00000007{}", hex::encode_upper(id))
    }

    /// A migrate with zero polynomials (each below q) and a ZKProof of
    /// `proof_len` bytes.
    fn migrate(account: &str, proof_len: usize) -> Value {
        json!({"TransactionType": "ConfidentialMPTMigrate", "Account": account, "Fee": "350",
               "Sequence": 3, "NetworkID": 24100, "MPTokenIssuanceID": issuance(OWNER),
               "HolderEncryptionKey": "00".repeat(8_800),
               "HolderEncryptedAmount": "00".repeat(10_208),
               "IssuerEncryptedAmount": "00".repeat(352),
               "ZKProof": "00".repeat(proof_len)})
    }

    fn code(tx: &Value) -> Result<(), TemCode> {
        Definitions::alphanet().scope(|| {
            let typed = LatticeTx::from_value(tx.clone()).expect("a lattice transaction");
            assert_eq!(typed.transaction_type(), "ConfidentialMPTMigrate");
            assert_eq!(typed.to_value().unwrap(), *tx);
            typed.validate().map_err(|r| r.code)
        })
    }

    #[test]
    fn confidential_mpt_migrate_is_checked_as_its_preflight() {
        assert_eq!(code(&migrate(ACCOUNT, 223_291)), Ok(()));
        assert_eq!(code(&migrate(ACCOUNT, 223_290 + 49_152)), Ok(()));
        // The issuer holds no confidential balance.
        assert_eq!(code(&migrate(OWNER, 223_291)), Err(TemCode::Malformed));
        // A key that is not a lattice key: its length, or a coefficient at q.
        let mut t = migrate(ACCOUNT, 223_291);
        t["HolderEncryptionKey"] = json!("00".repeat(8_799));
        assert_eq!(code(&t), Err(TemCode::Malformed));
        let mut t = migrate(ACCOUNT, 223_291);
        t["HolderEncryptionKey"] = json!(format!("FF{}", "FF".repeat(8_799)));
        assert_eq!(code(&t), Err(TemCode::Malformed));
        // The issuer's part is 352 bytes, and the whole encryption decodes.
        let mut t = migrate(ACCOUNT, 223_291);
        t["IssuerEncryptedAmount"] = json!("00".repeat(351));
        assert_eq!(code(&t), Err(TemCode::BadCiphertext));
        let mut t = migrate(ACCOUNT, 223_291);
        t["HolderEncryptedAmount"] = json!("00".repeat(10_207));
        assert_eq!(code(&t), Err(TemCode::BadCiphertext));
        let mut t = migrate(ACCOUNT, 223_291);
        t["HolderEncryptedAmount"] = json!("FF".repeat(10_208));
        assert_eq!(code(&t), Err(TemCode::BadCiphertext));
        // The receipt alone, or a register proof too long.
        assert_eq!(code(&migrate(ACCOUNT, 223_290)), Err(TemCode::Malformed));
        assert_eq!(
            code(&migrate(ACCOUNT, 223_290 + 49_153)),
            Err(TemCode::Malformed)
        );
        assert_eq!(code(&migrate(ACCOUNT, 1_000)), Err(TemCode::Malformed));
    }

    /// The issuer's move from an EC key to a lattice one is a
    /// `MPTokenIssuanceSet` with the lattice key and its register proof: its
    /// preflight does not change (the move is allowed in `preclaim`), so the
    /// lattice model takes it as it is.
    #[test]
    fn the_issuer_key_move_is_an_issuance_set_the_model_takes() {
        let tx = json!({"TransactionType": "MPTokenIssuanceSet", "Account": OWNER,
            "Fee": "350", "Sequence": 9, "NetworkID": 24100,
            "MPTokenIssuanceID": issuance(OWNER),
            "IssuerEncryptionKey": "00".repeat(8_800), "ZKProof": "00".repeat(1_000)});
        Definitions::alphanet().scope(|| {
            LatticeTx::from_value(tx).unwrap().validate().unwrap();
        });
    }
}
