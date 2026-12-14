//! SHRINCS (`"shrincs"`) keys, key tokens and signatures (the `shrincs`
//! feature), as XRPLF's AlphaNet build defines them (`alphanet`
//! @`a867de5e6`, `xrplf/alphanet-shrincs` @`c9e7eeeb5e`):
//!
//! - the key type `"shrincs"`, a family seed (`0x21`), the role tags and
//!   structures, and the account ID of all 49 bytes, `F7` included;
//! - a key is told by its length and first byte (49 bytes, `F7`;
//!   `PublicKey.cpp:311-312`), and is never read as secp256k1;
//! - the stateless path only, deterministic, over SHA-512Half of the
//!   signing data on every surface (single, multi, `Batch`, payment channel
//!   claim, manifest); a signature is exactly 5,777 bytes.
//!
//! The draft's, `xrpld`'s and xrpl.js's vectors are in `shrincs_vectors.rs`,
//! AlphaNet's live validator list in `shrincs_alphanet_vl.rs`.

#![cfg(feature = "shrincs")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::json;
use xrpl_core::address::decode_seed;
use xrpl_core::codec::{
    decode_transaction_binary, encode_for_multisigning, encode_for_signing,
    encode_transaction_json, encode_vl,
};
use xrpl_core::crypto::pq_key;
use xrpl_core::crypto::shrincs::{self, Role};
use xrpl_core::crypto::{
    sha512_half, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
    verify_payment_channel_claim, verify_signing_data, verify_transaction, KeyType, Keypair, Seed,
    SigningKey,
};
use xrpl_core::hashes::{amendment_id, transaction_id};
use xrpl_core::manifest;
use xrpl_core::transaction::batch;
use xrpl_core::CoreError;

fn keys(seed: [u8; 16]) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Shrincs)).unwrap()
}

