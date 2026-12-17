//! The three post-quantum algorithms in one build (`--features falcon`, which
//! turns on `pq`): ML-DSA-44 (`KeyType::Dilithium`), UOV (`KeyType::Uov`) and
//! Falcon-512 (`KeyType::Falcon`), and how Falcon sits with the numbering
//! profiles of `codec::Definitions`.
//!
//! Falcon adds no transaction type, field, ledger entry or result code, so
//! its key type, keys, tokens and signatures are the same under every
//! numbering; a Falcon key signs a transaction under AlphaNet's numbers
//! (`NetworkID` 24100) exactly as under develop's. It has no key form or
//! reference under any profile: it always travels in full. A Falcon master
//! key may name a UOV signing key; a UOV master may not name a Falcon one
//! (`manifestKeysEnabled`, `Manifest.cpp:212-233` at
//! `xrplf/alphanet-uov-falcon` @`8b755aec22`).

#![cfg(feature = "falcon")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use std::sync::OnceLock;
use xrpl_core::address::{encode_key_token, KeyToken, KeyType};
use xrpl_core::codec::definitions::{Definitions, ALPHANET_NETWORK_ID};
use xrpl_core::crypto::pq_key::{self, AccountReference, PqKeys};
use xrpl_core::crypto::{
    falcon, sign_for_multisigning, sign_transaction, uov, verify_signing_data, verify_transaction,
    verify_transaction_with_keys, Keypair, Seed, SignatureCheck,
};
use xrpl_core::manifest;
use xrpl_core::transaction::pq_key_set;
use xrpl_core::CoreError;

/// One key of each post-quantum type (UOV key generation is slow in a debug
/// build, so they are made once).
struct Keys {
    dilithium: Keypair,
    uov: Keypair,
    falcon: Keypair,
}

fn keys() -> &'static Keys {
    static K: OnceLock<Keys> = OnceLock::new();
    K.get_or_init(|| Keys {
        dilithium: Keypair::from_seed(&Seed::from_bytes([0x31; 16], KeyType::Dilithium)).unwrap(),
        uov: Keypair::from_seed(&Seed::from_bytes([0x32; 16], KeyType::Uov)).unwrap(),
        falcon: Keypair::from_seed(&Seed::from_bytes([0x33; 16], KeyType::Falcon)).unwrap(),
    })
}

