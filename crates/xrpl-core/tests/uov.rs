//! UOV keys against `xrpld`'s and xrpl.js's own vectors, and UOV on the
//! ledger under AlphaNet's rules (`xrplf/alphanet-uov-falcon` @`8b755aec22`)
//! and under `xrplf/uov` @`666fc1d9d2`'s.
//!
//! - `tests/vectors/uov_xrpld.json`: the three key vectors of `xrpld`'s
//!   `UOV.cpp` (byte-identical in `xrplf/uov`'s `UOVVectors.h` and in
//!   xrpl.js's `uov.json`): seed → key form (SHA-256), key id, account
//!   reference, key hash, validator reference, and the signature with its
//!   salt; the NodeIDs of the validator references; and `xrplf/uov`'s
//!   family-seed wallet vector.
//! - xrpl.js `xrplf/alphanet-quantum-uov`'s PQKeySet codec test
//!   (`ripple-binary-codec/test/pq-key-set.test.ts`), with AlphaNet's numbers.
//! - The rules of `PQKeySet`, signing and verifying by reference, and
//!   manifests with UOV keys, under each profile.
//!
//! UOV key generation is slow in a debug build (about a second), so the
//! keys are made once.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use xrpl_core::address::{decode_key_token, decode_seed, encode_key_token, KeyToken, KeyType};
use xrpl_core::codec::definitions::{Definitions, Profile};
use xrpl_core::crypto::pq_key::{self, PqKeys, PqPublicKeyEntry};
use xrpl_core::crypto::signing::public_key_to_account_id;
use xrpl_core::crypto::{
    sha512_half, sign_for_multisigning, sign_transaction, uov, verify_signing_data,
    verify_transaction, verify_transaction_with_keys, Keypair, Seed, SignatureCheck, SigningKey,
};
use xrpl_core::hashes::keylet;
use xrpl_core::manifest;
use xrpl_core::transaction::pq_key_set;
use xrpl_core::CoreError;

fn fixture() -> &'static Value {
    static F: OnceLock<Value> = OnceLock::new();
    F.get_or_init(|| serde_json::from_str(include_str!("vectors/uov_xrpld.json")).unwrap())
}

fn unhex(v: &Value) -> Vec<u8> {
    hex::decode(v.as_str().unwrap()).unwrap()
}

/// Two UOV key pairs from family seeds, made once.
fn uov_keys() -> &'static (Keypair, Keypair) {
    static K: OnceLock<(Keypair, Keypair)> = OnceLock::new();
    K.get_or_init(|| {
        (
            Keypair::from_seed(&Seed::from_bytes([0x11; 16], KeyType::Uov)).unwrap(),
            Keypair::from_seed(&Seed::from_bytes([0x22; 16], KeyType::Uov)).unwrap(),
        )
    })
}

