//! Falcon-512 ("falcon") keys, key tokens and signatures (the `falcon`
//! feature), as XRPLF's `xrplf/falcon` branch of `xrpld` (@`f8b9b53bea`)
//! and AlphaNet's build define them:
//!
//! - the key type `"falcon"`, a family seed, and the account ID of all 897
//!   bytes;
//! - the base58 key tokens: always 1232 characters (`hf…` node, `ht…`
//!   account) for a public key, 1756 (`L9…`, `ML…`) for a secret key
//!   (`tokens.cpp:305-337`);
//! - a key is told by its length and its first byte (`0x09`);
//! - signing over the raw data on every surface the spec lists (single,
//!   multi, `Batch`, counterparty, sponsor, manifest, payment channel claim)
//!   and over the 32-byte digest for validations, proposals and the
//!   handshake; randomized, so two signatures differ;
//! - no key form or reference: a Falcon key always travels in full.
//!
//! (rippled's seeded vector and xrpl.js's fixture, with a payment `xrpld`
//! signed, are in `falcon_xrpljs.rs`; AlphaNet's validator list, with
//! fifteen signatures `xrpld` made, in `falcon_alphanet.rs`. The NIST KAT,
//! the malformed-signature cases and the cross-check against `fn-dsa` are
//! in `halcyon-xrpl-falcon`'s own tests.)

#![cfg(feature = "falcon")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::json;
use xrpl_core::address::{decode_key_token, decode_seed, encode_key_token, KeyToken};
use xrpl_core::codec::{
    decode_transaction_binary, encode_for_multisigning, encode_for_signing,
    encode_transaction_json, encode_vl,
};
use xrpl_core::crypto::pq_key::{self, AccountReference};
use xrpl_core::crypto::{
    falcon, sha512_half, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
    sign_transaction_async, verify_payment_channel_claim, verify_signing_data, verify_transaction,
    AsyncSigningKey, KeyType, Keypair, Seed, SigningKey,
};
use xrpl_core::hashes::{amendment_id, transaction_id};
use xrpl_core::manifest;
use xrpl_core::transaction::loan::{self, SigningRules};
use xrpl_core::transaction::{batch, sponsor};
use xrpl_core::CoreError;

fn falcon_keys(seed: [u8; 16]) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Falcon)).unwrap()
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
fn key_type_falcon_reads_and_writes_as_xrpld_does() {
    assert_eq!("falcon".parse::<KeyType>().unwrap(), KeyType::Falcon);
    assert_eq!("FALCON".parse::<KeyType>().unwrap(), KeyType::Falcon);
    assert_eq!(KeyType::Falcon.to_string(), "falcon");
    assert_eq!(
        serde_json::to_value(KeyType::Falcon).unwrap(),
        json!("falcon")
    );
    assert_eq!(
        serde_json::from_value::<KeyType>(json!("falcon")).unwrap(),
        KeyType::Falcon
    );
    let err = "falcon1024".parse::<KeyType>().unwrap_err().to_string();
    assert!(err.contains("\"falcon\""), "{err}");
}

/// The amendment that gates Falcon keys: SHA-512Half of its name, the ID in
/// AlphaNet's `Amendments` entry (spec §E1).
#[test]
fn the_amendment_is_quantum_falcon() {
    assert_eq!(
        amendment_id(falcon::QUANTUM_FALCON).to_string(),
        "8D0892BD662880DCB4ADA5A4B5D42C8CB6773E9C2A88FBBE63CBAC55B8CDA72D"
    );
}

