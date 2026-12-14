//! ML-DSA-65 ("ml-dsa-65") account keys, key tokens and signatures (the
//! `mldsa65` feature), as XRPLF's AlphaNet build defines them (`alphanet`
//! @`a867de5e6`, `xrplf/alphanet-ml-dsa-65` @`2aa8752177`):
//!
//! - the key type `"ml-dsa-65"`, a family seed (`0x21`), ξ = SHA-512Half of
//!   the 16 seed bytes, and the account ID of all 1,952 bytes;
//! - a key is told by its length alone (1,952 bytes, `PublicKey.cpp:314-315`);
//! - an `AccountPublic` token of 2,673 characters, and no `NodePublic` or
//!   secret token (`tokens.cpp:306-338`);
//! - pure ML-DSA-65 with an empty context over the raw signing data on every
//!   surface (single, multi, `Batch`, payment channel claim), hedged, so two
//!   signatures differ; a signature is exactly 3,309 bytes;
//! - no manifest names one (`Manifest.cpp:83-85`).
//!
//! The keys are checked against `fips204` (a second, independent ML-DSA);
//! NIST's ACVP vectors are in `mldsa65_slhdsa_acvp.rs` and XRPLF's saved
//! AlphaNet payment in `mldsa65_slhdsa_alphanet.rs`.

#![cfg(feature = "mldsa65")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::json;
use sha2::{Digest, Sha512};
use xrpl_core::address::{decode_key_token, decode_seed, encode_key_token, KeyToken};
use xrpl_core::codec::{
    decode_transaction_binary, encode_for_multisigning, encode_for_signing,
    encode_transaction_json, encode_vl,
};
use xrpl_core::crypto::mldsa65::{self, test_vectors};
use xrpl_core::crypto::pq_key;
use xrpl_core::crypto::{
    sha512_half, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
    sign_transaction_async, verify_payment_channel_claim, verify_signing_data, verify_transaction,
    AsyncSigningKey, KeyType, Keypair, Seed, SigningKey,
};
use xrpl_core::hashes::{amendment_id, transaction_id};
use xrpl_core::manifest;
use xrpl_core::transaction::batch;
use xrpl_core::CoreError;

fn keys(seed: [u8; 16]) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::MlDsa65)).unwrap()
}

fn payment(keys: &Keypair) -> serde_json::Value {
    json!({
        "TransactionType": "Payment",
        "Account": keys.classic_address(),
        "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        "Amount": "1000000", "Fee": "12", "Sequence": 3, "Flags": 0,
    })
}