/// The `xrpld` vectors: every derived value and the signature, byte for byte.
#[test]
fn xrpld_vectors() {
    let f = fixture();
    let vectors = f["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 3);
    for (v, node_id) in vectors.iter().zip(f["node_ids"].as_array().unwrap()) {
        let seed = unhex(&v["seed"]);
        let public_key = uov::public_key(&seed).unwrap();
        let form = pq_key::key_form(&public_key).unwrap();
        assert_eq!(form.len(), 46_593);
        assert_eq!(form[..2], [0xF0, 0x01]);
        assert_eq!(
            hex::encode_upper(Sha256::digest(&form)),
            v["key_form_sha256"]
        );
        let key_id = pq_key::key_id(&form).unwrap();
        assert_eq!(hex::encode_upper(key_id), v["key_id"]);
        assert_eq!(
            hex::encode_upper(pq_key::account_reference(&key_id)),
            v["account_reference"]
        );
        assert_eq!(hex::encode_upper(sha512_half(&form)), v["key_hash"]);
        let reference = pq_key::validator_reference(&form).unwrap();
        assert_eq!(hex::encode_upper(reference), v["validator_reference"]);
        // calcNodeID of the validator reference.
        assert_eq!(
            hex::encode_upper(public_key_to_account_id(&reference)),
            *node_id
        );

        let message = unhex(&v["message"]);
        let salt: [u8; 16] = unhex(&v["salt"]).try_into().unwrap();
        let signature = uov::sign_with_salt(&seed, &message, &salt).unwrap();
        assert_eq!(hex::encode_upper(&signature), v["signature"]);
        assert!(uov::verify(&public_key, &message, &signature).unwrap());
        // As the SDK verifies any signature: with the key form.
        assert!(verify_signing_data(&form, &message, &signature).unwrap());
        // pq::verify refuses a tampered signature (UOV.cpp, tampered_signature_refused).
        let mut tampered = signature.clone();
        tampered[0] ^= 1;
        assert!(!uov::verify(&public_key, &message, &tampered).unwrap());
        let mut salted = signature.clone();
        salted[134] ^= 0x80;
        assert!(!uov::verify(&public_key, &message, &salted).unwrap());
    }
}

/// `xrplf/uov`'s wallet vector: the family seed derives the account key as
/// `wallet_propose key_type=uov` does, and the account reference has no
/// base58 form (`parseBase58<PublicKey>` refuses it; `PayChan_test.cpp:2294-2312`).
#[test]
fn xrpld_wallet_vector() {
    let w = &fixture()["wallet"];
    let family_seed = w["family_seed"].as_str().unwrap();
    let (entropy, _) = decode_seed(family_seed).unwrap();
    assert_eq!(hex::encode_upper(entropy), w["entropy"]);
    let keys = Keypair::from_seed(&Seed::from_base58_with_type(family_seed, KeyType::Uov).unwrap())
        .unwrap();
    assert_eq!(hex::encode_upper(keys.private_key()), w["seed"]);
    assert_eq!(hex::encode_upper(keys.public_key()), w["account_reference"]);
    assert_eq!(hex::encode_upper(keys.account_id().as_bytes()), w["key_id"]);
    assert_eq!(
        hex::encode_upper(pq_key::validator_reference(keys.verifying_key()).unwrap()),
        w["validator_reference"]
    );
    // The same key from its 32-byte seed.
    let again = Keypair::from_private_key(KeyType::Uov, keys.private_key()).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    assert_eq!(again.verifying_key(), keys.verifying_key());

    // No base58 token holds a UOV form: not the reference, not the validator
    // reference, not the key form. xrpld's test vector writes the reference
    // with AccountPublic's version byte only to show it is refused.
    let reference = keys.public_key();
    assert!(encode_key_token(KeyToken::AccountPublic, reference).is_err());
    assert!(decode_key_token(
        KeyToken::AccountPublic,
        w["account_reference_base58"].as_str().unwrap()
    )
    .is_err());
    let validator = pq_key::validator_reference(keys.verifying_key()).unwrap();
    assert!(encode_key_token(KeyToken::NodePublic, &validator).is_err());
    assert!(encode_key_token(KeyToken::NodePublic, keys.verifying_key()).is_err());
}

/// A UOV `Keypair`: the reference is its public key, the key form verifies,
/// and it signs as `xrpld` checks (random salt; each signature verifies).
#[test]
fn a_uov_keypair() {
    let (alice, _) = uov_keys();
    assert_eq!(alice.key_type(), KeyType::Uov);
    assert_eq!(alice.private_key().len(), 32);
    assert_eq!(alice.public_key().len(), 21);
    assert_eq!(alice.public_key()[0], 0xF1);
    assert_eq!(
        pq_key::key_form_type(alice.verifying_key()),
        Some(pq_key::UOV_IP)
    );
    assert_eq!(alice.account_id().as_bytes()[..], alice.public_key()[1..]);
    assert_eq!(
        *alice.account_id().as_bytes(),
        public_key_to_account_id(alice.verifying_key())
    );
    let one = alice.sign_message(b"hello").unwrap();
    let two = alice.sign_message(b"hello").unwrap();
    assert_eq!(one.len(), uov::SIGNATURE_LEN);
    assert_ne!(one, two, "a fresh salt each time");
    assert!(alice.verify_message(b"hello", &one).unwrap());
    assert!(alice.verify_message(b"hello", &two).unwrap());
    assert!(!alice.verify_message(b"hellO", &one).unwrap());
    // The reference itself verifies nothing.
    assert!(verify_signing_data(alice.public_key(), b"hello", &one).is_err());
    // A UOV seed is a family seed: base58 with the secp256k1 prefix.
    let seed = Seed::from_bytes([0x11; 16], KeyType::Uov);
    assert!(seed.to_base58().starts_with('s'));
    assert!(!seed.to_base58().starts_with("sEd"));
}

/// Signing by reference: the transaction carries `F1` ‖ key id, and the
/// signature verifies with the key a `PQPublicKey` entry holds, under the UOV
/// profiles; a missing entry is unresolved; a wrong one is invalid.
#[test]
fn signing_and_verifying_by_reference() {
    let (alice, bob) = uov_keys();
    let entry = || PqPublicKeyEntry::uov(alice.verifying_key()[2..].to_vec());
    for defs in [Definitions::alphanet(), Definitions::uov_develop()] {
        defs.scope(|| {
            let mut tx = json!({"TransactionType": "AccountSet", "Account": alice.classic_address(),
                "Fee": "10", "Sequence": 1});
            if defs.network_id().is_some() {
                tx["NetworkID"] = json!(24100);
            }
            let signed = sign_transaction(&tx, alice).unwrap();
            assert_eq!(
                signed["SigningPubKey"],
                hex::encode_upper(alice.public_key())
            );
            let published = PqKeys::new([alice.verifying_key().to_vec()]);
            assert_eq!(
                verify_transaction_with_keys(&signed, &published).unwrap(),
                SignatureCheck::Valid
            );
            let lookup = |id: &[u8; 20]| (id == alice.account_id().as_bytes()).then(entry);
            assert_eq!(
                verify_transaction_with_keys(&signed, &lookup).unwrap(),
                SignatureCheck::Valid
            );
            assert_eq!(
                verify_transaction_with_keys(&signed, &PqKeys::default()).unwrap(),
                SignatureCheck::Unresolved {
                    key_ids: vec![*alice.account_id().as_bytes()]
                }
            );
            // An entry holding another key: the ledger is not trusted.
            let liar =
                |_: &[u8; 20]| Some(PqPublicKeyEntry::uov(bob.verifying_key()[2..].to_vec()));
            assert_eq!(
                verify_transaction_with_keys(&signed, &liar).unwrap(),
                SignatureCheck::Invalid
            );
            // verify_transaction has no entries: an error naming the way.
            assert!(verify_transaction(&signed).is_err());
            // A changed field: invalid.
            let mut changed = signed.clone();
            changed["Sequence"] = json!(2);
            assert_eq!(
                verify_transaction_with_keys(&changed, &published).unwrap(),
                SignatureCheck::Invalid
            );

            // As a multi-signer (`Signers`, an entry of a signer list).
            let mut multi = tx.clone();
            multi["Account"] = json!("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
            multi["SigningPubKey"] = json!("");
            let signer = sign_for_multisigning(&multi, &alice.classic_address(), alice).unwrap();
            assert_eq!(
                signer.signing_pub_key,
                hex::encode_upper(alice.public_key())
            );
            multi["Signers"] = json!([{"Signer": signer}]);
            assert_eq!(
                verify_transaction_with_keys(&multi, &published).unwrap(),
                SignatureCheck::Valid
            );
        });
    }
    // Under xrplf/quantum's rules a type-1 entry is not a key the ledger can
    // hold: a lookup that answers one is not believed.
    let tx = json!({"TransactionType": "AccountSet", "Account": alice.classic_address(),
        "Fee": "10", "Sequence": 1});
    let signed = sign_transaction(&tx, alice).unwrap();
    let published = PqKeys::new([alice.verifying_key().to_vec()]);
    assert_eq!(
        verify_transaction_with_keys(&signed, &published).unwrap(),
        SignatureCheck::Invalid
    );
}

/// A key form is never a `SigningPubKey` (`temBAD_SIGNATURE`): the SDK
/// refuses to sign with one, and a transaction that carries one does not
/// verify.
#[test]
fn a_key_form_is_not_a_signing_key() {
    let (alice, _) = uov_keys();
    struct AsForm<'a>(&'a Keypair);
    impl SigningKey for AsForm<'_> {
        fn public_key(&self) -> &[u8] {
            self.0.verifying_key()
        }
        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            self.0.sign_signing_data(data)
        }
    }
    let tx = json!({"TransactionType": "AccountSet", "Account": alice.classic_address(),
        "Fee": "10", "Sequence": 1, "NetworkID": 24100});
    Definitions::alphanet().scope(|| {
        assert!(matches!(
            sign_transaction(&tx, &AsForm(alice)),
            Err(CoreError::SigningKeyFailed(_))
        ));
        let mut forged = sign_transaction(&tx, alice).unwrap();
        forged["SigningPubKey"] = json!(hex::encode_upper(alice.verifying_key()));
        assert!(!verify_transaction(&forged).unwrap());
    });
}

