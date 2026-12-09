//! Post-quantum keys named by reference (the `pq` feature), against XRPLF's
//! `xrplf/quantum` branch of `xrpld` at `683bd971f0`.
//!
//! The first group ports `src/tests/libxrpl/protocol/PQPublicKey.cpp`, the
//! branch's own unit tests for the key form, the references, the key id and
//! `STTx::checkSign` with a key lookup: 13 of its 15 tests, with the same
//! keys (`generateSeed("alice")` and `generateSeed("bob")`: the first 16
//! bytes of SHA-512 of the passphrase, as dilithium seeds). Where theirs says
//! "Verified", "Deferred" or "error", this says `SignatureCheck::Valid`,
//! `Unresolved` or `Invalid`. The other two (`references_as_public_keys`,
//! `public_key_type_with_and_without_rules`) test the C++ `PublicKey` class
//! and `publicKeyType` with ledger rules, which the SDK does not have.
//!
//! The second group signs every signature object the SDK can make by
//! reference (single, multi, counterparty, sponsor, `Batch`) and checks each
//! with and without the key.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use xrpl_core::crypto::pq_key::{
    self, AccountReference, PqKeys, PqPublicKeyEntry, ACCOUNT_REFERENCE_LEN, KEY_FORM_LEN,
    VALIDATOR_REFERENCE_LEN,
};
use xrpl_core::crypto::{
    sha512_half, sign_for_multisigning, sign_transaction, sign_transaction_async,
    verify_transaction, verify_transaction_with_keys, KeyType, Keypair, Seed, SignatureCheck,
    SigningKey,
};
use xrpl_core::transaction::loan::{self, SigningRules};
use xrpl_core::transaction::{batch, pq_key_set, sponsor};
use xrpl_core::CoreError;

/// `generateSeed(passphrase)` as a dilithium key pair (`Seed.cpp`).
fn key(passphrase: &str) -> Keypair {
    let digest = Sha512::digest(passphrase.as_bytes());
    let mut seed = [0u8; 16];
    seed.copy_from_slice(&digest[..16]);
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Dilithium)).unwrap()
}

fn alice() -> Keypair {
    key("alice")
}

fn bob() -> Keypair {
    key("bob")
}

fn key_id(keys: &Keypair) -> [u8; 20] {
    pq_key::key_id(keys.public_key()).unwrap()
}

fn none() -> PqKeys {
    PqKeys::default()
}

/// `signedByReference` of the C++ tests: `tx` single-signed by `signer`
/// under the reference of `reference` (the two may differ, to test a
/// signature by the wrong key).
fn signed_by_reference(tx: Value, reference: &Keypair, signer: &Keypair) -> Value {
    struct Mixed<'a> {
        reference: [u8; ACCOUNT_REFERENCE_LEN],
        // The reference's own key, so the SDK's check of the pair passes and
        // a wrong signer reaches the verifier.
        verifying: &'a [u8],
        signer: &'a Keypair,
    }
    impl SigningKey for Mixed<'_> {
        fn public_key(&self) -> &[u8] {
            &self.reference
        }
        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            self.signer.sign_signing_data(data)
        }
        fn verifying_key(&self) -> &[u8] {
            self.verifying
        }
    }
    let mixed = Mixed {
        reference: pq_key::account_reference(&key_id(reference)),
        verifying: reference.public_key(),
        signer,
    };
    sign_transaction(&tx, &mixed).unwrap()
}

fn account_set(account: &[u8; 20]) -> Value {
    json!({"TransactionType": "AccountSet",
        "Account": xrpl_core::types::AccountId::from_bytes(*account).to_address(),
        "Sequence": 1, "Fee": "10"})
}

fn check(tx: &Value, keys: &dyn pq_key::PqKeyLookup) -> SignatureCheck {
    verify_transaction_with_keys(tx, keys).unwrap()
}

fn entry(key: &[u8], key_type: u8) -> PqPublicKeyEntry {
    PqPublicKeyEntry {
        key_type,
        key: key.to_vec(),
    }
}

// ---------------------------------------------------------------- PQPublicKey.cpp

