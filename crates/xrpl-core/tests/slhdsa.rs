//! SLH-DSA-SHA2-128s ("sphincs") keys, key tokens and signatures (the
//! `slhdsa` feature), as XRPLF's AlphaNet build defines them (`alphanet`
//! @`a867de5e6`, `xrplf/alphanet-slh-dsa` @`e81ab6cee5`):
//!
//! - the key type `"sphincs"`, a family seed (`0x21`), the keygen input
//!   SHAKE256(`"XRPL SLH-DSA-SHA2-128s key"` ‖ seed)[..48], and the account
//!   ID of all 33 bytes, `F5` included;
//! - a key is told by its length and first byte (33 bytes, `F5`;
//!   `PublicKey.cpp:293-294`), where it would otherwise be read as secp256k1;
//! - the four base58 key tokens (52 characters for the key, 94 for the
//!   64-byte secret);
//! - pure SLH-DSA with an empty context over the raw signing data on every
//!   surface (single, multi, `Batch`, payment channel claim, manifest),
//!   hedged with a 16-byte `addrnd`; a signature is exactly 7,856 bytes.
//!
//! xrpl.js's fixture and `xrpld`'s cross-implementation vector are in
//! `slhdsa_xrpljs.rs`, NIST's ACVP vectors in `mldsa65_slhdsa_acvp.rs`, and
//! XRPLF's saved AlphaNet payment in `mldsa65_slhdsa_alphanet.rs`.

#![cfg(feature = "slhdsa")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::json;
use xrpl_core::address::{decode_key_token, decode_seed, encode_key_token, KeyToken};
use xrpl_core::codec::{
    decode_transaction_binary, encode_for_multisigning, encode_for_signing,
    encode_transaction_json, encode_vl,
};
use xrpl_core::crypto::pq_key;
use xrpl_core::crypto::slhdsa::{self, test_vectors};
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
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Sphincs)).unwrap()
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
fn key_type_sphincs_reads_and_writes_as_xrpld_does() {
    assert_eq!("sphincs".parse::<KeyType>().unwrap(), KeyType::Sphincs);
    assert_eq!("SPHINCS".parse::<KeyType>().unwrap(), KeyType::Sphincs);
    assert_eq!(KeyType::Sphincs.to_string(), "sphincs");
    assert_eq!(
        serde_json::to_value(KeyType::Sphincs).unwrap(),
        json!("sphincs")
    );
    assert_eq!(
        serde_json::from_value::<KeyType>(json!("sphincs")).unwrap(),
        KeyType::Sphincs
    );
    let err = "slh-dsa".parse::<KeyType>().unwrap_err().to_string();
    assert!(err.contains("\"sphincs\""), "{err}");
}

/// The amendment that gates SLH-DSA keys: SHA-512Half of its name, the ID
/// AlphaNet enabled in ledger 1,083,649.
#[test]
fn the_amendment_is_quantum_sphincs() {
    assert_eq!(
        amendment_id(slhdsa::QUANTUM_SPHINCS).to_string(),
        "6204441C29CB39B9D3CE30B1BCFAE31AC4DE9E37D968C5045F92CD3007648223"
    );
}

/// A sphincs seed is an ordinary family seed (`Seed.h:134`).
#[test]
fn a_sphincs_seed_is_a_family_seed() {
    let text = "sp6JdwovBCsiwnMhXuvZGZtPUoGVj";
    let seed = Seed::from_base58_with_type(text, KeyType::Sphincs).unwrap();
    assert_eq!(seed.key_type(), KeyType::Sphincs);
    assert_eq!(seed.to_base58().as_str(), text);
    assert_eq!(decode_seed(text).unwrap().1, KeyType::Secp256k1);
    assert!(matches!(
        Seed::from_base58_with_type("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r", KeyType::Sphincs),
        Err(CoreError::InvalidSeed(_))
    ));
    let generated = Seed::generate_with_type(KeyType::Sphincs);
    let written = generated.to_base58();
    assert!(written.starts_with('s') && !written.starts_with("sEd"));
    let again = Seed::from_base58_with_type(&written, KeyType::Sphincs).unwrap();
    assert_eq!(
        again.derive_keypair().unwrap().public_key(),
        generated.derive_keypair().unwrap().public_key()
    );
    let sphincs = Keypair::from_seed(&seed).unwrap();
    for other in [KeyType::Secp256k1, KeyType::Ed25519, KeyType::Dilithium] {
        let keys = Keypair::from_seed(&Seed::from_bytes(*seed.as_bytes(), other)).unwrap();
        assert_ne!(keys.classic_address(), sphincs.classic_address());
    }
}