/// Every numbering the SDK bundles.
fn numberings() -> [&'static Definitions; 3] {
    [
        Definitions::develop(),
        Definitions::alphanet(),
        Definitions::uov_develop(),
    ]
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// All five key types read and print as `xrpld`'s `key_type` writes them,
/// and the refusal names them all.
#[test]
fn five_key_types() {
    for (text, key_type) in [
        ("ed25519", KeyType::Ed25519),
        ("secp256k1", KeyType::Secp256k1),
        ("dilithium", KeyType::Dilithium),
        ("uov", KeyType::Uov),
        ("falcon", KeyType::Falcon),
    ] {
        assert_eq!(text.parse::<KeyType>().unwrap(), key_type);
        assert_eq!(text.to_uppercase().parse::<KeyType>().unwrap(), key_type);
        assert_eq!(key_type.to_string(), text);
        assert_eq!(serde_json::to_value(key_type).unwrap(), json!(text));
    }
    let refused = "rsa".parse::<KeyType>().unwrap_err().to_string();
    // With `slhdsa`, `mldsa65`, `shrincs` or `passkey` too, the refusal names
    // their key types after these five.
    let five = if cfg!(any(
        feature = "slhdsa",
        feature = "mldsa65",
        feature = "shrincs",
        feature = "passkey"
    )) {
        r#""ed25519", "secp256k1", "dilithium", "uov", "falcon""#
    } else {
        r#""ed25519", "secp256k1", "dilithium", "uov" or "falcon""#
    };
    assert!(refused.contains(five), "{refused}");
}

/// Each key signs the signing data itself and verifies with its verifying
/// key; no algorithm's signature verifies under another's key.
#[test]
fn each_algorithm_verifies_only_its_own() {
    let k = keys();
    let data = b"STX\0...the fields...";
    let all = [
        (&k.dilithium, 2420, 1312),
        (&k.uov, uov::SIGNATURE_LEN, pq_key::UOV_KEY_FORM_LEN),
        (&k.falcon, falcon::SIGNATURE_LEN, falcon::PUBLIC_KEY_LEN),
    ];
    let signatures: Vec<Vec<u8>> = all
        .iter()
        .map(|(keys, signature_len, key_len)| {
            let signature = keys.sign_signing_data(data).unwrap();
            assert_eq!(signature.len(), *signature_len);
            assert_eq!(keys.verifying_key().len(), *key_len);
            signature
        })
        .collect();
    for (i, (keys, _, _)) in all.iter().enumerate() {
        for (j, signature) in signatures.iter().enumerate() {
            let verdict =
                verify_signing_data(keys.verifying_key(), data, signature).unwrap_or(false);
            assert_eq!(verdict, i == j, "key {i}, signature {j}");
        }
    }
}

/// A Falcon key, its address and its tokens are the same under every
/// numbering: Falcon has nothing a numbering gives a number to.
#[test]
fn falcon_keys_and_tokens_do_not_depend_on_the_numbering() {
    let seed = Seed::from_bytes([0x44; 16], KeyType::Falcon);
    let outside = Keypair::from_seed(&seed).unwrap();
    let token = encode_key_token(KeyToken::NodePublic, outside.public_key()).unwrap();
    for definitions in numberings() {
        definitions.scope(|| {
            let inside = Keypair::from_seed(&seed).unwrap();
            assert_eq!(inside.public_key(), outside.public_key());
            assert_eq!(inside.classic_address(), outside.classic_address());
            assert_eq!(
                encode_key_token(KeyToken::NodePublic, inside.public_key())
                    .unwrap()
                    .as_str(),
                token.as_str()
            );
            assert_eq!(
                pq_key::signing_key_account_id(inside.public_key()),
                Some(*outside.account_id().as_bytes())
            );
        });
    }
}

/// A Falcon key signs a payment under AlphaNet's numbers (`NetworkID`
/// 24100): the key and the signature go in whole (VL `C3 C0` and `C2 D9`),
/// it verifies with no lookup, and the blob reads back. Under develop's
/// numbers AlphaNet's `NetworkID` is refused, as for any key.
#[test]
fn falcon_signs_under_alphanet_numbers() {
    let falcon = &keys().falcon;
    let tx = json!({"TransactionType": "Payment", "Account": falcon.classic_address(),
        "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1000000",
        "Fee": "12", "Sequence": 1, "NetworkID": ALPHANET_NETWORK_ID});
    let alphanet = Definitions::alphanet();
    alphanet.scope(|| {
        let signed = sign_transaction(&tx, falcon).unwrap();
        assert!(verify_transaction(&signed).unwrap());
        assert_eq!(
            verify_transaction_with_keys(&signed, &PqKeys::default()).unwrap(),
            SignatureCheck::Valid
        );
        let blob = alphanet.encode(&signed).unwrap();
        let mut key_field = vec![0x73, 0xC3, 0xC0];
        key_field.extend_from_slice(falcon.public_key());
        assert!(contains(&blob, &key_field));
        let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
        assert_eq!(signature.len(), falcon::SIGNATURE_LEN);
        let mut signature_field = vec![0x74, 0xC2, 0xD9];
        signature_field.extend_from_slice(&signature);
        assert!(contains(&blob, &signature_field));
        let decoded = alphanet.decode(&blob).unwrap();
        assert_eq!(alphanet.encode(&decoded).unwrap(), blob);
        assert!(verify_transaction(&decoded).unwrap());
        // A changed amount: refused.
        let mut changed = signed.clone();
        changed["Amount"] = json!("1000001");
        assert!(!verify_transaction(&changed).unwrap());
    });
    assert!(matches!(
        sign_transaction(&tx, falcon),
        Err(CoreError::WrongDefinitions(_))
    ));
}

/// One multi-signed transaction on AlphaNet with a UOV signer (by its `F1`
/// reference) and a Falcon signer (by its key): valid once the UOV key is
/// known, unresolved without it, invalid when the Falcon signature is
/// changed.
#[test]
fn uov_and_falcon_multisign_together_on_alphanet() {
    let k = keys();
    let tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Fee": "100", "Sequence": 7, "SigningPubKey": "", "NetworkID": ALPHANET_NETWORK_ID});
    Definitions::alphanet().scope(|| {
        let mut entries: Vec<([u8; 20], Value)> = [&k.uov, &k.falcon]
            .into_iter()
            .map(|keys| {
                let signer = sign_for_multisigning(&tx, &keys.classic_address(), keys).unwrap();
                (*keys.account_id().as_bytes(), json!({ "Signer": signer }))
            })
            .collect();
        entries.sort_by_key(|(id, _)| *id);
        let mut multi = tx.clone();
        multi["Signers"] = json!(entries.iter().map(|(_, e)| e).collect::<Vec<_>>());
        let published = PqKeys::new([k.uov.verifying_key().to_vec()]);
        assert_eq!(
            verify_transaction_with_keys(&multi, &published).unwrap(),
            SignatureCheck::Valid
        );
        assert_eq!(
            verify_transaction_with_keys(&multi, &PqKeys::default()).unwrap(),
            SignatureCheck::Unresolved {
                key_ids: vec![*k.uov.account_id().as_bytes()]
            }
        );
        let at = entries
            .iter()
            .position(|(id, _)| id == k.falcon.account_id().as_bytes())
            .unwrap();
        let signature = multi["Signers"][at]["Signer"]["TxnSignature"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut bytes = hex::decode(&signature).unwrap();
        bytes[333] ^= 0x01;
        multi["Signers"][at]["Signer"]["TxnSignature"] = json!(hex::encode_upper(bytes));
        assert_eq!(
            verify_transaction_with_keys(&multi, &published).unwrap(),
            SignatureCheck::Invalid
        );
    });
}

/// Under every profile a Falcon key has no key form, key id or reference,
/// is not a key a `PQKeySet` publishes, and is skipped by `PqKeys`.
#[test]
fn falcon_has_no_key_form_under_any_profile() {
    let falcon = &keys().falcon;
    for definitions in numberings() {
        definitions.scope(|| {
            assert!(pq_key::key_form(falcon.public_key()).is_err());
            assert!(pq_key::key_id(falcon.public_key()).is_err());
            assert!(pq_key::validator_reference(falcon.public_key()).is_err());
            assert!(AccountReference::new(falcon.clone()).is_err());
            assert!(
                pq_key_set::publish_key(&falcon.classic_address(), falcon.public_key()).is_err()
            );
        });
    }
    // A key it cannot read is no key in a lookup: a UOV signature by
    // reference stays unresolved.
    let uov = &keys().uov;
    let tx = json!({"TransactionType": "AccountSet", "Account": uov.classic_address(),
        "Fee": "10", "Sequence": 1, "NetworkID": ALPHANET_NETWORK_ID});
    Definitions::alphanet().scope(|| {
        let signed = sign_transaction(&tx, uov).unwrap();
        assert_eq!(
            verify_transaction_with_keys(&signed, &PqKeys::new([falcon.public_key().to_vec()]))
                .unwrap(),
            SignatureCheck::Unresolved {
                key_ids: vec![*uov.account_id().as_bytes()]
            }
        );
    });
}

/// Validator manifests mixing the algorithms, as `xrpld` takes them: a
/// Falcon master may name a UOV or an ML-DSA-44 signing key and the other
/// way round for ML-DSA-44; a UOV master names only a UOV signing key. The
/// manifest's signing data is the same under every numbering.
#[test]
fn manifests_mixing_the_algorithms() {
    let k = keys();
    // Falcon master (897), UOV signing key (its 46,593-byte key form): 5 +
    // (1 + 2 + 897) + (1 + 3 + 46,593) + (1 + 1 + 135) + (2 + 2 + 666).
    let bytes = manifest::sign_manifest(&k.falcon, &k.uov, 1, None).unwrap();
    assert_eq!(bytes.len(), 48_309);
    assert!(manifest::verify_manifest(&bytes).unwrap());
    assert_eq!(
        manifest::set_manifest_account(&bytes).unwrap().to_string(),
        k.falcon.classic_address()
    );
    assert_eq!(
        manifest::manifest_key_name(k.falcon.public_key()),
        k.falcon.public_key()
    );
    // ML-DSA-44 master, Falcon signing key: 5 + (1 + 2 + 1312) + (1 + 2 +
    // 897) + (1 + 2 + 666) + (2 + 2 + 2420).
    let bytes = manifest::sign_manifest(&k.dilithium, &k.falcon, 2, None).unwrap();
    assert_eq!(bytes.len(), 5_313);
    assert!(manifest::verify_manifest(&bytes).unwrap());
    // Falcon master, ML-DSA-44 signing key.
    let bytes = manifest::sign_manifest(&k.falcon, &k.dilithium, 3, None).unwrap();
    assert!(manifest::verify_manifest(&bytes).unwrap());
    // A UOV master signs only for a UOV signing key.
    assert!(manifest::sign_manifest(&k.uov, &k.falcon, 4, None).is_err());
    // The signing data does not depend on the numbering.
    let fields = json!({
        "PublicKey": hex::encode_upper(k.falcon.public_key()),
        "SigningPubKey": hex::encode_upper(k.uov.verifying_key()),
        "Sequence": 1,
    });
    let develop = manifest::manifest_signing_data(&fields).unwrap();
    for definitions in numberings() {
        assert_eq!(
            definitions.scope(|| manifest::manifest_signing_data(&fields).unwrap()),
            develop
        );
    }
}