fn payment(keys: &Keypair) -> serde_json::Value {
    json!({
        "TransactionType": "Payment",
        "Account": keys.classic_address(),
        "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Amount": "1000000", "Fee": "12", "Sequence": 3, "Flags": 0,
    })
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn key_type_shrincs_reads_and_writes_as_xrpld_does() {
    assert_eq!("shrincs".parse::<KeyType>().unwrap(), KeyType::Shrincs);
    assert_eq!("SHRINCS".parse::<KeyType>().unwrap(), KeyType::Shrincs);
    assert_eq!(KeyType::Shrincs.to_string(), "shrincs");
    assert_eq!(
        serde_json::to_value(KeyType::Shrincs).unwrap(),
        json!("shrincs")
    );
    assert_eq!(
        serde_json::from_value::<KeyType>(json!("shrincs")).unwrap(),
        KeyType::Shrincs
    );
    let err = "shrincs-128".parse::<KeyType>().unwrap_err().to_string();
    assert!(err.contains("\"shrincs\""), "{err}");
}

/// The amendment that gates SHRINCS keys: SHA-512Half of its name.
#[test]
fn the_amendment_is_quantum_shrincs() {
    assert_eq!(
        amendment_id(shrincs::QUANTUM_SHRINCS).to_string(),
        "D95A1651167EC3C34C8B603B850C710B85EAA88FEF207D8405097064FE760B89"
    );
}

/// A shrincs seed is an ordinary family seed; the type is given with it.
#[test]
fn a_shrincs_seed_is_a_family_seed() {
    let text = "snMwVWs2hZzfDUF3p2tHZ3EgmyhFs";
    let seed = Seed::from_base58_with_type(text, KeyType::Shrincs).unwrap();
    assert_eq!(seed.key_type(), KeyType::Shrincs);
    assert_eq!(seed.to_base58().as_str(), text);
    assert_eq!(decode_seed(text).unwrap().1, KeyType::Secp256k1);
    assert!(matches!(
        Seed::from_base58_with_type("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r", KeyType::Shrincs),
        Err(CoreError::InvalidSeed(_))
    ));
    let generated = Seed::generate_with_type(KeyType::Shrincs);
    let written = generated.to_base58();
    assert!(written.starts_with('s') && !written.starts_with("sEd"));
    let again = Seed::from_base58_with_type(&written, KeyType::Shrincs).unwrap();
    assert_eq!(
        again.derive_keypair().unwrap().public_key(),
        generated.derive_keypair().unwrap().public_key()
    );
    let shrincs = Keypair::from_seed(&seed).unwrap();
    for other in [KeyType::Secp256k1, KeyType::Ed25519, KeyType::Dilithium] {
        let keys = Keypair::from_seed(&Seed::from_bytes(*seed.as_bytes(), other)).unwrap();
        assert_ne!(keys.classic_address(), shrincs.classic_address());
    }
    // shrincs::keypair takes only a shrincs seed.
    let secp = Seed::from_bytes(*seed.as_bytes(), KeyType::Secp256k1);
    assert!(matches!(
        shrincs::keypair(&secp, Role::Account),
        Err(CoreError::InvalidSeed(_))
    ));
}

/// The account ID hashes all 49 bytes, the `F7` included; the key is told
/// by its length and first byte everywhere a key is read.
#[test]
fn a_key_is_49_bytes_starting_f7() {
    let keys = keys([1; 16]);
    let public_key = keys.public_key();
    assert_eq!(public_key.len(), shrincs::PUBLIC_KEY_LEN);
    assert_eq!(public_key[0], 0xF7);
    assert!(shrincs::is_public_key(public_key));
    use ripemd::Ripemd160;
    use sha2::{Digest, Sha256};
    let id: [u8; 20] = Ripemd160::digest(Sha256::digest(public_key)).into();
    assert_eq!(keys.account_id().as_bytes(), &id);
    assert_eq!(pq_key::signing_key_account_id(public_key), Some(id));
    // One byte more or less, or another first byte, is no SHRINCS key.
    let mut f6 = public_key.to_vec();
    f6[0] = 0xF6;
    assert_eq!(pq_key::signing_key_account_id(&f6), None);
    assert_eq!(pq_key::signing_key_account_id(&public_key[..48]), None);
}

/// A 49-byte key that does not start `F7` never falls through to
/// secp256k1, nor does a SHRINCS signature under any other key.
#[test]
fn a_49_byte_key_is_never_secp256k1() {
    let keys = keys([2; 16]);
    let signature = keys.sign_message(b"m").unwrap();
    for first in [0x02, 0x03, 0xED, 0xF5, 0xF6, 0xF8, 0x00] {
        let mut other = keys.public_key().to_vec();
        other[0] = first;
        assert!(
            verify_signing_data(&other, b"m", &signature).is_err(),
            "{first:02X}"
        );
    }
    // A 33-byte key starting F7 is an unknown key type, not secp256k1.
    let mut short = keys.public_key()[..33].to_vec();
    short[0] = 0xF7;
    assert!(matches!(
        verify_signing_data(&short, b"m", &signature),
        Err(CoreError::UnknownKeyType(_))
    ));
}

/// A `SigningKey` that claims a 49-byte key not starting `F7` is refused;
/// one that claims another SHRINCS key signs a transaction that does not
/// verify.
#[test]
fn a_key_that_lies_is_refused() {
    let keys = keys([3; 16]);
    let other = self::keys([4; 16]);
    /// A key that claims a public key it does not have.
    struct Claims(Keypair, Vec<u8>);
    impl SigningKey for Claims {
        fn public_key(&self) -> &[u8] {
            &self.1
        }
        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            self.0.sign_signing_data(data)
        }
    }
    let mut f6 = keys.public_key().to_vec();
    f6[0] = 0xF6;
    let liar = Claims(keys.clone(), f6);
    assert!(matches!(
        sign_transaction(&payment(&keys), &liar),
        Err(CoreError::SigningKeyFailed(_))
    ));
    let liar = Claims(keys.clone(), other.public_key().to_vec());
    let signed = sign_transaction(&payment(&other), &liar).unwrap();
    assert!(!verify_transaction(&signed).unwrap());
}

/// A signature is 5,777 bytes and the same every time: one byte more or
/// less, or none, is refused.
#[test]
fn signatures_are_stateless_and_deterministic() {
    let keys = keys([5; 16]);
    let signature = keys.sign_message(b"m").unwrap();
    assert_eq!(signature.len(), shrincs::STATELESS_SIGNATURE_LEN);
    assert_eq!(signature[0], shrincs::STATELESS_INDICATOR);
    assert_eq!(keys.sign_message(b"m").unwrap(), signature);
    assert_eq!(keys.sign_signing_data(b"m").unwrap(), signature);
    let mut longer = signature.clone();
    longer.push(0);
    for bad in [&signature[..5776], &longer[..], &[][..]] {
        assert!(!shrincs::verify(keys.public_key(), b"m", bad).unwrap());
        assert!(!verify_signing_data(keys.public_key(), b"m", bad).unwrap());
    }
}