/// A `PQKeySet` on AlphaNet: a UOV key form, the fee of one drop per byte,
/// both proofs, and the preflight rules.
#[test]
fn alphanet_pq_key_set() {
    let (alice, bob) = uov_keys();
    Definitions::alphanet().scope(|| {
        let account = alice.classic_address();
        let mut tx = pq_key_set::publish_key(&account, alice.verifying_key()).unwrap();
        assert_eq!(tx["TransactionType"], "PQKeySet");
        assert_eq!(tx["PQPublicKey"].as_str().unwrap().len(), 2 * 46_593);
        let fee = xrpl_core::transaction::cost::transaction_fee_drops(&tx, 0, 10, 0).unwrap();
        assert_eq!(fee, 10 + 46_593);
        assert_eq!(pq_key_set::publication_fee_drops(25, 46_593), 46_593);
        tx["Fee"] = json!(fee.to_string());
        tx["Sequence"] = json!(4);
        tx["NetworkID"] = json!(24100);

        // Proof (a): the key signs the transaction that publishes it.
        let signed = pq_key_set::sign_with_published_key(&tx, alice).unwrap();
        assert_eq!(
            signed["SigningPubKey"],
            hex::encode_upper(alice.public_key())
        );
        pq_key_set::check_pq_key_set(&signed).unwrap();
        assert_eq!(
            verify_transaction_with_keys(&signed, &PqKeys::default()).unwrap(),
            SignatureCheck::Valid
        );
        assert!(verify_transaction(&signed).unwrap());
        let blob = xrpl_core::codec::encode_transaction_json(&signed).unwrap();
        assert_eq!(blob[..3], [0x12, 0x00, 0xF2]);
        // The same transaction but another key's reference: refused.
        assert!(pq_key_set::sign_with_published_key(&tx, bob).is_err());

        // Proof (b): a secp256k1 sender publishes bob's key with PQKeySignature.
        let sender =
            Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5").unwrap())
                .unwrap();
        let mut tx =
            pq_key_set::publish_key(&sender.classic_address(), bob.verifying_key()).unwrap();
        tx["Fee"] = json!("46603");
        tx["Sequence"] = json!(9);
        tx["NetworkID"] = json!(24100);
        tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
        let proven = pq_key_set::add_pq_key_signature(&tx, bob).unwrap();
        assert_eq!(proven["PQKeySignature"].as_str().unwrap().len(), 2 * 135);
        let data = pq_key_set::pq_key_signature_data(&proven).unwrap();
        assert_eq!(data[..4], *b"SMT\0");
        assert!(data.ends_with(sender.account_id().as_bytes()));
        assert!(pq_key_set::verify_pq_key_signature(&proven).unwrap());
        let signed = sign_transaction(&proven, &sender).unwrap();
        pq_key_set::check_pq_key_set(&signed).unwrap();
        assert!(verify_transaction(&signed).unwrap());
        let mut bad = signed.clone();
        bad["Sequence"] = json!(10); // after both keys signed
        assert!(!verify_transaction(&bad).unwrap());

        // Delete, by key id.
        let delete = pq_key_set::delete_key(&account, alice.account_id().as_bytes()).unwrap();
        assert_eq!(
            delete["PQKeyID"],
            hex::encode_upper(alice.account_id().as_bytes())
        );
        pq_key_set::check_pq_key_set(&delete).unwrap();

        // Preflight: an ML-DSA-44 key form is not a key AlphaNet publishes.
        let dilithium = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::Dilithium)).unwrap();
        assert!(pq_key_set::publish_key(&account, dilithium.public_key()).is_err());
        let mut wrong = tx.clone();
        wrong["PQPublicKey"] = json!(hex::encode_upper(
            pq_key::key_form(dilithium.public_key()).unwrap()
        ));
        assert!(pq_key_set::check_pq_key_set(&wrong).is_err());
        let mut short = proven.clone();
        short["PQKeySignature"] = json!("AB".repeat(134));
        assert!(pq_key_set::check_pq_key_set(&short).is_err());
    });
    // The develop profile publishes ML-DSA-44 keys only: a UOV key is refused.
    assert!(pq_key_set::publish_key(&alice.classic_address(), alice.verifying_key()).is_err());
}

