//! SHRINCS stateful signing (`shrincs::StatefulSigner`), with counters in
//! memory: every leaf of an account key once, then the stateless fallback;
//! `xrpld`'s stateful vector signed again byte for byte; every signing path
//! of the crate; the signer's own refusals; threads sharing one signer.
//! The counter in a file is `shrincs_leaf_file.rs`.

#![cfg(feature = "shrincs")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use xrpl_core::crypto::shrincs::{
    self, stateful_counter, LeafCounter, Role, SignaturePath, StatefulSigner,
};
use xrpl_core::crypto::{
    sha512_half, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
    verify_payment_channel_claim, verify_signing_data, verify_transaction, KeyType, Keypair, Seed,
    SigningKey,
};
use xrpl_core::manifest;
use xrpl_core::transaction::batch;
use xrpl_core::CoreError;

const ACCOUNT_TREE: [u8; 2] = [0x00, 0x1F];

fn keys(seed: [u8; 16]) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Shrincs)).unwrap()
}

/// A counter in memory that keeps every value it reserved.
struct Memory {
    key: Vec<u8>,
    next: Mutex<u64>,
}

impl Memory {
    fn at(keys: &Keypair, next: u64) -> Self {
        Self {
            key: keys.public_key().to_vec(),
            next: Mutex::new(next),
        }
    }
}

impl LeafCounter for Memory {
    fn public_key(&self) -> &[u8] {
        &self.key
    }

    fn reserve(&self, budget: u64) -> Result<Option<u64>, CoreError> {
        let mut next = self.next.lock().unwrap();
        if *next >= budget {
            return Ok(None);
        }
        *next += 1;
        Ok(Some(*next - 1))
    }

    fn next(&self) -> Result<u64, CoreError> {
        Ok(*self.next.lock().unwrap())
    }
}

/// A counter that answers from a script: to make it misbehave.
struct Scripted {
    key: Vec<u8>,
    answers: Mutex<Vec<Result<Option<u64>, String>>>,
}

impl Scripted {
    fn new(keys: &Keypair, answers: Vec<Result<Option<u64>, String>>) -> Self {
        Self {
            key: keys.public_key().to_vec(),
            answers: Mutex::new(answers.into_iter().rev().collect()),
        }
    }
}

impl LeafCounter for Scripted {
    fn public_key(&self) -> &[u8] {
        &self.key
    }

    fn reserve(&self, _budget: u64) -> Result<Option<u64>, CoreError> {
        self.answers
            .lock()
            .unwrap()
            .pop()
            .unwrap()
            .map_err(CoreError::SigningFailed)
    }

    fn next(&self) -> Result<u64, CoreError> {
        Ok(0)
    }
}

/// The size of an account key's stateful signature at `counter`.
fn size_at(counter: u64) -> usize {
    let depth = if counter < 31 { counter + 1 } else { 31 };
    let index_bytes = usize::try_from(depth.div_ceil(8)).unwrap();
    1 + 16 + index_bytes + 2 + 512 + 16 * usize::try_from(depth).unwrap()
}

/// The leaf of an account key's counter (the draft's
/// `shrincs_sf_leaf_select` for an unbalanced tree of depth 31).
fn leaf_at(counter: u64) -> SignaturePath {
    if counter < 31 {
        SignaturePath::Stateful {
            leaf_height: u8::try_from(254 - counter).unwrap(),
            leaf_index: 1,
        }
    } else {
        SignaturePath::Stateful {
            leaf_height: 224,
            leaf_index: 0,
        }
    }
}