#[test]
fn key_form_layout() {
    let alice = alice();
    let form = pq_key::key_form(alice.public_key()).unwrap();
    assert_eq!(form.len(), KEY_FORM_LEN);
    assert_eq!(form.len(), 1314);
    assert_eq!(form[..2], [0xF0, 0x02]);
    assert_eq!(pq_key::key_form_public_key(&form), Some(alice.public_key()));
}

#[test]
fn key_form_of_a_wrong_prefix_type_or_size() {
    let form = pq_key::key_form(alice().public_key()).unwrap();
    let mut wrong_prefix = form.clone();
    wrong_prefix[0] = 0xF1;
    let mut wrong_type = form.clone();
    wrong_type[1] = 0x01;
    let short = form[..form.len() - 1].to_vec();
    let mut long = form.clone();
    long.push(0);
    for bad in [wrong_prefix, wrong_type, short, long] {
        assert_eq!(pq_key::key_form_public_key(&bad), None);
    }
    // The raw key alone is not a key form.
    assert_eq!(pq_key::key_form_public_key(alice().public_key()), None);
}

#[test]
fn account_reference_layout() {
    let id = key_id(&alice());
    let reference = pq_key::account_reference(&id);
    assert_eq!(reference.len(), ACCOUNT_REFERENCE_LEN);
    assert_eq!(reference.len(), 21);
    assert_eq!(reference[0], 0xF1);
    assert_eq!(pq_key::account_reference_key_id(&reference), Some(id));
    // Serialized as a VL field, a reference with its 1-byte length is 1,292
    // bytes shorter than the raw key with its 2-byte length.
    assert_eq!((2 + 1312) - (1 + reference.len()), 1292);
    let mut wrong_prefix = reference;
    wrong_prefix[0] = 0xF2;
    let mut long = reference.to_vec();
    long.push(0);
    for bad in [&wrong_prefix[..], &reference[..20], &long] {
        assert_eq!(pq_key::account_reference_key_id(bad), None);
    }
}

#[test]
fn validator_reference_is_f2_and_sha512_half_of_the_key_form() {
    let alice = alice();
    let reference = pq_key::validator_reference(alice.public_key()).unwrap();
    assert_eq!(reference.len(), VALIDATOR_REFERENCE_LEN);
    assert_eq!(reference.len(), 33);
    assert_eq!(reference[0], 0xF2);
    let form = pq_key::key_form(alice.public_key()).unwrap();
    assert_eq!(reference[1..], sha512_half(&form));
    assert!(pq_key::is_validator_reference(&reference));
    assert_eq!(pq_key::account_reference_key_id(&reference), None);
    let mut wrong_prefix = reference;
    wrong_prefix[0] = 0xF1;
    assert!(!pq_key::is_validator_reference(&wrong_prefix));
}

#[test]
fn key_id_is_the_account_id_of_the_key() {
    let (alice, bob) = (alice(), bob());
    assert_eq!(key_id(&alice), *alice.account_id().as_bytes());
    assert_ne!(key_id(&alice), key_id(&bob));
}

#[test]
fn signing_key_account_id() {
    let alice = alice();
    let account = pq_key::account_reference(&key_id(&alice));
    let validator = pq_key::validator_reference(alice.public_key()).unwrap();
    let secp = Keypair::from_seed(&Seed::from_bytes([9; 16], KeyType::Secp256k1)).unwrap();
    assert_eq!(
        pq_key::signing_key_account_id(&account),
        Some(key_id(&alice))
    );
    assert_eq!(
        pq_key::signing_key_account_id(alice.public_key()),
        Some(key_id(&alice))
    );
    assert_eq!(pq_key::signing_key_account_id(&validator), None);
    assert_eq!(
        pq_key::signing_key_account_id(secp.public_key()),
        Some(*secp.account_id().as_bytes())
    );
    // A key form names no account.
    let form = pq_key::key_form(alice.public_key()).unwrap();
    assert_eq!(pq_key::signing_key_account_id(&form), None);
}

#[test]
fn sttx_reference_resolved_by_the_lookup() {
    let alice = alice();
    let tx = signed_by_reference(account_set(&key_id(&alice)), &alice, &alice);
    // With no lookup, or a lookup that has no entry, the signature is left
    // for a later check.
    assert_eq!(
        check(&tx, &none()),
        SignatureCheck::Unresolved {
            key_ids: vec![key_id(&alice)]
        }
    );
    let published = PqKeys::new([alice.public_key().to_vec()]);
    assert_eq!(check(&tx, &published), SignatureCheck::Valid);
}