/// The same under `xrplf/uov`: `PublicKeySet` with `KeyForm`, `KeyID` and
/// `KeySignature`, the fee ⌊base × len / 10⌋.
#[test]
fn uov_develop_public_key_set() {
    let (alice, bob) = uov_keys();
    Definitions::uov_develop().scope(|| {
        let mut tx =
            pq_key_set::publish_key(&alice.classic_address(), alice.verifying_key()).unwrap();
        assert_eq!(tx["TransactionType"], "PublicKeySet");
        assert!(tx.get("KeyForm").is_some());
        assert_eq!(
            xrpl_core::transaction::cost::transaction_fee_drops(&tx, 0, 12, 0).unwrap(),
            12 + 55_911
        );
        tx["Fee"] = json!("46603");
        tx["Sequence"] = json!(1);
        let signed = pq_key_set::sign_with_published_key(&tx, alice).unwrap();
        pq_key_set::check_pq_key_set(&signed).unwrap();
        assert!(verify_transaction(&signed).unwrap());
        let blob = xrpl_core::codec::encode_transaction_json(&signed).unwrap();
        assert_eq!(blob[..3], [0x12, 0x00, 0x60]);
        assert!(hex::encode_upper(&blob).contains("7034F18540F001"));

        let sender =
            Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5").unwrap())
                .unwrap();
        let mut tx =
            pq_key_set::publish_key(&sender.classic_address(), bob.verifying_key()).unwrap();
        tx["Fee"] = json!("46603");
        tx["Sequence"] = json!(9);
        tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
        let proven = pq_key_set::add_pq_key_signature(&tx, bob).unwrap();
        assert!(proven.get("KeySignature").is_some());
        let signed = sign_transaction(&proven, &sender).unwrap();
        assert!(verify_transaction(&signed).unwrap());
        let delete = pq_key_set::delete_key(&sender.classic_address(), &[7; 20]).unwrap();
        assert_eq!(delete["KeyID"], "07".repeat(20));
        assert_eq!(delete["TransactionType"], "PublicKeySet");
    });
}