/// A field's bytes in a blob: its field ID, its VL length prefix, its value.
fn field(id: u8, vl: [u8; 2], value: &[u8]) -> Vec<u8> {
    let mut bytes = vec![id, vl[0], vl[1]];
    bytes.extend_from_slice(value);
    bytes
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn key_type_ml_dsa_65_reads_and_writes_as_xrpld_does() {
    assert_eq!("ml-dsa-65".parse::<KeyType>().unwrap(), KeyType::MlDsa65);
    assert_eq!("ML-DSA-65".parse::<KeyType>().unwrap(), KeyType::MlDsa65);
    assert_eq!(KeyType::MlDsa65.to_string(), "ml-dsa-65");
    assert_eq!(
        serde_json::to_value(KeyType::MlDsa65).unwrap(),
        json!("ml-dsa-65")
    );
    assert_eq!(
        serde_json::from_value::<KeyType>(json!("ml-dsa-65")).unwrap(),
        KeyType::MlDsa65
    );
    // `dilithium` stays ML-DSA-44.
    assert_eq!("dilithium".parse::<KeyType>().unwrap(), KeyType::Dilithium);
    let err = "ml-dsa-87".parse::<KeyType>().unwrap_err().to_string();
    assert!(err.contains("\"ml-dsa-65\""), "{err}");
}

/// The amendment that gates ML-DSA-65 keys: SHA-512Half of its name, the ID
/// AlphaNet enabled in ledger 1,083,649.
#[test]
fn the_amendment_is_quantum_mldsa65() {
    assert_eq!(
        amendment_id(mldsa65::QUANTUM_MLDSA65).to_string(),
        "87F1A4985BEF4FA70ABFAE6DEA5C9A5253EBD2820A075CF4DA4DF9EF80A0C24E"
    );
}

/// An ML-DSA-65 seed is an ordinary family seed (`Seed.h:134`: `0x21` for
/// every key type), so the string does not say the key type.
#[test]
fn an_ml_dsa_65_seed_is_a_family_seed() {
    let text = "sp6JdwovBCsiwnMhXuvZGZtPUoGVj";
    let seed = Seed::from_base58_with_type(text, KeyType::MlDsa65).unwrap();
    assert_eq!(seed.key_type(), KeyType::MlDsa65);
    assert_eq!(
        seed.as_bytes(),
        &core::array::from_fn::<u8, 16, _>(|i| u8::try_from(i).unwrap())
    );
    assert_eq!(seed.to_base58().as_str(), text);
    assert_eq!(decode_seed(text).unwrap().1, KeyType::Secp256k1);
    assert!(matches!(
        Seed::from_base58_with_type("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r", KeyType::MlDsa65),
        Err(CoreError::InvalidSeed(_))
    ));
    let generated = Seed::generate_with_type(KeyType::MlDsa65);
    let written = generated.to_base58();
    assert!(written.starts_with('s') && !written.starts_with("sEd"));
    let again = Seed::from_base58_with_type(&written, KeyType::MlDsa65).unwrap();
    assert_eq!(
        again.derive_keypair().unwrap().public_key(),
        generated.derive_keypair().unwrap().public_key()
    );
    // The same 16 bytes are another key under every other type, ML-DSA-44
    // (the same ξ) included.
    let ml65 = Keypair::from_seed(&seed).unwrap();
    for other in [KeyType::Secp256k1, KeyType::Ed25519, KeyType::Dilithium] {
        let keys = Keypair::from_seed(&Seed::from_bytes(*seed.as_bytes(), other)).unwrap();
        assert_ne!(keys.classic_address(), ml65.classic_address());
    }
}

/// The key of the seed 00..0F: ξ = SHA-512Half(seed) (rippled's
/// `kTestSeedXi`, `MLDSA65.cpp`), then `KeyGen_internal(ξ)`, with the keys
/// `fips204` derives from the same ξ. No other implementation has published
/// this key; these values are pinned here so that a change shows.
#[test]
fn the_seed_00_0f_gives_the_key_fips204_gives() {
    use fips204::traits::{KeyGen, SerDes};
    let seed: [u8; 16] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let xi = sha512_half(&seed);
    assert_eq!(
        hex::encode_upper(xi),
        "DAA295BEED4E2EE94C24015B56AF626B4F21EF9F44F2B3D40FC41C90900A6BF1"
    );
    let keys = keys(seed);
    let (pk, sk) = fips204::ml_dsa_65::KG::keygen_from_seed(&xi);
    assert_eq!(keys.public_key(), pk.into_bytes());
    assert_eq!(keys.private_key(), sk.into_bytes());
    let (secret, public_key) = test_vectors::keypair_from_fips204_seed(&xi);
    assert_eq!(
        (&secret[..], &public_key[..]),
        (keys.private_key(), keys.public_key())
    );
    assert_eq!(
        hex::encode_upper(sha512_half(keys.public_key())),
        SEED_00_0F_PUBLIC_KEY_HASH
    );
    assert_eq!(keys.classic_address(), SEED_00_0F_ADDRESS);
}

/// The SDK's values for the seed 00..0F (`sp6JdwovBCsiwnMhXuvZGZtPUoGVj`),
/// checked above against `fips204`.
const SEED_00_0F_PUBLIC_KEY_HASH: &str =
    "79E998DC44384E0C8140C86EB64FDF1C997EF993EDAC1DEB8AFAA62256291D62";
const SEED_00_0F_ADDRESS: &str = "rPbmLuTvmTJJDPAe3h9kDwaMtdgUTqrSFM";

/// `ml-dsa` (what the SDK uses) and `fips204` (an independent
/// implementation) give byte-identical ML-DSA-65 keys for 300 random seeds,
/// and each verifies the other's signature.
#[test]
fn ml_dsa_and_fips204_derive_the_same_keys_for_300_random_seeds() {
    use fips204::traits::{KeyGen, SerDes, Signer, Verifier};
    use rand::Rng;
    let mut rng = rand::rng();
    let mut agreed = 0;
    for i in 0..300 {
        let mut seed = [0u8; 16];
        rng.fill_bytes(&mut seed);
        let (secret, public_key) = mldsa65::derive_keypair(&seed).unwrap();
        let digest = Sha512::digest(seed);
        let xi: [u8; 32] = digest[..32].try_into().unwrap();
        let (pk, sk) = fips204::ml_dsa_65::KG::keygen_from_seed(&xi);
        let seed_hex = hex::encode_upper(seed);
        if i < 20 {
            let message = format!("message {i}");
            let ours = mldsa65::sign(&secret, message.as_bytes()).unwrap();
            let sig: [u8; 3309] = ours.clone().try_into().unwrap();
            assert!(pk.verify(message.as_bytes(), &sig, &[]), "seed {seed_hex}");
            let theirs = sk
                .try_sign_with_seed(&[7; 32], message.as_bytes(), &[])
                .unwrap();
            assert!(mldsa65::verify(&public_key, message.as_bytes(), &theirs).unwrap());
        }
        assert_eq!(public_key, pk.into_bytes(), "public key, seed {seed_hex}");
        assert_eq!(*secret, sk.into_bytes(), "secret key, seed {seed_hex}");
        agreed += 1;
    }
    assert_eq!(agreed, 300);
}

/// The address is RIPEMD-160(SHA-256(all 1,952 bytes)), as for any key.
#[test]
fn the_account_id_hashes_the_whole_key() {
    use ripemd::{Digest as _, Ripemd160};
    use sha2::Sha256;
    let keys = keys([1; 16]);
    assert_eq!(keys.public_key().len(), 1952);
    let id = Ripemd160::digest(Sha256::digest(keys.public_key()));
    assert_eq!(keys.account_id().as_bytes()[..], id[..]);
    assert_eq!(
        pq_key::signing_key_account_id(keys.public_key()),
        Some(*keys.account_id().as_bytes())
    );
}

/// `tokens.cpp:306-338`: a 1,952-byte key has an `AccountPublic` token of
/// 2,673 characters, and no `NodePublic` token; no secret token takes the
/// 4,032-byte secret key.
#[test]
fn ml_dsa_65_has_an_account_token_only() {
    assert_eq!(KeyToken::AccountPublic.max_len(), 2673);
    assert_eq!(KeyToken::NodePublic.max_len(), 1799);
    let mut keys_and_extremes: Vec<Vec<u8>> = (0u8..16)
        .map(|i| keys([i; 16]).public_key().to_vec())
        .collect();
    keys_and_extremes.push(vec![0x00; 1952]);
    keys_and_extremes.push(vec![0xFF; 1952]);
    for public_key in &keys_and_extremes {
        let token = encode_key_token(KeyToken::AccountPublic, public_key).unwrap();
        assert_eq!((token.len(), &token[..1]), (2673, "p"));
        assert_eq!(
            &*decode_key_token(KeyToken::AccountPublic, &token).unwrap(),
            public_key
        );
        assert!(matches!(
            encode_key_token(KeyToken::NodePublic, public_key),
            Err(CoreError::ValidationError(_))
        ));
    }
    let keys = keys([3; 16]);
    for kind in [KeyToken::NodePrivate, KeyToken::AccountSecret] {
        assert!(encode_key_token(kind, keys.private_key()).is_err());
    }
}

/// A key is told by its length: 1,951 or 1,953 bytes is no ML-DSA-65 key.
#[test]
fn an_ml_dsa_65_key_is_told_by_its_length() {
    let keys = keys([2; 16]);
    let signature = keys.sign_message(b"m").unwrap();
    assert_eq!(signature.len(), mldsa65::SIGNATURE_LEN);
    assert!(verify_signing_data(keys.public_key(), b"m", &signature).unwrap());
    for len in [1951, 1953] {
        let mut other = keys.public_key().to_vec();
        other.resize(len, 0);
        assert!(!mldsa65::is_public_key(&other));
        assert!(matches!(
            mldsa65::verify(&other, b"m", &signature),
            Err(CoreError::InvalidKeyLength { .. })
        ));
        assert!(!verify_signing_data(&other, b"m", &signature).unwrap_or(false));
        assert_eq!(pq_key::signing_key_account_id(&other), None);
    }
}

/// A signature is exactly 3,309 bytes: one byte more or less, or none, is
/// refused before anything else (`sign.c:308`).
#[test]
fn a_signature_of_another_length_is_refused() {
    let keys = keys([4; 16]);
    let signature = keys.sign_message(b"m").unwrap();
    let mut longer = signature.clone();
    longer.push(0);
    for bad in [&signature[..3308], &longer[..], &[][..]] {
        assert!(!mldsa65::verify(keys.public_key(), b"m", bad).unwrap());
        assert!(!verify_signing_data(keys.public_key(), b"m", bad).unwrap());
    }
}

/// A 1,952-byte `SigningPubKey` and a 3,309-byte `TxnSignature` are written
/// with the VL prefixes `C7 DF` and `CD 2C` and read back to the same
/// transaction; the signature is over the raw signing data.
#[test]
fn a_signed_transaction_round_trips_through_the_codec() {
    let keys = keys([5; 16]);
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert_eq!(encode_vl(1952).unwrap(), [0xC7, 0xDF]);
    assert_eq!(encode_vl(3309).unwrap(), [0xCD, 0x2C]);

    let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
    assert_eq!(signature.len(), mldsa65::SIGNATURE_LEN);
    let blob = encode_transaction_json(&signed).unwrap();
    assert!(contains(
        &blob,
        &field(0x73, [0xC7, 0xDF], keys.public_key())
    ));
    assert!(contains(&blob, &field(0x74, [0xCD, 0x2C], &signature)));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), signed);

    let data = encode_for_signing(&signed).unwrap();
    assert!(data.starts_with(b"STX\0"));
    assert!(mldsa65::verify(keys.public_key(), &data, &signature).unwrap());
    assert!(!mldsa65::verify(keys.public_key(), &sha512_half(&data), &signature).unwrap());
    // One flipped bit anywhere in the signature is refused.
    for at in [0, 1654, 3308] {
        let mut bad = signature.clone();
        bad[at] ^= 0x01;
        assert!(!mldsa65::verify(keys.public_key(), &data, &bad).unwrap());
    }
}