/// A falcon seed is an ordinary family seed (`Seed.cpp` is unchanged), so
/// the string does not say the key type.
#[test]
fn a_falcon_seed_is_a_family_seed() {
    // xrpl.js's fixture seed: entropy 00..0F.
    let text = "sp6JdwovBCsiwnMhXuvZGZtPUoGVj";
    let seed = Seed::from_base58_with_type(text, KeyType::Falcon).unwrap();
    assert_eq!(seed.key_type(), KeyType::Falcon);
    assert_eq!(
        seed.as_bytes(),
        &core::array::from_fn::<u8, 16, _>(|i| u8::try_from(i).unwrap())
    );
    assert_eq!(seed.to_base58().as_str(), text);
    assert_eq!(decode_seed(text).unwrap().1, KeyType::Secp256k1);
    assert!(matches!(
        Seed::from_base58_with_type("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r", KeyType::Falcon),
        Err(CoreError::InvalidSeed(_))
    ));
    // A generated falcon seed, written and read back, is the same key.
    let generated = Seed::generate_with_type(KeyType::Falcon);
    let written = generated.to_base58();
    assert!(written.starts_with('s') && !written.starts_with("sEd"));
    let again = Seed::from_base58_with_type(&written, KeyType::Falcon).unwrap();
    assert_eq!(
        again.derive_keypair().unwrap().public_key(),
        generated.derive_keypair().unwrap().public_key()
    );
    // The same 16 bytes are another key under every other type.
    let falcon = Keypair::from_seed(&seed).unwrap();
    for other in [KeyType::Secp256k1, KeyType::Ed25519, KeyType::Dilithium] {
        let keys = Keypair::from_seed(&Seed::from_bytes(*seed.as_bytes(), other)).unwrap();
        assert_ne!(keys.classic_address(), falcon.classic_address());
    }
}

/// The address is RIPEMD-160(SHA-256(all 897 bytes)), as for any key.
#[test]
fn the_account_id_hashes_the_whole_key() {
    use ripemd::{Digest as _, Ripemd160};
    use sha2::Sha256;
    let keys = falcon_keys([1; 16]);
    let id = Ripemd160::digest(Sha256::digest(keys.public_key()));
    assert_eq!(keys.account_id().as_bytes()[..], id[..]);
    assert_eq!(
        pq_key::signing_key_account_id(keys.public_key()),
        Some(*keys.account_id().as_bytes())
    );
}

/// `tokens.cpp:305-337`: every 897-byte public key gives a 1232-character
/// token and every 1281-byte secret key a 1756-character one, with fixed
/// first characters, for the keys this crate derives and for the extremes.
#[test]
fn falcon_key_tokens_have_fixed_lengths_and_prefixes() {
    let mut pairs: Vec<(Vec<u8>, Vec<u8>)> = (0u8..24)
        .map(|i| {
            let keys = falcon_keys([i; 16]);
            (keys.public_key().to_vec(), keys.private_key().to_vec())
        })
        .collect();
    for fill in [0x00, 0xFF] {
        let mut public_key = vec![fill; 897];
        public_key[0] = 0x09;
        let mut secret = vec![fill; 1281];
        secret[0] = 0x59;
        pairs.push((public_key, secret));
    }
    for (public_key, secret) in &pairs {
        for (kind, prefix) in [
            (KeyToken::NodePublic, "hf"),
            (KeyToken::AccountPublic, "ht"),
        ] {
            let token = encode_key_token(kind, public_key).unwrap();
            assert_eq!((token.len(), &token[..2]), (1232, prefix));
            assert_eq!(&*decode_key_token(kind, &token).unwrap(), public_key);
        }
        for (kind, prefix) in [
            (KeyToken::NodePrivate, "L9"),
            (KeyToken::AccountSecret, "ML"),
        ] {
            let token = encode_key_token(kind, secret).unwrap();
            assert_eq!((token.len(), &token[..2]), (1756, prefix));
            assert_eq!(&*decode_key_token(kind, &token).unwrap(), secret);
        }
    }
    // The secret key token alone gives the key pair.
    let keys = falcon_keys([7; 16]);
    let token = encode_key_token(KeyToken::AccountSecret, keys.private_key()).unwrap();
    let secret = decode_key_token(KeyToken::AccountSecret, &token).unwrap();
    let again = Keypair::from_private_key(KeyType::Falcon, &secret).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
}