/// A 49-byte `SigningPubKey` (`73 31`) and a 5,777-byte `TxnSignature`
/// (`74 D6 D0`) round-trip through the codec; the signature is over
/// SHA-512Half of the signing data; signing twice gives one transaction ID.
#[test]
fn a_signed_transaction_round_trips_through_the_codec() {
    let keys = keys([6; 16]);
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert_eq!(encode_vl(49).unwrap(), [0x31]);
    assert_eq!(encode_vl(5777).unwrap(), [0xD6, 0xD0]);

    let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
    assert_eq!(signature.len(), shrincs::STATELESS_SIGNATURE_LEN);
    let blob = encode_transaction_json(&signed).unwrap();
    let mut key_field = vec![0x73, 0x31];
    key_field.extend_from_slice(keys.public_key());
    assert!(contains(&blob, &key_field));
    let mut sig_field = vec![0x74, 0xD6, 0xD0];
    sig_field.extend_from_slice(&signature);
    assert!(contains(&blob, &sig_field));
    let decoded = decode_transaction_binary(&blob).unwrap();
    assert_eq!(decoded, signed);
    assert_eq!(encode_transaction_json(&decoded).unwrap(), blob);

    let data = encode_for_signing(&signed).unwrap();
    assert!(data.starts_with(b"STX\0"));
    assert!(shrincs::verify(keys.public_key(), &data, &signature).unwrap());
    assert!(shrincs::verify_digest(keys.public_key(), &sha512_half(&data), &signature).unwrap());
    for at in (0..signature.len()).step_by(97) {
        let mut bad = signature.clone();
        bad[at] ^= 0x01;
        assert!(
            !shrincs::verify(keys.public_key(), &data, &bad).unwrap(),
            "{at}"
        );
    }

    let again = sign_transaction(&payment(&keys), &keys).unwrap();
    let id = |t: &serde_json::Value| transaction_id(&encode_transaction_json(t).unwrap());
    assert_eq!(id(&again), id(&signed));
    let mut changed = signed.clone();
    changed["Fee"] = json!("13");
    assert!(!verify_transaction(&changed).unwrap());
}

/// A SHRINCS signer among the multi-signers signs SHA-512Half of its
/// `SMT\0` data, beside an Ed25519 signer (and the other post-quantum
/// signers whose features are on).
#[test]
fn multisigning_with_a_shrincs_signer() {
    let pq = keys([7; 16]);
    let ed =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    // Without the other post-quantum features nothing is pushed.
    #[allow(unused_mut, clippy::useless_vec)]
    let mut all = vec![pq.clone(), ed];
    #[cfg(feature = "mldsa65")]
    all.push(Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::MlDsa65)).unwrap());
    #[cfg(feature = "slhdsa")]
    all.push(Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Sphincs)).unwrap());
    #[cfg(feature = "falcon")]
    all.push(Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Falcon)).unwrap());
    let tx = json!({"TransactionType": "AccountSet",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "48", "Sequence": 1,
        "SigningPubKey": ""});
    let mut signers: Vec<_> = all
        .iter()
        .map(|k| sign_for_multisigning(&tx, &k.classic_address(), k).unwrap())
        .collect();
    let data = encode_for_multisigning(&tx, &pq.classic_address()).unwrap();
    assert!(data.starts_with(b"SMT\0"));
    let signature = hex::decode(&signers[0].txn_signature).unwrap();
    assert!(shrincs::verify(pq.public_key(), &data, &signature).unwrap());
    signers.sort_by_key(|s| xrpl_core::address::decode_account_id(&s.account).unwrap());
    let mut multisigned = tx.clone();
    multisigned["Signers"] = json!(signers
        .iter()
        .map(|s| json!({"Signer": s}))
        .collect::<Vec<_>>());
    assert!(verify_transaction(&multisigned).unwrap());
    let blob = encode_transaction_json(&multisigned).unwrap();
    assert_eq!(decode_transaction_binary(&blob).unwrap(), multisigned);
    multisigned["Fee"] = json!("49");
    assert!(!verify_transaction(&multisigned).unwrap());
}