/// Hedged signing: one transaction signed twice gives two signatures and two
/// transaction IDs, each valid; with the same `rnd` the signature is the
/// same.
#[test]
fn hedged_signatures_differ_and_each_verifies() {
    let keys = keys([6; 16]);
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
    let rnd = [0x5A; 32];
    let a = test_vectors::sign_with_rnd(keys.private_key(), &data, &rnd).unwrap();
    let b = test_vectors::sign_with_rnd(keys.private_key(), &data, &rnd).unwrap();
    assert_eq!(a, b);
    assert_ne!(
        a,
        test_vectors::sign_with_rnd(keys.private_key(), &data, &[0xA5; 32]).unwrap()
    );
    assert!(mldsa65::verify(keys.public_key(), &data, &a).unwrap());
}

/// An ML-DSA-65 signer among the multi-signers signs the raw `SMT\0` data
/// (with its account ID), beside an Ed25519 and an ML-DSA-44 signer.
#[test]
fn multisigning_with_an_ml_dsa_65_signer() {
    let pq = keys([7; 16]);
    let ed =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    let ml44 = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Dilithium)).unwrap();
    let tx = json!({"TransactionType": "AccountSet",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "48", "Sequence": 1,
        "SigningPubKey": ""});
    let mut signers: Vec<_> = [&pq, &ed, &ml44]
        .iter()
        .map(|k| sign_for_multisigning(&tx, &k.classic_address(), *k).unwrap())
        .collect();
    let data = encode_for_multisigning(&tx, &pq.classic_address()).unwrap();
    assert!(data.starts_with(b"SMT\0"));
    let signature = hex::decode(&signers[0].txn_signature).unwrap();
    assert!(mldsa65::verify(pq.public_key(), &data, &signature).unwrap());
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
    let keys = keys([8; 16]);
    let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    let public_key = hex::encode_upper(keys.public_key());
    let claim = sign_payment_channel_claim(channel, 1_000_000, &keys).unwrap();
    assert_eq!(claim.len(), 2 * mldsa65::SIGNATURE_LEN);
    assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &public_key).unwrap());
    assert!(!verify_payment_channel_claim(channel, 1_000_001, &claim, &public_key).unwrap());
    let mut data = b"CLM\0".to_vec();
    data.extend_from_slice(&hex::decode(channel).unwrap());
    data.extend_from_slice(&1_000_000u64.to_be_bytes());
    assert!(mldsa65::verify(keys.public_key(), &data, &hex::decode(&claim).unwrap()).unwrap());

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
    assert!(mldsa65::verify(keys.public_key(), &data, &signature).unwrap());
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    assert!(batch::verify_batch_signers(&tx).unwrap());
    // A Batch whose outer account is the ML-DSA-65 account: its own
    // signature over the outer transaction.
    let outer = json!({"TransactionType": "Batch", "Account": me,
        "Sequence": 3, "Flags": 0x0001_0000, "Fee": "100",
        "RawTransactions": [inner(&me, other, 4), inner(&me, other, 5)]});
    let signed = sign_transaction(&outer, &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
}