#[test]
fn sttx_entry_that_the_key_id_does_not_name() {
    let (alice, bob) = (alice(), bob());
    let tx = signed_by_reference(account_set(&key_id(&alice)), &alice, &alice);
    // An entry of another type byte.
    let other_type = |_: &[u8; 20]| Some(entry(alice.public_key(), 0x01));
    assert_eq!(check(&tx, &other_type), SignatureCheck::Invalid);
    // An entry that holds another key.
    let other_key = |_: &[u8; 20]| Some(entry(bob.public_key(), 0x02));
    assert_eq!(check(&tx, &other_key), SignatureCheck::Invalid);
    // An entry whose key has the wrong size.
    let short = alice.public_key()[..1311].to_vec();
    let short_key = |_: &[u8; 20]| Some(entry(&short, 0x02));
    assert_eq!(check(&tx, &short_key), SignatureCheck::Invalid);
}

#[test]
fn sttx_signature_of_another_key() {
    let (alice, bob) = (alice(), bob());
    let tx = signed_by_reference(account_set(&key_id(&alice)), &alice, &bob);
    let published = PqKeys::new([alice.public_key().to_vec()]);
    assert_eq!(check(&tx, &published), SignatureCheck::Invalid);
}

#[test]
fn sttx_published_key_signs_its_own_pq_key_set() {
    let (alice, bob) = (alice(), bob());
    let mut tx = pq_key_set::publish_key(&alice.classic_address(), alice.public_key()).unwrap();
    tx["Sequence"] = json!(1);
    tx["Fee"] = json!("10");
    // Signed by the reference of the key that it publishes: no lookup is needed.
    let own = signed_by_reference(tx.clone(), &alice, &alice);
    assert_eq!(check(&own, &none()), SignatureCheck::Valid);
    assert!(verify_transaction(&own).unwrap());
    // The published key does not stand in for the reference of another key.
    let other = signed_by_reference(tx, &bob, &bob);
    assert_eq!(
        check(&other, &none()),
        SignatureCheck::Unresolved {
            key_ids: vec![key_id(&bob)]
        }
    );
}

#[test]
fn sttx_pq_key_signature() {
    let (alice, bob) = (alice(), bob());
    let sender = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::Secp256k1)).unwrap();
    let make = |signer: &Keypair| {
        let mut tx =
            pq_key_set::publish_key(&sender.classic_address(), alice.public_key()).unwrap();
        tx["Sequence"] = json!(1);
        tx["Fee"] = json!("10");
        tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
        // As the C++ test does: the PQKeySignature is made directly, so a
        // wrong key can sign it.
        let data = pq_key_set::pq_key_signature_data(&tx).unwrap();
        tx["PQKeySignature"] = json!(hex::encode_upper(signer.sign_signing_data(&data).unwrap()));
        sign_transaction(&tx, &sender).unwrap()
    };
    let good = make(&alice);
    assert_eq!(check(&good, &none()), SignatureCheck::Valid);
    assert!(verify_transaction(&good).unwrap());
    assert!(pq_key_set::verify_pq_key_signature(&good).unwrap());
    let bad = make(&bob);
    assert_eq!(check(&bad, &none()), SignatureCheck::Invalid);
    assert!(!verify_transaction(&bad).unwrap());
    // The SDK's own builder makes the good one.
    let mut tx = pq_key_set::publish_key(&sender.classic_address(), alice.public_key()).unwrap();
    tx["Sequence"] = json!(1);
    tx["Fee"] = json!("10");
    tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
    let built = sign_transaction(
        &pq_key_set::add_pq_key_signature(&tx, &alice).unwrap(),
        &sender,
    )
    .unwrap();
    pq_key_set::check_pq_key_set(&built).unwrap();
    assert_eq!(check(&built, &none()), SignatureCheck::Valid);
    // The builder refuses a key the transaction does not publish.
    assert!(pq_key_set::add_pq_key_signature(&tx, &bob).is_err());
}