/// Ledger keys: AlphaNet's spaces `'8'` and `'&'`; the develop ones `'k'`
/// and `'M'`. A UOV key's entry is keyed by the key id of its key form, and
/// its manifest copies by its validator reference.
#[test]
fn ledger_keys_by_profile() {
    let (alice, _) = uov_keys();
    let id = *alice.account_id().as_bytes();
    let index = |space: u8, part: &[u8]| {
        let mut data = vec![0, space];
        data.extend_from_slice(part);
        sha512_half(&data)
    };
    assert_eq!(
        Definitions::alphanet()
            .scope(|| keylet::pq_public_key(&id))
            .0,
        index(b'8', &id)
    );
    assert_eq!(
        Definitions::uov_develop()
            .scope(|| keylet::pq_public_key(&id))
            .0,
        index(b'k', &id)
    );
    assert_eq!(keylet::pq_public_key(&id).0, index(b'k', &id));
    let reference = pq_key::validator_reference(alice.verifying_key()).unwrap();
    assert_eq!(
        Definitions::alphanet()
            .scope(|| keylet::manifest(&reference))
            .0,
        index(b'&', &reference)
    );
    assert_eq!(
        keylet::manifest_in(Profile::UovDevelop, &reference).0,
        index(b'M', &reference)
    );
}