/// All 32 leaves of an account key, each once, each the size the draft's
/// size law gives (548 up to 1,031 bytes), each verifying as `xrpld` checks
/// it; then the stateless fallback, the very signature the key pair makes.
#[test]
fn every_leaf_once_then_the_stateless_fallback() {
    let keys = keys([21; 16]);
    let signer = StatefulSigner::new(keys.clone(), Memory::at(&keys, 0)).unwrap();
    assert_eq!(signer.budget(), 32);
    assert_eq!(signer.remaining().unwrap(), 32);
    let mut leaves = BTreeSet::new();
    for counter in 0..32u64 {
        let data = format!("signing data {counter}");
        let signature = signer.sign_message(data.as_bytes()).unwrap();
        assert_eq!(signature.len(), size_at(counter), "counter {counter}");
        assert_eq!(shrincs::signature_path(&signature), Some(leaf_at(counter)));
        assert_eq!(stateful_counter(ACCOUNT_TREE, &signature), Some(counter));
        assert!(shrincs::verify(keys.public_key(), data.as_bytes(), &signature).unwrap());
        assert!(verify_signing_data(keys.public_key(), data.as_bytes(), &signature).unwrap());
        assert!(!shrincs::verify(keys.public_key(), b"other data", &signature).unwrap());
        let Some(SignaturePath::Stateful {
            leaf_height,
            leaf_index,
        }) = shrincs::signature_path(&signature)
        else {
            panic!("counter {counter}: not stateful");
        };
        assert!(leaves.insert((leaf_height, leaf_index)));
    }
    assert_eq!(
        (size_at(0), size_at(1), size_at(30), size_at(31)),
        (548, 564, 1031, 1031)
    );
    assert_eq!(leaves.len(), 32);
    assert_eq!(signer.remaining().unwrap(), 0);
    for _ in 0..2 {
        let fallback = signer.sign_message(b"after the last leaf").unwrap();
        assert_eq!(fallback.len(), shrincs::STATELESS_SIGNATURE_LEN);
        assert_eq!(fallback, keys.sign_message(b"after the last leaf").unwrap());
        assert_eq!(stateful_counter(ACCOUNT_TREE, &fallback), None);
    }
    assert_eq!(signer.counter().next().unwrap(), 32);
}

/// `xrpld`'s stateful vector (`Shrincs.cpp:450-478`): the account key of
/// `snMwVWs2hZzfDUF3p2tHZ3EgmyhFs` at counter 0 over
/// SHA-512Half(`"SHRINCS stateful"`). The signer's first signature is those
/// 548 bytes exactly, as signing data and as a digest.
#[test]
fn xrplds_stateful_vector_signed_again() {
    let file: Value =
        serde_json::from_str(include_str!("vectors/shrincs_xrpld_xrpljs.json")).unwrap();
    let v = &file["xrpld"]["stateful"];
    assert_eq!(v["key"], "account");
    assert_eq!(v["counter"], 0);
    let expected = hex::decode(v["signature"].as_str().unwrap()).unwrap();
    let message = v["message"].as_str().unwrap().as_bytes();
    let seed = Seed::from_base58_with_type(
        file["xrpld"]["account"]["seed"].as_str().unwrap(),
        KeyType::Shrincs,
    )
    .unwrap();
    let keys = Keypair::from_seed(&seed).unwrap();
    assert_eq!(
        hex::encode_upper(keys.public_key()),
        file["xrpld"]["account"]["public_key"].as_str().unwrap()
    );
    let signer = StatefulSigner::new(keys.clone(), Memory::at(&keys, 0)).unwrap();
    assert_eq!(signer.sign_signing_data(message).unwrap(), expected);
    let again = StatefulSigner::new(keys.clone(), Memory::at(&keys, 0)).unwrap();
    assert_eq!(again.sign_digest(&sha512_half(message)).unwrap(), expected);
}