#[test]
fn sttx_lists_its_references() {
    let (alice, bob) = (alice(), bob());
    // Alice signs by reference; Bob's reference signs the SponsorSignature.
    let mut tx = account_set(&key_id(&alice));
    tx["Sponsor"] = json!(bob.classic_address());
    tx["SigningPubKey"] = json!(hex::encode_upper(pq_key::account_reference(&key_id(
        &alice
    ))));
    let cosigned = sponsor::sign_as_sponsor(
        &tx,
        &AccountReference::new(bob.clone()).unwrap(),
        SigningRules::Current,
    )
    .unwrap();
    let signed =
        sign_transaction(&cosigned, &AccountReference::new(alice.clone()).unwrap()).unwrap();
    assert_eq!(
        check(&signed, &none()),
        SignatureCheck::Unresolved {
            key_ids: vec![key_id(&alice), key_id(&bob)]
        }
    );
    let both = PqKeys::new([alice.public_key().to_vec(), bob.public_key().to_vec()]);
    assert_eq!(check(&signed, &both), SignatureCheck::Valid);
}

#[test]
fn published_key_of_a_malformed_or_deleting_pq_key_set() {
    let alice = alice();
    let account = alice.classic_address();
    // A delete, and another transaction type, publish no key: a reference to
    // alice's key in them is looked up.
    let mut delete = pq_key_set::delete_key(&account, &key_id(&alice)).unwrap();
    delete["Sequence"] = json!(1);
    delete["Fee"] = json!("10");
    let signed = sign_transaction(&delete, &AccountReference::new(alice.clone()).unwrap()).unwrap();
    assert!(matches!(
        check(&signed, &none()),
        SignatureCheck::Unresolved { .. }
    ));
    // A malformed key form (UOV's type byte) publishes no key.
    let mut malformed = pq_key_set::publish_key(&account, alice.public_key()).unwrap();
    let form = malformed["PQPublicKey"]
        .as_str()
        .unwrap()
        .replacen("F002", "F001", 1);
    malformed["PQPublicKey"] = json!(form);
    malformed["Sequence"] = json!(1);
    malformed["Fee"] = json!("10");
    let signed =
        sign_transaction(&malformed, &AccountReference::new(alice.clone()).unwrap()).unwrap();
    assert!(matches!(
        check(&signed, &none()),
        SignatureCheck::Unresolved { .. }
    ));
    assert!(pq_key_set::check_pq_key_set(&signed).is_err());
}

// ---------------------------------------------------------------- every signature object

#[test]
fn a_reference_without_keys_is_an_error_not_a_verdict() {
    let alice = alice();
    let signed = sign_transaction(
        &account_set(&key_id(&alice)),
        &AccountReference::new(alice.clone()).unwrap(),
    )
    .unwrap();
    let err = verify_transaction(&signed).unwrap_err().to_string();
    assert!(err.contains("verify_transaction_with_keys"), "{err}");
    // A changed transaction is false, not an error: the signature fails first.
    let mut changed = signed.clone();
    changed["Fee"] = json!("11");
    let published = PqKeys::new([alice.public_key().to_vec()]);
    assert_eq!(check(&changed, &published), SignatureCheck::Invalid);
}

#[test]
fn multi_signers_by_reference() {
    let (alice, bob) = (alice(), bob());
    let tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Fee": "30", "Sequence": 1, "SigningPubKey": ""});
    let mut entries = [
        sign_for_multisigning(
            &tx,
            &alice.classic_address(),
            &AccountReference::new(alice.clone()).unwrap(),
        )
        .unwrap(),
        // Bob signs with his full key: both forms mix.
        sign_for_multisigning(&tx, &bob.classic_address(), &bob).unwrap(),
    ];
    entries.sort_by_key(|e| xrpl_core::address::decode_account_id(&e.account).unwrap());
    let mut multi = tx.clone();
    multi["Signers"] = json!(entries
        .iter()
        .map(|e| json!({"Signer": e}))
        .collect::<Vec<_>>());
    assert_eq!(
        check(&multi, &none()),
        SignatureCheck::Unresolved {
            key_ids: vec![key_id(&alice)]
        }
    );
    let published = PqKeys::new([alice.public_key().to_vec()]);
    assert_eq!(check(&multi, &published), SignatureCheck::Valid);
    // A blob carries the 21-byte reference through the codec.
    let blob = xrpl_core::codec::encode_transaction_json(&multi).unwrap();
    let back = xrpl_core::codec::decode_transaction_binary(&blob).unwrap();
    assert_eq!(check(&back, &published), SignatureCheck::Valid);
}