/// `generateSecretKey` (`SecretKey.cpp:984-1003`): the 48 bytes are
/// SK.seed ‖ SK.prf ‖ PK.seed for `slh_keygen_internal`; the secret key is
/// SK.seed ‖ SK.prf ‖ PK.seed ‖ PK.root and the public key `F5` ‖ PK.seed ‖
/// PK.root.
#[test]
fn the_key_is_slh_keygen_internal_of_the_shake256_input() {
    for i in 0u8..4 {
        let seed = [i; 16];
        let input = test_vectors::keygen_seed(&seed);
        let (secret, public_key) = test_vectors::keypair_from_seeds(
            input[..16].try_into().unwrap(),
            input[16..32].try_into().unwrap(),
            input[32..].try_into().unwrap(),
        );
        let keys = keys(seed);
        assert_eq!(keys.private_key(), &secret[..]);
        assert_eq!(keys.public_key(), &public_key[..]);
        assert_eq!(secret.len(), slhdsa::SECRET_KEY_LEN);
        assert_eq!(&secret[..48], &input[..]);
        assert_eq!(public_key[0], 0xF5);
        assert_eq!(&public_key[1..17], &input[32..]);
        assert_eq!(&public_key[17..], &secret[48..]);
    }
}

/// The address is RIPEMD-160(SHA-256(all 33 bytes)), `F5` included.
#[test]
fn the_account_id_hashes_the_whole_key() {
    use ripemd::{Digest as _, Ripemd160};
    use sha2::Sha256;
    let keys = keys([1; 16]);
    let id = Ripemd160::digest(Sha256::digest(keys.public_key()));
    assert_eq!(keys.account_id().as_bytes()[..], id[..]);
    let without_header = Ripemd160::digest(Sha256::digest(&keys.public_key()[1..]));
    assert_ne!(keys.account_id().as_bytes()[..], without_header[..]);
    assert_eq!(
        pq_key::signing_key_account_id(keys.public_key()),
        Some(*keys.account_id().as_bytes())
    );
}

/// The four tokens (`tokens.cpp`; `Sphincs.cpp:903-921`): 52 characters for
/// the 33-byte key (`n…`, `a…`), 94 for the 64-byte secret, for derived
/// keys and the extremes; each reads back to the same bytes.
#[test]
fn sphincs_key_tokens() {
    let mut pairs: Vec<(Vec<u8>, Vec<u8>)> = (0u8..16)
        .map(|i| {
            let keys = keys([i; 16]);
            (keys.public_key().to_vec(), keys.private_key().to_vec())
        })
        .collect();
    for fill in [0x00, 0xFF] {
        let mut public_key = vec![fill; 33];
        public_key[0] = 0xF5;
        pairs.push((public_key, vec![fill; 64]));
    }
    for (public_key, secret) in &pairs {
        for (kind, first) in [(KeyToken::NodePublic, 'n'), (KeyToken::AccountPublic, 'a')] {
            let token = encode_key_token(kind, public_key).unwrap();
            assert_eq!((token.len(), token.chars().next()), (52, Some(first)));
            assert_eq!(&*decode_key_token(kind, &token).unwrap(), public_key);
        }
        for kind in [KeyToken::NodePrivate, KeyToken::AccountSecret] {
            let token = encode_key_token(kind, secret).unwrap();
            assert_eq!(token.len(), 94);
            assert_eq!(&*decode_key_token(kind, &token).unwrap(), secret);
        }
    }
    // The secret key token alone gives the key pair.
    let keys = keys([7; 16]);
    let token = encode_key_token(KeyToken::AccountSecret, keys.private_key()).unwrap();
    let secret = decode_key_token(KeyToken::AccountSecret, &token).unwrap();
    let again = Keypair::from_private_key(KeyType::Sphincs, &secret).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
}

/// A 33-byte key whose first byte is not `F5`, or `F5` at another length,
/// is no SLH-DSA key: in a token, as a signing key and when verifying. An
/// `F5` key no longer falls through to secp256k1.
#[test]
fn a_sphincs_key_is_told_by_its_length_and_first_byte() {
    let keys = keys([2; 16]);
    let signature = keys.sign_message(b"m").unwrap();
    assert!(verify_signing_data(keys.public_key(), b"m", &signature).unwrap());

    let mut f4 = keys.public_key().to_vec();
    f4[0] = 0xF4;
    let mut longer = keys.public_key().to_vec();
    longer.push(0);
    for not_a_key in [&f4, &longer] {
        assert!(!slhdsa::is_public_key(not_a_key));
        assert!(!verify_signing_data(not_a_key, b"m", &signature).unwrap_or(false));
        assert_eq!(pq_key::signing_key_account_id(not_a_key), None);
        assert!(encode_key_token(KeyToken::NodePublic, not_a_key).is_err());
    }
    assert!(matches!(
        slhdsa::verify(&f4, b"m", &signature),
        Err(CoreError::ValidationError(_))
    ));
    assert!(matches!(
        slhdsa::verify(&longer, b"m", &signature),
        Err(CoreError::InvalidKeyLength { .. })
    ));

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
    let liar = Claims(keys.clone(), f4);
    assert!(matches!(
        sign_transaction(&payment(&keys), &liar),
        Err(CoreError::SigningKeyFailed(_))
    ));
}