/// Payment channel claims (`CLM\0`) and `Batch` signatures (`BCH\0`) sign
/// SHA-512Half of their bytes too.
#[test]
fn claims_and_batch_signatures() {
    let keys = keys([8; 16]);
    let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    let public_key = hex::encode_upper(keys.public_key());
    let claim = sign_payment_channel_claim(channel, 1_000_000, &keys).unwrap();
    assert_eq!(claim.len(), 2 * shrincs::STATELESS_SIGNATURE_LEN);
    assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &public_key).unwrap());
    assert!(!verify_payment_channel_claim(channel, 1_000_001, &claim, &public_key).unwrap());
    let mut data = b"CLM\0".to_vec();
    data.extend_from_slice(&hex::decode(channel).unwrap());
    data.extend_from_slice(&1_000_000u64.to_be_bytes());
    assert!(shrincs::verify(keys.public_key(), &data, &hex::decode(&claim).unwrap()).unwrap());

    let other = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    let me = keys.classic_address();
    let inner = |from: &str, to: &str, seq: u32| {
        json!({"RawTransaction": batch::inner_transaction(&json!({
            "TransactionType": "Payment", "Account": from, "Destination": to,
            "Amount": "1000", "Sequence": seq})).unwrap()})
    };
    let mut tx = json!({"TransactionType": "Batch", "Account": other,
        "Sequence": 10, "Flags": 0x0001_0000, "Fee": "100",
        "RawTransactions": [inner(other, &me, 11), inner(&me, other, 4)]});
    let signer = batch::sign_batch(&tx, &keys).unwrap();
    let signature = hex::decode(signer.txn_signature.as_deref().unwrap()).unwrap();
    let mut data = batch::batch_signing_data(&tx).unwrap();
    data.extend_from_slice(keys.account_id().as_bytes());
    assert!(data.starts_with(b"BCH\0"));
    assert!(shrincs::verify(keys.public_key(), &data, &signature).unwrap());
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    assert!(batch::verify_batch_signers(&tx).unwrap());

    let outer = json!({"TransactionType": "Batch", "Account": me,
        "Sequence": 3, "Flags": 0x0001_0000, "Fee": "100",
        "RawTransactions": [inner(&me, other, 4), inner(&me, other, 5)]});
    let signed = sign_transaction(&outer, &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let blob = encode_transaction_json(&signed).unwrap();
    assert_eq!(decode_transaction_binary(&blob).unwrap(), signed);
}

/// Manifests with SHRINCS keys: two of them, signing statelessly, make a
/// manifest of 11,668 bytes, 11,798 with a 128-byte `Domain`, within the
/// 11,802 `xrpld` allows one in a validator list; with a secp256k1 or
/// Ed25519 key on either side too; the master revokes itself.
#[test]
fn manifests_with_shrincs_keys() {
    let seed = Seed::from_bytes([10; 16], KeyType::Shrincs);
    let master = shrincs::keypair(&seed, Role::ValidatorMaster).unwrap();
    let signing = shrincs::keypair(&seed, Role::ValidatorSigning).unwrap();
    let bare = manifest::sign_manifest(&master, &signing, 1, None).unwrap();
    assert!(manifest::verify_manifest(&bare).unwrap());
    assert_eq!(bare.len(), 11_668);
    let domain = "a".repeat(124) + ".com";
    let with_domain = manifest::sign_manifest(&master, &signing, 2, Some(&domain)).unwrap();
    assert!(manifest::verify_manifest(&with_domain).unwrap());
    assert_eq!(with_domain.len(), 11_798);
    assert!(with_domain.len() + 4 <= shrincs::MAX_LISTED_MANIFEST_LEN);

    let fields = manifest::decode_manifest(&bare).unwrap();
    let data = manifest::manifest_signing_data(&fields).unwrap();
    let master_signature = hex::decode(fields["MasterSignature"].as_str().unwrap()).unwrap();
    assert!(shrincs::verify(master.public_key(), &data, &master_signature).unwrap());

    let secp = Keypair::from_seed(&Seed::from_bytes([12; 16], KeyType::Secp256k1)).unwrap();
    let ed = Keypair::from_seed(&Seed::from_bytes([12; 16], KeyType::Ed25519)).unwrap();
    for (m, s) in [
        (&secp, &signing),
        (&master, &secp),
        (&ed, &signing),
        (&master, &ed),
    ] {
        let bytes = manifest::sign_manifest(m, s, 1, None).unwrap();
        assert!(manifest::verify_manifest(&bytes).unwrap());
    }
    let mut damaged = with_domain.clone();
    let at = damaged.len() / 2;
    damaged[at] ^= 1;
    assert!(!manifest::verify_manifest(&damaged).unwrap_or(false));
    let revocation = manifest::revoke_master_key(&master).unwrap();
    assert!(manifest::verify_manifest(&revocation).unwrap());
}