#[test]
fn a_counterparty_by_reference() {
    let (alice, bob) = (alice(), bob());
    let tx = json!({"TransactionType": "LoanSet", "Account": alice.classic_address(),
        "LoanBrokerID": "92230C14371FE613C3080DE0C78FDC76EF39078722D592DBFF89E6B59115F3B6",
        "PrincipalRequested": "1000000", "Sequence": 7, "Fee": "20",
        "SigningPubKey": hex::encode_upper(alice.public_key())});
    let approved = loan::sign_as_counterparty(
        &tx,
        &AccountReference::new(bob.clone()).unwrap(),
        SigningRules::Current,
    )
    .unwrap();
    let signed = sign_transaction(&approved, &alice).unwrap();
    assert!(loan::verify_counterparty_signature(&signed, SigningRules::Current).is_err());
    assert_eq!(
        check(&signed, &none()),
        SignatureCheck::Unresolved {
            key_ids: vec![key_id(&bob)]
        }
    );
    let published = PqKeys::new([bob.public_key().to_vec()]);
    assert_eq!(check(&signed, &published), SignatureCheck::Valid);
}

#[test]
fn a_sponsor_by_reference() {
    let (alice, bob) = (alice(), bob());
    let tx = json!({"TransactionType": "AccountSet", "Account": alice.classic_address(),
        "Sponsor": bob.classic_address(), "Fee": "10", "Sequence": 2,
        "SigningPubKey": hex::encode_upper(alice.public_key())});
    let cosigned = sponsor::sign_as_sponsor(
        &tx,
        &AccountReference::new(bob.clone()).unwrap(),
        SigningRules::Current,
    )
    .unwrap();
    assert_eq!(
        cosigned["SponsorSignature"]["SigningPubKey"]
            .as_str()
            .map(str::len),
        Some(42)
    );
    let signed = sign_transaction(&cosigned, &alice).unwrap();
    let published = PqKeys::new([bob.public_key().to_vec()]);
    assert_eq!(check(&signed, &published), SignatureCheck::Valid);
    // verify_transaction leaves SponsorSignature out, as before.
    assert!(verify_transaction(&signed).unwrap());
    // A sponsor signature under the other rules does not verify.
    let old_rules = sponsor::sign_as_sponsor(
        &tx,
        &AccountReference::new(bob.clone()).unwrap(),
        SigningRules::BeforeFixCleanup3_4_0,
    )
    .unwrap();
    let signed = sign_transaction(&old_rules, &alice).unwrap();
    assert_eq!(check(&signed, &published), SignatureCheck::Invalid);
}

#[test]
fn a_batch_signer_by_reference() {
    let (alice, bob) = (alice(), bob());
    let (a, b) = (alice.classic_address(), bob.classic_address());
    let mut tx = json!({
        "TransactionType": "Batch", "Account": a, "Sequence": 10,
        "Flags": 0x0001_0000, "Fee": batch::batch_fee(10, 2, 1).to_string(),
        "RawTransactions": [
            {"RawTransaction": batch::inner_transaction(&json!({"TransactionType": "Payment",
                "Account": a, "Destination": b, "Amount": "5000000", "Sequence": 11})).unwrap()},
            {"RawTransaction": batch::inner_transaction(&json!({"TransactionType": "Payment",
                "Account": b, "Destination": a, "Amount": "1000000", "Sequence": 3})).unwrap()},
        ],
    });
    // Bob's BatchSigner by reference: its account is the reference's key id.
    let signer = batch::sign_batch(&tx, &AccountReference::new(bob.clone()).unwrap()).unwrap();
    assert_eq!(signer.account, b);
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    let signed = sign_transaction(&tx, &alice).unwrap();
    assert!(batch::verify_batch_signers(&signed).is_err());
    assert_eq!(
        check(&signed, &none()),
        SignatureCheck::Unresolved {
            key_ids: vec![key_id(&bob)]
        }
    );
    let published = PqKeys::new([bob.public_key().to_vec()]);
    assert_eq!(check(&signed, &published), SignatureCheck::Valid);
}