/// A signature is exactly 7,856 bytes: one byte more or less, or none, is
/// refused (`sphincsVerify` checks the size first, `sphincs_keys.cpp:73-89`).
#[test]
fn a_signature_of_another_length_is_refused() {
    let keys = keys([3; 16]);
    let signature = keys.sign_message(b"m").unwrap();
    assert_eq!(signature.len(), slhdsa::SIGNATURE_LEN);
    let mut longer = signature.clone();
    longer.push(0);
    for bad in [&signature[..7855], &longer[..], &[][..]] {
        assert!(!slhdsa::verify(keys.public_key(), b"m", bad).unwrap());
        assert!(!verify_signing_data(keys.public_key(), b"m", bad).unwrap());
    }
}

/// A 33-byte `SigningPubKey` (`73 21`) and a 7,856-byte `TxnSignature`
/// (`74 DE EF`) round-trip through the codec; the signature is over the raw
/// signing data.
#[test]
fn a_signed_transaction_round_trips_through_the_codec() {
    let keys = keys([4; 16]);
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert_eq!(encode_vl(33).unwrap(), [0x21]);
    assert_eq!(encode_vl(7856).unwrap(), [0xDE, 0xEF]);

    let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
    assert_eq!(signature.len(), slhdsa::SIGNATURE_LEN);
    let blob = encode_transaction_json(&signed).unwrap();
    let mut key_field = vec![0x73, 0x21];
    key_field.extend_from_slice(keys.public_key());
    assert!(contains(&blob, &key_field));
    let mut sig_field = vec![0x74, 0xDE, 0xEF];
    sig_field.extend_from_slice(&signature);
    assert!(contains(&blob, &sig_field));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), signed);

    let data = encode_for_signing(&signed).unwrap();
    assert!(data.starts_with(b"STX\0"));
    assert!(slhdsa::verify(keys.public_key(), &data, &signature).unwrap());
    assert!(!slhdsa::verify(keys.public_key(), &sha512_half(&data), &signature).unwrap());
    for at in [0, 16, 3928, 7855] {
        let mut bad = signature.clone();
        bad[at] ^= 0x01;
        assert!(!slhdsa::verify(keys.public_key(), &data, &bad).unwrap());
    }
}

/// Hedged signing: two signatures of one transaction differ, each valid;
/// with the same `addrnd` the signature is the same.
#[test]
fn hedged_signatures_differ_and_each_verifies() {
    let keys = keys([5; 16]);
    let tx = payment(&keys);
    let one = sign_transaction(&tx, &keys).unwrap();
    let two = sign_transaction(&tx, &keys).unwrap();
    assert_ne!(one["TxnSignature"], two["TxnSignature"]);
    let id = |t: &serde_json::Value| transaction_id(&encode_transaction_json(t).unwrap());
    assert_ne!(id(&one), id(&two));
    assert!(verify_transaction(&one).unwrap());
    assert!(verify_transaction(&two).unwrap());
    let mut changed = one.clone();
    changed["Fee"] = json!("13");
    assert!(!verify_transaction(&changed).unwrap());

    let data = encode_for_signing(&tx).unwrap();
    let a = test_vectors::sign_with_addrnd(keys.private_key(), &data, &[0x5A; 16]).unwrap();
    let b = test_vectors::sign_with_addrnd(keys.private_key(), &data, &[0x5A; 16]).unwrap();
    assert_eq!(a, b);
    assert!(slhdsa::verify(keys.public_key(), &data, &a).unwrap());
}

/// An SLH-DSA signer among the multi-signers signs the raw `SMT\0` data,
/// beside an Ed25519 signer (and an ML-DSA-65 one with that feature).
#[test]
fn multisigning_with_a_sphincs_signer() {
    let pq = keys([6; 16]);
    let ed =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    #[cfg(not(feature = "mldsa65"))]
    let all = [pq.clone(), ed];
    #[cfg(feature = "mldsa65")]
    let all = [
        pq.clone(),
        ed,
        Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::MlDsa65)).unwrap(),
    ];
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
    assert!(slhdsa::verify(pq.public_key(), &data, &signature).unwrap());
    signers.sort_by_key(|s| xrpl_core::address::decode_account_id(&s.account).unwrap());
    let mut multisigned = tx.clone();
    multisigned["Signers"] = json!(signers
        .iter()
        .map(|s| json!({"Signer": s}))
        .collect::<Vec<_>>());
    assert!(verify_transaction(&multisigned).unwrap());
    multisigned["Fee"] = json!("49");
    assert!(!verify_transaction(&multisigned).unwrap());
}