/// Validations and proposals sign their 32-byte digest itself.
#[test]
fn digests_sign_as_the_message() {
    let keys = keys([13; 16]);
    let digest = sha512_half(b"VAL\0...the validation's fields...");
    let signature = shrincs::sign_digest(keys.private_key(), &digest).unwrap();
    assert!(shrincs::verify_digest(keys.public_key(), &digest, &signature).unwrap());
    assert!(shrincs::verify(
        keys.public_key(),
        b"VAL\0...the validation's fields...",
        &signature
    )
    .unwrap());
    assert!(
        !shrincs::verify_digest(keys.public_key(), &sha512_half(b"other"), &signature).unwrap()
    );
}

/// A secret key is read back to its key pair only if generating it again
/// gives the same 82 bytes (`shrincsPublicKey`, `shrincs_keys.cpp:87-110`).
#[test]
fn a_secret_key_is_read_back_and_checked() {
    let keys = keys([14; 16]);
    let again = Keypair::from_private_key(KeyType::Shrincs, keys.private_key()).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    assert_eq!(
        again.sign_message(b"m").unwrap(),
        keys.sign_message(b"m").unwrap()
    );
    for len in [0, 32, 48, 81, 83] {
        assert!(matches!(
            shrincs::public_key(&vec![1; len]),
            Err(CoreError::InvalidKeyLength { .. })
        ));
    }
    // A byte changed in sk_seed (0), pk_seed (32), sl_root (48), the
    // structure (64, 65) or sf_root (66, 81) is refused.
    for at in [0, 15, 32, 47, 48, 63, 64, 65, 66, 81] {
        let mut wrong = keys.private_key().to_vec();
        wrong[at] ^= 0x01;
        assert!(shrincs::public_key(&wrong).is_err(), "byte {at}");
        assert!(Keypair::from_private_key(KeyType::Shrincs, &wrong).is_err());
    }
    // sk_prf (16..32) only randomizes signatures; no root depends on it, so
    // a changed one is generated again as given and is the same public
    // key's (as in xrpld, whose check is the same comparison). Its
    // signatures differ and verify.
    let mut prf = keys.private_key().to_vec();
    prf[16] ^= 0x01;
    let other = Keypair::from_private_key(KeyType::Shrincs, &prf).unwrap();
    assert_eq!(other.public_key(), keys.public_key());
    let signature = other.sign_message(b"m").unwrap();
    assert_ne!(signature, keys.sign_message(b"m").unwrap());
    assert!(shrincs::verify(keys.public_key(), b"m", &signature).unwrap());
}

/// The three roles give three keys of one seed, each a 82-byte secret with
/// its role's structure at byte 64.
#[test]
fn roles_give_different_keys() {
    let seed = Seed::from_bytes([15; 16], KeyType::Shrincs);
    let mut seen = Vec::new();
    for role in [Role::Account, Role::ValidatorSigning, Role::ValidatorMaster] {
        let keys = shrincs::keypair(&seed, role).unwrap();
        assert_eq!(&keys.private_key()[64..66], &role.structure());
        assert!(!seen.contains(&keys.public_key().to_vec()));
        seen.push(keys.public_key().to_vec());
        let signature = keys.sign_message(b"m").unwrap();
        assert!(shrincs::verify(keys.public_key(), b"m", &signature).unwrap());
    }
}