#[test]
fn async_signing_by_reference_is_checked_with_the_key() {
    fn block_on<F: core::future::Future>(f: F) -> F::Output {
        use core::task::{Context, Poll, Waker};
        let mut f = core::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return v;
            }
        }
    }
    let alice = alice();
    let tx = account_set(&key_id(&alice));
    let by_reference = AccountReference::new(alice.clone()).unwrap();
    let signed = block_on(sign_transaction_async(&tx, &by_reference)).unwrap();
    let published = PqKeys::new([alice.public_key().to_vec()]);
    assert_eq!(check(&signed, &published), SignatureCheck::Valid);

    /// A key whose reference names another key than the one it verifies with.
    struct Mismatched(Keypair, [u8; ACCOUNT_REFERENCE_LEN]);
    impl SigningKey for Mismatched {
        fn public_key(&self) -> &[u8] {
            &self.1
        }
        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            self.0.sign_signing_data(data)
        }
        fn verifying_key(&self) -> &[u8] {
            self.0.public_key()
        }
    }
    let wrong = Mismatched(alice.clone(), pq_key::account_reference(&key_id(&bob())));
    assert!(matches!(
        sign_transaction(&tx, &wrong),
        Err(CoreError::SigningKeyFailed(_))
    ));
    assert!(matches!(
        block_on(sign_transaction_async(&tx, &wrong)),
        Err(CoreError::SigningKeyFailed(_))
    ));
}

/// The key form and the validator reference are not signing keys
/// (`STTx.cpp:451-453`, `PQPublicKey.h:136-147`): the SDK refuses to sign
/// with either as its public key.
#[test]
fn a_key_form_or_validator_reference_does_not_sign() {
    struct As(Vec<u8>, Keypair);
    impl SigningKey for As {
        fn public_key(&self) -> &[u8] {
            &self.0
        }
        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            self.1.sign_signing_data(data)
        }
    }
    let alice = alice();
    let tx = account_set(&key_id(&alice));
    for bytes in [
        pq_key::key_form(alice.public_key()).unwrap(),
        pq_key::validator_reference(alice.public_key())
            .unwrap()
            .to_vec(),
    ] {
        assert!(matches!(
            sign_transaction(&tx, &As(bytes, alice.clone())),
            Err(CoreError::SigningKeyFailed(_))
        ));
    }
}

/// A validator manifest with an ML-DSA-44 master key and an ML-DSA-44
/// signing key holds both full keys (never a reference) and is 7,482 bytes
/// without `Domain` or `Version`: `Sequence` 5, `PublicKey` and
/// `SigningPubKey` 1 + 2 + 1312 each, `Signature` 1 + 2 + 2420,
/// `MasterSignature` 2 + 2 + 2420. A `SetManifest` for it costs
/// base × (100 + 10 × 7482) (`SetManifest.cpp:159-189`).
#[test]
fn an_ml_dsa_44_manifest() {
    use xrpl_core::manifest;
    let (master, signing) = (alice(), bob());
    let bytes = manifest::sign_manifest(&master, &signing, 1, None).unwrap();
    assert_eq!(bytes.len(), 7482);
    assert!(manifest::verify_manifest(&bytes).unwrap());
    let json = manifest::decode_manifest(&bytes).unwrap();
    assert_eq!(json["PublicKey"], hex::encode_upper(master.public_key()));
    assert_eq!(
        json["SigningPubKey"],
        hex::encode_upper(signing.public_key())
    );
    // Each signature byte matters, and a reference is never a manifest key.
    for at in [10, 3000, 7000] {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        assert!(
            !manifest::verify_manifest(&changed).unwrap_or(false),
            "byte {at}"
        );
    }
    assert!(manifest::sign_manifest(
        &AccountReference::new(master.clone()).unwrap(),
        &signing,
        1,
        None
    )
    .is_err());
    assert!(manifest::sign_manifest(&master, &master, 1, None).is_err());
    let revoked = manifest::revoke_master_key(&master).unwrap();
    assert!(manifest::verify_manifest(&revoked).unwrap());
}