/// Payment channel claims (`CLM\0`) and `Batch` signatures (`BCH\0`) sign
/// their raw bytes too.
#[test]
fn claims_and_batch_signatures_sign_raw_bytes() {
    let keys = keys([7; 16]);
    let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    let public_key = hex::encode_upper(keys.public_key());
    let claim = sign_payment_channel_claim(channel, 1_000_000, &keys).unwrap();
    assert_eq!(claim.len(), 2 * slhdsa::SIGNATURE_LEN);
    assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &public_key).unwrap());
    assert!(!verify_payment_channel_claim(channel, 1_000_001, &claim, &public_key).unwrap());
    let mut data = b"CLM\0".to_vec();
    data.extend_from_slice(&hex::decode(channel).unwrap());
    data.extend_from_slice(&1_000_000u64.to_be_bytes());
    assert!(slhdsa::verify(keys.public_key(), &data, &hex::decode(&claim).unwrap()).unwrap());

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
    assert!(slhdsa::verify(keys.public_key(), &data, &signature).unwrap());
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    assert!(batch::verify_batch_signers(&tx).unwrap());

    let outer = json!({"TransactionType": "Batch", "Account": me,
        "Sequence": 3, "Flags": 0x0001_0000, "Fee": "100",
        "RawTransactions": [inner(&me, other, 4), inner(&me, other, 5)]});
    let signed = sign_transaction(&outer, &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
}

/// Manifests with SLH-DSA keys (`manifestKeysEnabled`, `Manifest.cpp:212-247`):
/// two of them make a manifest within the 15,928 bytes `xrpld` allows one in
/// a validator list (`kMaxSphincsManifestBytes`); with a secp256k1 or Ed25519
/// key on either side too; the master revokes itself.
#[test]
fn manifests_with_sphincs_keys() {
    let master = keys([10; 16]);
    let signing = keys([11; 16]);
    let bare = manifest::sign_manifest(&master, &signing, 1, None).unwrap();
    assert!(manifest::verify_manifest(&bare).unwrap());
    let with_domain = manifest::sign_manifest(&master, &signing, 2, Some("example.com")).unwrap();
    assert!(manifest::verify_manifest(&with_domain).unwrap());
    assert!(with_domain.len() <= 15_928, "{}", with_domain.len());
    assert!(bare.len() > 2 * slhdsa::SIGNATURE_LEN);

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

/// Validations, proposals and manifests' digests sign as the message.
#[test]
fn digests_sign_as_the_message() {
    let keys = keys([13; 16]);
    let digest = sha512_half(b"VAL\0...the validation's fields...");
    let signature = slhdsa::sign_digest(keys.private_key(), &digest).unwrap();
    assert!(slhdsa::verify_digest(keys.public_key(), &digest, &signature).unwrap());
    assert!(slhdsa::verify(keys.public_key(), &digest, &signature).unwrap());
    assert!(!slhdsa::verify_digest(keys.public_key(), &sha512_half(b"other"), &signature).unwrap());
}

/// A secret key is read back to its key pair, checking PK.root as
/// `sphincsPublicKey` does (`sphincs_keys.cpp:91-119`); one of the wrong
/// length, or whose root does not match, is refused.
#[test]
fn a_secret_key_is_read_back_and_checked() {
    let keys = keys([14; 16]);
    let again = Keypair::from_private_key(KeyType::Sphincs, keys.private_key()).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    for len in [0, 32, 48, 63, 65] {
        assert!(matches!(
            slhdsa::public_key(&vec![1; len]),
            Err(CoreError::InvalidKeyLength { .. })
        ));
    }
    let mut wrong_root = keys.private_key().to_vec();
    wrong_root[63] ^= 0x01;
    assert!(slhdsa::public_key(&wrong_root).is_err());
    assert!(Keypair::from_private_key(KeyType::Sphincs, &wrong_root).is_err());
    // xrpl.js's 65-byte form (F5 ‖ secret) is not a secret key here.
    let mut js_form = vec![0xF5];
    js_form.extend_from_slice(keys.private_key());
    assert!(Keypair::from_private_key(KeyType::Sphincs, &js_form).is_err());
}