/// No manifest names an ML-DSA-65 key (`Manifest.cpp:83-85`): signing one
/// is refused, and a manifest that holds one, even correctly signed, is not
/// valid.
#[test]
fn no_manifest_holds_an_ml_dsa_65_key() {
    let ml = keys([9; 16]);
    let secp = Keypair::from_seed(&Seed::from_bytes([9; 16], KeyType::Secp256k1)).unwrap();
    for (master, signing) in [(&ml, &secp), (&secp, &ml)] {
        assert!(matches!(
            manifest::sign_manifest(master, signing, 1, None),
            Err(CoreError::SigningKeyFailed(_))
        ));
    }
    assert!(matches!(
        manifest::revoke_master_key(&ml),
        Err(CoreError::SigningKeyFailed(_))
    ));
    // Built by hand, signed by both keys over the right bytes.
    let mut fields = json!({
        "PublicKey": hex::encode_upper(secp.public_key()),
        "SigningPubKey": hex::encode_upper(ml.public_key()),
        "Sequence": 1,
    });
    let data = manifest::manifest_signing_data(&fields).unwrap();
    fields["Signature"] = json!(hex::encode_upper(ml.sign_message(&data).unwrap()));
    fields["MasterSignature"] = json!(hex::encode_upper(secp.sign_message(&data).unwrap()));
    let bytes = encode_transaction_json(&fields).unwrap();
    assert!(!manifest::verify_manifest(&bytes).unwrap());
}