/// An 897-byte public key that does not start 0x09 is no key, in a token or
/// as a signing key (`Falcon.cpp:240-246`).
#[test]
fn a_falcon_key_is_told_by_its_length_and_first_byte() {
    let keys = falcon_keys([2; 16]);
    let mut not_a_key = keys.public_key().to_vec();
    not_a_key[0] = 0x0A;
    assert!(matches!(
        encode_key_token(KeyToken::NodePublic, &not_a_key),
        Err(CoreError::ValidationError(_))
    ));
    assert!(!falcon::is_public_key(&not_a_key));
    assert!(verify_signing_data(&not_a_key, b"m", &[0x39; 666]).is_err());
    assert_eq!(pq_key::signing_key_account_id(&not_a_key), None);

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
    let liar = Claims(keys.clone(), not_a_key);
    assert!(matches!(
        sign_transaction(&payment(&keys), &liar),
        Err(CoreError::SigningKeyFailed(_))
    ));
    // The real key signs, and its signature verifies by the key's bytes alone.
    let signature = keys.sign_message(b"m").unwrap();
    assert!(verify_signing_data(keys.public_key(), b"m", &signature).unwrap());
}

/// An 897-byte `SigningPubKey` and a 666-byte `TxnSignature` are written
/// with the VL prefixes `C3 C0` and `C2 D9` (spec §D) and read back to the
/// same transaction; the signature is over the raw signing data.
#[test]
fn a_signed_transaction_round_trips_through_the_codec() {
    let keys = falcon_keys([4; 16]);
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert_eq!(encode_vl(897).unwrap(), [0xC3, 0xC0]);
    assert_eq!(encode_vl(666).unwrap(), [0xC2, 0xD9]);

    let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
    assert_eq!(
        (signature.len(), signature[0]),
        (falcon::SIGNATURE_LEN, 0x39)
    );
    let blob = encode_transaction_json(&signed).unwrap();
    assert!(contains(
        &blob,
        &field(0x73, [0xC3, 0xC0], keys.public_key())
    ));
    assert!(contains(&blob, &field(0x74, [0xC2, 0xD9], &signature)));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), signed);

    let data = encode_for_signing(&signed).unwrap();
    assert!(data.starts_with(b"STX\0"));
    assert!(falcon::verify(keys.public_key(), &data, &signature).unwrap());
    assert!(!falcon::verify(keys.public_key(), &sha512_half(&data), &signature).unwrap());
}

/// Randomized signing: one transaction signed twice gives two signatures, two
/// blobs and two transaction IDs; each verifies.
#[test]
fn randomized_signatures_differ_and_each_verifies() {
    let keys = falcon_keys([5; 16]);
    let tx = payment(&keys);
    let one = sign_transaction(&tx, &keys).unwrap();
    let two = sign_transaction(&tx, &keys).unwrap();
    assert_ne!(one["TxnSignature"], two["TxnSignature"]);
    let id = |t: &serde_json::Value| transaction_id(&encode_transaction_json(t).unwrap());
    assert_ne!(id(&one), id(&two));
    assert!(verify_transaction(&one).unwrap());
    assert!(verify_transaction(&two).unwrap());
    // A changed field fails.
    let mut changed = one.clone();
    changed["Fee"] = json!("13");
    assert!(!verify_transaction(&changed).unwrap());
}

/// A falcon signer among the multi-signers signs the raw `SMT\0` data (with
/// its account ID), beside an Ed25519 and an ML-DSA-44 signer.
#[test]
fn multisigning_with_a_falcon_signer() {
    let pq = falcon_keys([6; 16]);
    let ed =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    let ml = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Dilithium)).unwrap();
    let tx = json!({"TransactionType": "AccountSet",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "48", "Sequence": 1,
        "SigningPubKey": ""});
    let mut signers: Vec<_> = [&pq, &ed, &ml]
        .iter()
        .map(|k| sign_for_multisigning(&tx, &k.classic_address(), *k).unwrap())
        .collect();
    let data = encode_for_multisigning(&tx, &pq.classic_address()).unwrap();
    assert!(data.starts_with(b"SMT\0"));
    let signature = hex::decode(&signers[0].txn_signature).unwrap();
    assert!(falcon::verify(pq.public_key(), &data, &signature).unwrap());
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
    let keys = falcon_keys([7; 16]);
    let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    let public_key = hex::encode_upper(keys.public_key());
    let claim = sign_payment_channel_claim(channel, 1_000_000, &keys).unwrap();
    assert_eq!(claim.len(), 2 * falcon::SIGNATURE_LEN);
    assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &public_key).unwrap());
    assert!(!verify_payment_channel_claim(channel, 1_000_001, &claim, &public_key).unwrap());
    let mut data = b"CLM\0".to_vec();
    data.extend_from_slice(&hex::decode(channel).unwrap());
    data.extend_from_slice(&1_000_000u64.to_be_bytes());
    assert!(falcon::verify(keys.public_key(), &data, &hex::decode(&claim).unwrap()).unwrap());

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
    assert!(falcon::verify(keys.public_key(), &data, &signature).unwrap());
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    assert!(batch::verify_batch_signers(&tx).unwrap());
}