/// Validator manifests with UOV keys (`rippled-onchain-manifests-spec.md`
/// C4): the sizes, both signatures, the account a `SetManifest` names, the
/// canonical fee, and the `Manifest` entries of both layouts.
#[test]
fn uov_manifests() {
    let (master, signing) = uov_keys();
    let bytes = manifest::sign_manifest(master, signing, 1, None).unwrap();
    assert_eq!(bytes.len(), 93_474);
    assert!(bytes.len() <= manifest::MAX_MANIFEST_LEN);
    assert!(manifest::verify_manifest(&bytes).unwrap());
    let json = manifest::decode_manifest(&bytes).unwrap();
    assert_eq!(json["PublicKey"], hex::encode_upper(master.verifying_key()));
    assert_eq!(
        json["SigningPubKey"],
        hex::encode_upper(signing.verifying_key())
    );
    assert_eq!(json["Signature"].as_str().unwrap().len(), 2 * 135);
    // The master is named by its validator reference; that reference's
    // account pays, and it is the validator's NodeID.
    let reference = pq_key::validator_reference(master.verifying_key()).unwrap();
    assert_eq!(
        manifest::manifest_key_name(master.verifying_key()),
        reference
    );
    assert_eq!(
        *manifest::set_manifest_account(&bytes).unwrap().as_bytes(),
        public_key_to_account_id(&reference)
    );
    assert_eq!(
        manifest::set_manifest_fee_drops(10, bytes.len()),
        Some(9_348_400)
    );
    // A tampered signature, either one: refused.
    let mut tampered = bytes.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    assert!(!manifest::verify_manifest(&tampered).unwrap());

    // A classical master names a UOV signing key: Ed25519 46,841 bytes,
    // secp256k1 46,847 to 46,849 (its DER signature is 70 to 72 bytes).
    let ed = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Ed25519)).unwrap();
    let ed_bytes = manifest::sign_manifest(&ed, signing, 2, None).unwrap();
    assert_eq!(ed_bytes.len(), 46_841);
    assert!(manifest::verify_manifest(&ed_bytes).unwrap());
    assert_eq!(
        manifest::set_manifest_account(&ed_bytes).unwrap(),
        ed.account_id()
    );
    let secp =
        Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5").unwrap()).unwrap();
    let secp_bytes = manifest::sign_manifest(&secp, signing, 3, None).unwrap();
    assert!(
        (46_847..=46_849).contains(&secp_bytes.len()),
        "{}",
        secp_bytes.len()
    );
    assert!(manifest::verify_manifest(&secp_bytes).unwrap());
    // A UOV master needs a UOV signing key.
    assert!(manifest::sign_manifest(master, &ed, 4, None).is_err());
    // A revocation by a UOV master.
    let revoked = manifest::revoke_master_key(master).unwrap();
    assert!(manifest::verify_manifest(&revoked).unwrap());

    // AlphaNet's Manifest entry: the key forms in PublicKey and SigningPubKey.
    let mut alphanet_entry = json.clone();
    alphanet_entry["LedgerEntryType"] = json!("Manifest");
    alphanet_entry["Account"] = json!(manifest::set_manifest_account(&bytes).unwrap().to_address());
    alphanet_entry["Flags"] = json!(0);
    alphanet_entry["ManifestID"] = json!("AB".repeat(32));
    alphanet_entry["PreviousTxnID"] = json!("CD".repeat(32));
    alphanet_entry["PreviousTxnLgrSeq"] = json!(7);
    assert_eq!(
        manifest::manifest_from_entry(&alphanet_entry).unwrap(),
        bytes
    );
    // Typed: AlphaNet's layout reads as a `Manifest` entry and rebuilds it.
    let typed = xrpl_core::types::LedgerObject::from_value(alphanet_entry.clone()).unwrap();
    let xrpl_core::types::LedgerObject::Manifest(typed) = typed else {
        panic!("not typed")
    };
    assert_eq!(typed.manifest_bytes().unwrap(), bytes);
    assert!(typed.owner_node.is_none() && typed.master_key_form.is_none());
    let alphanet = Definitions::alphanet();
    let stored = alphanet.encode(&alphanet_entry).unwrap();
    assert_eq!(stored[..3], [0x11, 0x02, 0x1A]);
    assert_eq!(alphanet.decode(&stored).unwrap(), alphanet_entry);
    // xrplf/uov's: the references there, the forms in MasterKeyForm and
    // SigningKeyForm.
    let mut uov_entry = alphanet_entry.clone();
    uov_entry["PublicKey"] = json!(hex::encode_upper(reference));
    uov_entry["SigningPubKey"] = json!(hex::encode_upper(
        pq_key::validator_reference(signing.verifying_key()).unwrap()
    ));
    uov_entry["MasterKeyForm"] = json!(hex::encode_upper(master.verifying_key()));
    uov_entry["SigningKeyForm"] = json!(hex::encode_upper(signing.verifying_key()));
    uov_entry["OwnerNode"] = json!("0000000000000000");
    assert_eq!(manifest::manifest_from_entry(&uov_entry).unwrap(), bytes);
    // Typed: xrplf/uov's layout too.
    let typed = xrpl_core::types::LedgerObject::from_value(uov_entry.clone()).unwrap();
    let xrpl_core::types::LedgerObject::Manifest(typed) = typed else {
        panic!("not typed")
    };
    assert_eq!(typed.manifest_bytes().unwrap(), bytes);
    assert_eq!(typed.public_key, hex::encode_upper(reference));
    assert_eq!(
        xrpl_core::types::LedgerObject::Manifest(typed)
            .to_value()
            .unwrap(),
        uov_entry
    );
    let uov_dev = Definitions::uov_develop();
    let stored = uov_dev.encode(&uov_entry).unwrap();
    assert_eq!(uov_dev.decode(&stored).unwrap(), uov_entry);
    assert!(hex::encode_upper(&stored).contains("7036F18540F001")); // MasterKeyForm, Blob 54
}

/// The amendment and the type bytes.
#[test]
fn constants() {
    assert_eq!(
        xrpl_core::hashes::amendment_id(pq_key::QUANTUM_UOV).to_string(),
        "B397C96A6B1C48824278F0D850D0A8C28CFDCFB0C6CB1225E29B2853674D542C"
    );
    assert_eq!((pq_key::UOV_IP, pq_key::ML_DSA_44), (1, 2));
    assert_eq!(pq_key::UOV_KEY_FORM_LEN, 46_593);
    assert_eq!(Profile::AlphaNet.key_amendment(), pq_key::QUANTUM_UOV);
    assert_eq!(Profile::Quantum.key_amendment(), pq_key::QUANTUM);
}