/// Digests sign as the message (the 32 bytes themselves).
#[test]
fn digests_sign_as_the_message() {
    let keys = keys([10; 16]);
    let digest = sha512_half(b"some fields");
    let signature = mldsa65::sign_digest(keys.private_key(), &digest).unwrap();
    assert!(mldsa65::verify_digest(keys.public_key(), &digest, &signature).unwrap());
    assert!(mldsa65::verify(keys.public_key(), &digest, &signature).unwrap());
    assert!(!mldsa65::verify(keys.public_key(), b"some fields", &signature).unwrap());
}

/// A secret key is read back to its key pair; one of the wrong length, or
/// whose `tr` does not match, is refused.
#[test]
fn a_secret_key_is_read_back_and_checked() {
    let keys = keys([11; 16]);
    let again = Keypair::from_private_key(KeyType::MlDsa65, keys.private_key()).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    assert_eq!(again.classic_address(), keys.classic_address());
    for len in [0, 32, 2560, 4031, 4033] {
        assert!(Keypair::from_private_key(KeyType::MlDsa65, &vec![1; len]).is_err());
    }
    let mut wrong_tr = keys.private_key().to_vec();
    wrong_tr[64] ^= 0x01;
    assert!(mldsa65::public_key(&wrong_tr).is_err());
}

/// A key that claims a public key of no key type's shape is refused before
/// anything is signed; a remote key whose signature does not verify against
/// the ML-DSA-65 key it claims (another key's, or one over the digest) is
/// refused before anything is sent.
#[test]
fn a_signing_key_is_checked_against_its_public_key() {
    struct Claims(Keypair, Vec<u8>);
    impl SigningKey for Claims {
        fn public_key(&self) -> &[u8] {
            &self.1
        }
        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            self.0.sign_signing_data(data)
        }
    }
    struct Remote(Keypair, Vec<u8>, bool);
    impl AsyncSigningKey for Remote {
        fn public_key(&self) -> &[u8] {
            &self.1
        }
        async fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            if self.2 {
                mldsa65::sign_digest(self.0.private_key(), &sha512_half(data))
            } else {
                self.0.sign_signing_data(data)
            }
        }
    }
    let keys = keys([12; 16]);
    let other = self::keys([13; 16]);
    let short = Claims(keys.clone(), keys.public_key()[..1951].to_vec());
    assert!(matches!(
        sign_transaction(&payment(&keys), &short),
        Err(CoreError::SigningKeyFailed(_))
    ));
    let honest = Remote(keys.clone(), keys.public_key().to_vec(), false);
    let signed = block_on(sign_transaction_async(&payment(&keys), &honest)).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    for remote in [
        Remote(keys.clone(), other.public_key().to_vec(), false),
        Remote(keys.clone(), keys.public_key().to_vec(), true),
    ] {
        assert!(matches!(
            block_on(sign_transaction_async(&payment(&keys), &remote)),
            Err(CoreError::SigningKeyFailed(_))
        ));
    }
}

/// Drive a future that never waits (every key here answers at once).
fn block_on<F: core::future::Future>(f: F) -> F::Output {
    use core::task::{Context, Poll, Waker};
    let mut f = core::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return v;
        }
    }
}