/// A transaction, a multi-signature, a `Batch` signature, a payment channel
/// claim and a manifest, each signed statefully through the functions every
/// key goes through, each taking the next leaf, each verifying.
#[test]
fn every_signing_path_takes_the_next_leaf() {
    let keys = keys([22; 16]);
    let me = keys.classic_address();
    let other = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    let signer = StatefulSigner::new(keys.clone(), Memory::at(&keys, 0)).unwrap();
    let counter_of =
        |hex_signature: &str| stateful_counter(ACCOUNT_TREE, &hex::decode(hex_signature).unwrap());

    let payment = json!({"TransactionType": "Payment", "Account": me, "Destination": other,
        "Amount": "1000000", "Fee": "12", "Sequence": 3, "Flags": 0});
    let signed = sign_transaction(&payment, &signer).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert_eq!(
        counter_of(signed["TxnSignature"].as_str().unwrap()),
        Some(0)
    );
    assert_eq!(signed["TxnSignature"].as_str().unwrap().len(), 2 * 548);
    // Not repeatable: the same transaction again takes the next leaf, so
    // another signature and another transaction ID.
    let again = sign_transaction(&payment, &signer).unwrap();
    assert!(verify_transaction(&again).unwrap());
    assert_eq!(counter_of(again["TxnSignature"].as_str().unwrap()), Some(1));
    assert_ne!(again["TxnSignature"], signed["TxnSignature"]);

    let account_set = json!({"TransactionType": "AccountSet", "Account": other,
        "Fee": "24", "Sequence": 1, "SigningPubKey": ""});
    let entry = sign_for_multisigning(&account_set, &me, &signer).unwrap();
    assert_eq!(counter_of(&entry.txn_signature), Some(2));
    let mut multisigned = account_set.clone();
    multisigned["Signers"] = json!([{"Signer": entry}]);
    assert!(verify_transaction(&multisigned).unwrap());

    let inner = |from: &str, to: &str, seq: u32| {
        json!({"RawTransaction": batch::inner_transaction(&json!({
            "TransactionType": "Payment", "Account": from, "Destination": to,
            "Amount": "1000", "Sequence": seq})).unwrap()})
    };
    let mut outer = json!({"TransactionType": "Batch", "Account": other,
        "Sequence": 10, "Flags": 0x0001_0000, "Fee": "100",
        "RawTransactions": [inner(other, &me, 11), inner(&me, other, 4)]});
    let batch_signer = batch::sign_batch_as(&outer, &me, &signer).unwrap();
    assert_eq!(
        counter_of(batch_signer.txn_signature.as_deref().unwrap()),
        Some(3)
    );
    batch::add_batch_signers(&mut outer, vec![batch_signer]).unwrap();
    assert!(batch::verify_batch_signers(&outer).unwrap());

    let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    let claim = sign_payment_channel_claim(channel, 1_000_000, &signer).unwrap();
    assert_eq!(counter_of(&claim), Some(4));
    let public_key = hex::encode_upper(keys.public_key());
    assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &public_key).unwrap());
    assert!(!verify_payment_channel_claim(channel, 1_000_001, &claim, &public_key).unwrap());
    assert_eq!(signer.counter().next().unwrap(), 5);

    // A validator's master key signs its manifest statefully, as AlphaNet's
    // masters do; the signing key (depth 0) statelessly.
    let seed = Seed::from_bytes([23; 16], KeyType::Shrincs);
    let master = shrincs::keypair(&seed, Role::ValidatorMaster).unwrap();
    let signing = shrincs::keypair(&seed, Role::ValidatorSigning).unwrap();
    let master_signer = StatefulSigner::new(master.clone(), Memory::at(&master, 0)).unwrap();
    let bytes = manifest::sign_manifest(&master_signer, &signing, 1, None).unwrap();
    assert!(manifest::verify_manifest(&bytes).unwrap());
    // 11,668 bytes with two stateless signatures; 548 in place of 5,777.
    assert_eq!(bytes.len(), 11_668 - 5_777 + 548);
    let fields = manifest::decode_manifest(&bytes).unwrap();
    assert_eq!(
        counter_of(fields["MasterSignature"].as_str().unwrap()),
        Some(0)
    );
}

