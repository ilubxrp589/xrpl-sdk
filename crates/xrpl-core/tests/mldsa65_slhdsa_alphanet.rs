//! XRPLF's two saved AlphaNet payments with the new account key types,
//! stored in `tests/vectors/mldsa65_slhdsa_alphanet.json` as AlphaNet's
//! public RPC returned them (read 2026-12-13):
//!
//! - `C3D7A6A8…` (ledger 1,083,720): a payment signed with an ML-DSA-65 key;
//! - `A5040E8A…` (ledger 1,083,711): a payment signed with an SLH-DSA-SHA2-128s
//!   key.
//!
//! XRPLF's own `xrpld` signed both, hedged, so the tests verify, never sign:
//! the transaction re-encodes (AlphaNet numbering, NetworkID 24100) to a
//! blob of the length and hash AlphaNet gave, the real signature verifies
//! over the re-encoded signing bytes, the same signature with one bit
//! changed does not, and the account ID of the key is the `Account`.

#![cfg(any(feature = "mldsa65", feature = "slhdsa"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::address::{decode_account_id, encode_key_token, KeyToken};
use xrpl_core::codec::definitions::Definitions;
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::{pq_key, verify_signing_data, verify_transaction, KeyType};
use xrpl_core::hashes::{amendment_id, transaction_id};

fn file() -> Value {
    serde_json::from_str(include_str!("vectors/mldsa65_slhdsa_alphanet.json")).unwrap()
}

fn transaction(hash: &str) -> Value {
    file()["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["hash"] == hash)
        .unwrap()
        .clone()
}

fn hex_field(tx: &Value, name: &str) -> Vec<u8> {
    hex::decode(tx[name].as_str().unwrap()).unwrap()
}

/// What both payments must show; returns the signing data, the key and the
/// signature for the scheme's own checks.
fn check_saved_payment(hash: &str, key_type: KeyType) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let saved = transaction(hash);
    assert_eq!(saved["key_type"], key_type.to_string());
    assert_eq!(saved["validated"], true);
    assert_eq!(saved["result"], "tesSUCCESS");
    let tx = &saved["tx_json"];
    assert_eq!(tx["NetworkID"], 24100);
    Definitions::alphanet().scope(|| {
        // Encoded under AlphaNet's numbering: the blob AlphaNet holds.
        let blob = encode_transaction_json(tx).unwrap();
        assert_eq!(
            u64::try_from(blob.len()).unwrap(),
            saved["tx_bytes"].as_u64().unwrap()
        );
        assert_eq!(transaction_id(&blob).to_string(), hash);
        assert_eq!(&decode_transaction_binary(&blob).unwrap(), tx);

        // The real signature over the re-encoded signing bytes.
        let key = hex_field(tx, "SigningPubKey");
        let signature = hex_field(tx, "TxnSignature");
        let data = encode_for_signing(tx).unwrap();
        assert!(data.starts_with(b"STX\0"));
        assert!(verify_signing_data(&key, &data, &signature).unwrap());
        assert!(verify_transaction(tx).unwrap());

        // One flipped bit, anywhere, is refused.
        for at in [0, signature.len() / 2, signature.len() - 1] {
            let mut bad = signature.clone();
            bad[at] ^= 0x01;
            assert!(
                !verify_signing_data(&key, &data, &bad).unwrap(),
                "byte {at}"
            );
            let mut forged = tx.clone();
            forged["TxnSignature"] = Value::String(hex::encode_upper(&bad));
            assert!(!verify_transaction(&forged).unwrap());
        }
        // A signature one byte short is refused before anything else.
        assert!(!verify_signing_data(&key, &data, &signature[1..]).unwrap());

        // The key's account ID is the Account.
        let account = decode_account_id(tx["Account"].as_str().unwrap()).unwrap();
        assert_eq!(pq_key::signing_key_account_id(&key), Some(account));
        (data, key, signature)
    })
}

/// The amendments of the two key types, enabled in ledger 1,083,649.
#[test]
fn the_saved_amendments_are_the_two_key_types() {
    let amendments = &file()["amendments"];
    for name in ["QuantumMLDSA65", "QuantumSphincs"] {
        let id = amendment_id(name).to_string();
        assert_eq!(amendments[&id]["ledger_index"], 1_083_649, "{name}");
        assert_eq!(amendments[&id]["result"], "tesSUCCESS");
    }
}

/// `C3D7A6A8…`: an ML-DSA-65 payment from `rf3aaY63…` (a 1,952-byte key,
/// a 3,309-byte signature, 5,342 bytes in all).
#[cfg(feature = "mldsa65")]
#[test]
fn the_saved_ml_dsa_65_payment_verifies() {
    use xrpl_core::crypto::mldsa65;
    let hash = "C3D7A6A803FD6CE8EC8D2763FF65B0B8B546B5FDA80F5CFD2035786CCC305B95";
    let (data, key, signature) = check_saved_payment(hash, KeyType::MlDsa65);
    assert_eq!(key.len(), mldsa65::PUBLIC_KEY_LEN);
    assert_eq!(signature.len(), mldsa65::SIGNATURE_LEN);
    assert!(mldsa65::verify(&key, &data, &signature).unwrap());
    let tx = &transaction(hash)["tx_json"];
    assert_eq!(tx["Account"], "rf3aaY63cVEFd7sHdv53MTED7t4JN71qwy");
    // The key's AccountPublic token (2,673 characters).
    let token = encode_key_token(KeyToken::AccountPublic, &key).unwrap();
    assert_eq!(token.len(), 2673);
    assert!(token.starts_with("pYFqBXwyWNGH") && token.ends_with("vcUDnx"));
    assert!(encode_key_token(KeyToken::NodePublic, &key).is_err());
}

/// `A5040E8A…`: an SLH-DSA payment from `r9LE2LBA…` (a 33-byte `F5` key, a
/// 7,856-byte signature, 7,980 bytes in all).
#[cfg(feature = "slhdsa")]
#[test]
fn the_saved_sphincs_payment_verifies() {
    use xrpl_core::crypto::slhdsa;
    let hash = "A5040E8A923703EF7FAED516C852729AFC4D5E5AB99B28FB0646A039E5B03C67";
    let (data, key, signature) = check_saved_payment(hash, KeyType::Sphincs);
    assert_eq!((key.len(), key[0]), (33, 0xF5));
    assert_eq!(signature.len(), slhdsa::SIGNATURE_LEN);
    assert!(slhdsa::verify(&key, &data, &signature).unwrap());
    let tx = &transaction(hash)["tx_json"];
    assert_eq!(tx["Account"], "r9LE2LBAv1tA6LTELwQaCVUDmNzeKzZGSb");
    let token = encode_key_token(KeyToken::AccountPublic, &key).unwrap();
    assert!(token.starts_with("aKWVmMfe5K79") && token.ends_with("pTn9GW"));
    // The same key with another first byte is no key at all.
    let mut f4 = key.clone();
    f4[0] = 0xF4;
    assert!(!verify_signing_data(&f4, &data, &signature).unwrap_or(false));
}