/// A `LoanSet` counterparty (`CPT\0`) and a sponsor (`SPN\0`) sign with a
/// falcon key, over the raw data under the current rules.
#[test]
fn counterparty_and_sponsor_signatures() {
    let alice =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    let bob = falcon_keys([8; 16]);
    let rules = SigningRules::Current;

    let loan_set = json!({"TransactionType": "LoanSet", "Account": alice.classic_address(),
        "LoanBrokerID": "92230C14371FE613C3080DE0C78FDC76EF39078722D592DBFF89E6B59115F3B6",
        "PrincipalRequested": "1000000", "Sequence": 7, "Fee": "20",
        "SigningPubKey": hex::encode_upper(alice.public_key())});
    let approved = loan::sign_as_counterparty(&loan_set, &bob, rules).unwrap();
    assert!(loan::verify_counterparty_signature(&approved, rules).unwrap());
    let data = loan::counterparty_signing_data(&approved, rules).unwrap();
    assert!(data.starts_with(b"CPT\0"));
    let signature = hex::decode(
        approved["CounterpartySignature"]["TxnSignature"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(falcon::verify(bob.public_key(), &data, &signature).unwrap());
    let signed = sign_transaction(&approved, &alice).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let mut changed = approved.clone();
    changed["PrincipalRequested"] = json!("2000000");
    assert!(!loan::verify_counterparty_signature(&changed, rules).unwrap());

    let account_set = json!({"TransactionType": "AccountSet", "Account": alice.classic_address(),
        "Sponsor": bob.classic_address(), "Fee": "10", "Sequence": 3,
        "SigningPubKey": hex::encode_upper(alice.public_key())});
    let cosigned = sponsor::sign_as_sponsor(&account_set, &bob, rules).unwrap();
    assert!(sponsor::verify_sponsor_signature(&cosigned, rules).unwrap());
    let data = sponsor::sponsor_signing_data(&cosigned, rules).unwrap();
    assert!(data.starts_with(b"SPN\0"));
    let mut changed = cosigned.clone();
    changed["Fee"] = json!("11");
    assert!(!sponsor::verify_sponsor_signature(&changed, rules).unwrap());
}

/// Manifests with falcon keys: both keys sign the raw `MAN\0` data. Two
/// Falcon keys make a 3,144-byte manifest, 3,168 with a 22-byte `Domain` —
/// exactly the sizes of AlphaNet's publisher and validator manifests (spec
/// §E4) — and a classical master over a Falcon signing key 1,676-1,684.
#[test]
fn manifests_with_falcon_keys() {
    let master = falcon_keys([10; 16]);
    let signing = falcon_keys([11; 16]);
    let bare = manifest::sign_manifest(&master, &signing, 1, None).unwrap();
    assert_eq!(bare.len(), 3144);
    assert!(manifest::verify_manifest(&bare).unwrap());
    let with_domain =
        manifest::sign_manifest(&master, &signing, 2, Some("xrpl.vnode1.transia.co")).unwrap();
    assert_eq!(with_domain.len(), 3168);
    assert!(manifest::verify_manifest(&with_domain).unwrap());

    let ed = Keypair::from_seed(&Seed::from_bytes([12; 16], KeyType::Ed25519)).unwrap();
    assert_eq!(
        manifest::sign_manifest(&ed, &signing, 1, None)
            .unwrap()
            .len(),
        1676
    );
    let secp = Keypair::from_seed(&Seed::from_bytes([12; 16], KeyType::Secp256k1)).unwrap();
    let secp_master = manifest::sign_manifest(&secp, &signing, 1, None).unwrap();
    assert!(
        (1682..=1684).contains(&secp_master.len()),
        "{}",
        secp_master.len()
    );
    assert!(manifest::verify_manifest(&secp_master).unwrap());

    // The master's signature covers the signing key: change one byte of it.
    let mut damaged = with_domain.clone();
    let at = damaged.len() / 2;
    damaged[at] ^= 1;
    assert!(!manifest::verify_manifest(&damaged).unwrap_or(false));
    // A Falcon master revokes itself.
    let revocation = manifest::revoke_master_key(&master).unwrap();
    assert!(manifest::verify_manifest(&revocation).unwrap());
}

/// Validations, proposals and the handshake sign their 32-byte digest as the
/// message (`FalconAlgorithm.cpp:63-74`).
#[test]
fn digests_sign_as_the_message() {
    let keys = falcon_keys([13; 16]);
    let fields = b"VAL\0...the validation's fields...";
    let digest = sha512_half(fields);
    let signature = falcon::sign_digest(keys.private_key(), &digest).unwrap();
    assert!(falcon::verify_digest(keys.public_key(), &digest, &signature).unwrap());
    assert!(falcon::verify(keys.public_key(), &digest, &signature).unwrap());
    assert!(!falcon::verify(keys.public_key(), fields, &signature).unwrap());
    assert!(!falcon::verify_digest(keys.public_key(), &sha512_half(b"other"), &signature).unwrap());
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

/// A remote falcon key is checked like any other: one that signs the digest
/// where it should sign the data is refused before anything is sent.
#[test]
fn a_remote_falcon_key_is_checked() {
    struct DigestSigner(Keypair);
    impl AsyncSigningKey for DigestSigner {
        fn public_key(&self) -> &[u8] {
            self.0.public_key()
        }
        async fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            falcon::sign_digest(self.0.private_key(), &sha512_half(data))
        }
    }
    let keys = falcon_keys([14; 16]);
    let tx = payment(&keys);
    let signed = block_on(sign_transaction_async(&tx, &keys)).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert!(matches!(
        block_on(sign_transaction_async(&tx, &DigestSigner(keys.clone()))),
        Err(CoreError::SigningKeyFailed(_))
    ));
}

#[test]
fn a_falcon_key_pair_never_shows_its_secret() {
    let keys = falcon_keys([15; 16]);
    let debug = format!("{keys:?}");
    assert!(
        debug.contains("REDACTED") && debug.contains("Falcon"),
        "{debug}"
    );
    let secret = hex::encode_upper(keys.private_key());
    for start in (2..secret.len() - 16).step_by(160) {
        assert!(!debug.contains(&secret[start..start + 16]), "{debug}");
    }
    assert_eq!(
        format!("{:?}", Seed::from_bytes([9; 16], KeyType::Falcon)),
        r#"Seed { key_type: Falcon, bytes: "[REDACTED]" }"#
    );
    // From its secret key alone, the same key pair; a damaged one is refused.
    let again = Keypair::from_private_key(KeyType::Falcon, keys.private_key()).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    let mut damaged = keys.private_key().to_vec();
    damaged[0] = 0x58;
    assert!(matches!(
        Keypair::from_private_key(KeyType::Falcon, &damaged),
        Err(CoreError::SigningFailed(_))
    ));
    assert!(matches!(
        Keypair::from_private_key(KeyType::Falcon, &damaged[..32]),
        Err(CoreError::InvalidKeyLength {
            expected: 1281,
            got: 32
        })
    ));
}

/// No branch gives Falcon a key form, account reference or validator
/// reference (spec §B): each of them refuses a Falcon key.
#[test]
fn falcon_has_no_reference_forms() {
    let keys = falcon_keys([16; 16]);
    assert!(pq_key::key_form(keys.public_key()).is_err());
    assert!(pq_key::key_id(keys.public_key()).is_err());
    assert!(pq_key::validator_reference(keys.public_key()).is_err());
    assert!(AccountReference::new(keys.clone()).is_err());
    // Its signing key in a transaction is the full 897 bytes.
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert_eq!(
        signed["SigningPubKey"].as_str().unwrap().len(),
        2 * falcon::PUBLIC_KEY_LEN
    );
}