/// What the signer refuses before it signs anything.
#[test]
fn the_signer_refuses() {
    let keys = keys([24; 16]);
    let not_shrincs = Keypair::from_seed(&Seed::from_bytes([24; 16], KeyType::Ed25519)).unwrap();
    assert!(StatefulSigner::new(not_shrincs.clone(), Memory::at(&not_shrincs, 0)).is_err());
    // A counter for another key.
    let other = self::keys([25; 16]);
    assert!(StatefulSigner::new(keys.clone(), Memory::at(&other, 0)).is_err());
    // A validator's signing key has no stateful leaf.
    let signing = shrincs::keypair(
        &Seed::from_bytes([24; 16], KeyType::Shrincs),
        Role::ValidatorSigning,
    )
    .unwrap();
    let err = StatefulSigner::new(signing.clone(), Memory::at(&signing, 0)).unwrap_err();
    assert!(err.to_string().contains("no stateful leaf"), "{err}");

    // A counter value past the key's leaves.
    let signer =
        StatefulSigner::new(keys.clone(), Scripted::new(&keys, vec![Ok(Some(32))])).unwrap();
    let err = signer.sign_message(b"m").unwrap_err();
    assert!(err.to_string().contains("32 leaves"), "{err}");
    // The same value twice: the second is refused, nothing signed.
    let signer = StatefulSigner::new(
        keys.clone(),
        Scripted::new(&keys, vec![Ok(Some(3)), Ok(Some(3)), Ok(Some(4))]),
    )
    .unwrap();
    assert_eq!(
        stateful_counter(ACCOUNT_TREE, &signer.sign_message(b"m").unwrap()),
        Some(3)
    );
    let err = signer.sign_message(b"m").unwrap_err();
    assert!(err.to_string().contains("a second time"), "{err}");
    assert_eq!(
        stateful_counter(ACCOUNT_TREE, &signer.sign_message(b"m").unwrap()),
        Some(4)
    );
    // A counter that fails: its error, and no signature.
    let signer = StatefulSigner::new(
        keys.clone(),
        Scripted::new(&keys, vec![Err("the disk is gone".into())]),
    )
    .unwrap();
    let err = signer.sign_message(b"m").unwrap_err();
    assert!(err.to_string().contains("the disk is gone"), "{err}");
    // The key pair, the budget and nothing secret in Debug.
    let shown = format!("{signer:?}");
    assert!(
        shown.contains(&hex::encode_upper(keys.public_key())),
        "{shown}"
    );
    assert!(
        !shown.contains(&hex::encode_upper(&keys.private_key()[..16])),
        "{shown}"
    );
}

/// Eight threads sharing one signer: 32 different leaves, then stateless.
#[test]
fn threads_share_one_signer() {
    let keys = keys([26; 16]);
    let signer = Arc::new(StatefulSigner::new(keys.clone(), Memory::at(&keys, 0)).unwrap());
    let handles: Vec<_> = (0..8)
        .map(|t| {
            let signer = Arc::clone(&signer);
            std::thread::spawn(move || {
                (0..5)
                    .map(|i| signer.sign_message(format!("{t}/{i}").as_bytes()).unwrap())
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let signatures: Vec<Vec<u8>> = handles
        .into_iter()
        .flat_map(|h| h.join().unwrap())
        .collect();
    let counters: Vec<u64> = signatures
        .iter()
        .filter_map(|s| stateful_counter(ACCOUNT_TREE, s))
        .collect();
    let distinct: BTreeSet<u64> = counters.iter().copied().collect();
    assert_eq!(counters.len(), 32);
    assert_eq!(distinct, (0..32).collect());
    assert_eq!(
        signatures
            .iter()
            .filter(|s| s.len() == shrincs::STATELESS_SIGNATURE_LEN)
            .count(),
        8
    );
}

/// `stateful_counter` reads back every counter of an account key, and
/// nothing from a tree the leaf is not of.
#[test]
fn stateful_counter_reads_the_leaf_back() {
    let keys = keys([27; 16]);
    let signer = StatefulSigner::new(keys.clone(), Memory::at(&keys, 29)).unwrap();
    for counter in 29..32 {
        let signature = signer.sign_message(b"m").unwrap();
        assert_eq!(stateful_counter(ACCOUNT_TREE, &signature), Some(counter));
        // Read as another tree's, it names no leaf of it (or another one).
        assert_ne!(stateful_counter([0x00, 0x05], &signature), Some(counter));
        assert_eq!(stateful_counter([0x00, 0x00], &signature), None);
        assert_eq!(stateful_counter([0x07, 0x1F], &signature), None);
    }
    for len in [0, 547, 4620, 5777] {
        assert_eq!(stateful_counter(ACCOUNT_TREE, &vec![0xFE; len]), None);
    }
}
