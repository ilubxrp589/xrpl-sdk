//! ML-DSA-44 ("dilithium") keys and key tokens (the `pq` feature), checked
//! against XRPLF's `rippled` `xrplf/quantum` branch at `ee54310ad4`:
//!
//! - `tests/vectors/dilithium_keys_rippled.json`: the 95 seeds of
//!   `SecretKey_test.cpp`'s `kDilithiumTestVectors`, and its known answer
//!   for the "masterpassphrase" seed;
//! - `tests/vectors/key_tokens_rippled.json`: the base58 key tokens
//!   `Seed_test.cpp` expects for that seed, for all three key types.
//!
//! And against a second ML-DSA implementation, `fips204`: the keys `ml-dsa`
//! derives for 2,000 random seeds are byte for byte the keys `fips204`
//! derives.
//!
//! Then signing with these keys as that branch signs: transactions,
//! multi-signatures, `Batch` signatures and payment channel claims over
//! their raw signing data; hedged, so two signatures differ; and the
//! 1312-byte key and 2420-byte signature through the codec. (The NIST
//! vectors, xrpl.js's xrpld-made fixture and the forgery checks are in
//! `dilithium_nist.rs`, `dilithium_xrpljs.rs` and `dilithium_forgeries.rs`.)

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use sha2::{Digest, Sha512};
use xrpl_core::address::{
    decode_account_id, decode_key_token, decode_seed, encode_key_token, KeyToken, MAX_KEY_TOKEN_LEN,
};
use xrpl_core::codec::{
    decode_transaction_binary, encode_for_multisigning, encode_for_signing,
    encode_transaction_json, encode_vl,
};
use xrpl_core::crypto::{
    dilithium, ed25519, sha512_half, sign_for_multisigning, sign_payment_channel_claim,
    sign_transaction, sign_transaction_async, verify_payment_channel_claim, verify_signing_data,
    verify_transaction, AsyncSigningKey, KeyType, Keypair, Seed,
};
use xrpl_core::hashes::transaction_id;
use xrpl_core::transaction::batch;
use xrpl_core::CoreError;

fn keys_file() -> serde_json::Value {
    serde_json::from_str(include_str!("vectors/dilithium_keys_rippled.json")).unwrap()
}

fn tokens_file() -> serde_json::Value {
    serde_json::from_str(include_str!("vectors/key_tokens_rippled.json")).unwrap()
}

fn text<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

/// `rippled`'s `generateSeed(passphrase)`: the first 16 bytes of
/// SHA-512Half of the passphrase.
fn seed_from_passphrase(passphrase: &str) -> [u8; 16] {
    let mut seed = [0u8; 16];
    seed.copy_from_slice(&sha512_half(passphrase.as_bytes())[..16]);
    seed
}

fn dilithium_keys(seed: [u8; 16]) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Dilithium)).unwrap()
}

/// `SecretKey_test.cpp:404-421`: the FIPS 204 known answer, and the
/// address and node ID `Seed_test.cpp` gives the same key.
#[test]
fn masterpassphrase_matches_rippled() {
    let file = keys_file();
    let answer = &file["known_answer"];
    let seed = seed_from_passphrase(text(answer, "passphrase"));
    // rippled's genesis seed.
    let tokens = tokens_file();
    let (genesis, _) = decode_seed(text(&tokens, "seed")).unwrap();
    assert_eq!(seed, genesis);

    let keys = dilithium_keys(seed);
    assert_eq!(keys.key_type(), KeyType::Dilithium);
    assert_eq!(keys.public_key().len(), 1312);
    assert_eq!(keys.private_key().len(), 2560);
    assert_eq!(
        hex::encode_upper(sha512_half(keys.public_key())),
        text(answer, "public_key_sha512_half")
    );
    assert_eq!(
        hex::encode_upper(sha512_half(keys.private_key())),
        text(answer, "secret_key_sha512_half")
    );

    let dilithium = &tokens["dilithium"];
    assert_eq!(keys.classic_address(), text(dilithium, "address"));
    assert_eq!(keys.classic_address(), "rajLbcNJhGJGb8BsGMaaGBzRMvhgja9oZB");
    // calcNodeID and calcAccountID are the same hash of the same key.
    assert_eq!(
        hex::encode_upper(keys.account_id().as_bytes()),
        text(dilithium, "node_id")
    );
    assert_eq!(
        hex::encode_upper(decode_account_id(text(dilithium, "address")).unwrap()),
        text(dilithium, "node_id")
    );
}

/// All 95 `kDilithiumTestVectors`: seed → SHA-512Half of the public and
/// secret keys, and the address.
#[test]
fn all_95_rippled_seed_vectors_match() {
    let file = keys_file();
    assert_eq!(
        text(&file, "commit"),
        "ee54310ad4ff3f811bec815efcdf91fb4b2ca420"
    );
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 95);
    let mut matched = 0;
    for case in cases {
        let seed_hex = text(case, "seed_hex");
        let seed: [u8; 16] = hex::decode(seed_hex).unwrap().try_into().unwrap();
        let keys = dilithium_keys(seed);
        assert_eq!(
            hex::encode_upper(sha512_half(keys.public_key())),
            text(case, "public_key_sha512_half"),
            "public key, seed {seed_hex}"
        );
        assert_eq!(
            hex::encode_upper(sha512_half(keys.private_key())),
            text(case, "secret_key_sha512_half"),
            "secret key, seed {seed_hex}"
        );
        assert_eq!(
            keys.classic_address(),
            text(case, "address"),
            "address, seed {seed_hex}"
        );
        // The secret key alone gives the same public key.
        let again = Keypair::from_private_key(KeyType::Dilithium, keys.private_key()).unwrap();
        assert_eq!(again.public_key(), keys.public_key(), "seed {seed_hex}");
        matched += 1;
    }
    assert_eq!(matched, 95);
}

/// `ml-dsa` (what the SDK uses) and `fips204` (an independent
/// implementation) give byte-identical keys for 2,000 random seeds.
#[test]
fn ml_dsa_and_fips204_derive_the_same_keys_for_2000_random_seeds() {
    use fips204::traits::{KeyGen, SerDes};
    use rand::Rng;
    let mut rng = rand::rng();
    let mut agreed = 0;
    for _ in 0..2000 {
        let mut seed = [0u8; 16];
        rng.fill_bytes(&mut seed);
        let (secret, public_key) = dilithium::derive_keypair(&seed).unwrap();
        // xi computed here directly, not by the SDK.
        let digest = Sha512::digest(seed);
        let xi: [u8; 32] = digest[..32].try_into().unwrap();
        let (pk, sk) = fips204::ml_dsa_44::KG::keygen_from_seed(&xi);
        let seed_hex = hex::encode_upper(seed);
        assert_eq!(public_key, pk.into_bytes(), "public key, seed {seed_hex}");
        assert_eq!(*secret, sk.into_bytes(), "secret key, seed {seed_hex}");
        agreed += 1;
    }
    assert_eq!(agreed, 2000);
}

/// The four dilithium key tokens of `Seed_test.cpp`, decoded and encoded
/// back byte for byte, against the keys the SDK derives.
#[test]
fn dilithium_key_tokens_match_rippled_both_ways() {
    let tokens = tokens_file();
    let dilithium = &tokens["dilithium"];
    let (seed, _) = decode_seed(text(&tokens, "seed")).unwrap();
    let keys = dilithium_keys(seed);

    for (kind, name, key, len, first) in [
        (
            KeyToken::NodePublic,
            "node_public",
            keys.public_key(),
            1799,
            "p9V3Cb",
        ),
        (
            KeyToken::AccountPublic,
            "account_public",
            keys.public_key(),
            1799,
            "pRCwJ1",
        ),
        (
            KeyToken::NodePrivate,
            "node_private",
            keys.private_key(),
            3503,
            "a",
        ),
        (
            KeyToken::AccountSecret,
            "account_secret",
            keys.private_key(),
            3503,
            "a",
        ),
    ] {
        let token = text(dilithium, name);
        assert_eq!(token.len(), len, "{name}");
        assert!(token.starts_with(first), "{name}");
        // Token → bytes.
        let decoded = decode_key_token(kind, token).unwrap();
        assert_eq!(decoded.as_slice(), key, "{name}");
        // Bytes → token.
        assert_eq!(
            encode_key_token(kind, key).unwrap().as_str(),
            token,
            "{name}"
        );
    }

    // The secret key token alone gives the key pair.
    let secret =
        decode_key_token(KeyToken::AccountSecret, text(dilithium, "account_secret")).unwrap();
    let again = Keypair::from_private_key(KeyType::Dilithium, &secret).unwrap();
    assert_eq!(again.public_key(), keys.public_key());
    assert_eq!(again.classic_address(), text(dilithium, "address"));
}

/// The secp256k1 and Ed25519 key tokens of `Seed_test.cpp` read and write
/// the same way: the same decoder, today's 33- and 32-byte keys.
#[test]
fn classic_key_tokens_match_rippled_both_ways() {
    let tokens = tokens_file();
    let (seed, _) = decode_seed(text(&tokens, "seed")).unwrap();
    for (name, key_type) in [
        ("secp256k1", KeyType::Secp256k1),
        ("ed25519", KeyType::Ed25519),
    ] {
        let expected = &tokens["classic"][name];
        let account = Keypair::from_seed(&Seed::from_bytes(seed, key_type)).unwrap();
        assert_eq!(account.classic_address(), text(expected, "address"));
        for (kind, field, len) in [
            (KeyToken::NodePublic, "node_public", 33),
            (KeyToken::NodePrivate, "node_private", 32),
            (KeyToken::AccountPublic, "account_public", 33),
            (KeyToken::AccountSecret, "account_secret", 32),
        ] {
            let token = text(expected, field);
            let key = decode_key_token(kind, token).unwrap();
            assert_eq!(key.len(), len, "{name} {field}");
            assert_eq!(
                encode_key_token(kind, &key).unwrap().as_str(),
                token,
                "{name} {field}"
            );
        }
        let public =
            decode_key_token(KeyToken::AccountPublic, text(expected, "account_public")).unwrap();
        let secret =
            decode_key_token(KeyToken::AccountSecret, text(expected, "account_secret")).unwrap();
        assert_eq!(public.as_slice(), account.public_key(), "{name}");
        assert_eq!(secret.as_slice(), account.private_key(), "{name}");
        let node = decode_key_token(KeyToken::NodePublic, text(expected, "node_public")).unwrap();
        assert_eq!(
            hex::encode_upper(xrpl_core::crypto::signing::public_key_to_account_id(&node)),
            text(expected, "node_id"),
            "{name}"
        );
    }
    // An Ed25519 node key is the account key (no root/account split).
    let ed = &tokens["classic"]["ed25519"];
    let (secret, public_key) = ed25519::derive_keypair(&seed).unwrap();
    assert_eq!(
        *decode_key_token(KeyToken::NodePrivate, text(ed, "node_private")).unwrap(),
        *secret
    );
    assert_eq!(
        *decode_key_token(KeyToken::NodePublic, text(ed, "node_public")).unwrap(),
        public_key
    );
}

/// Any 1312-byte public key gives 1799 characters starting `p`; any
/// 2560-byte secret key 3503 starting `a`; each decodes back to itself.
#[test]
fn every_dilithium_sized_key_gives_tokens_of_fixed_length() {
    use rand::Rng;
    let mut rng = rand::rng();
    let mut keys: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (vec![0x00; 1312], vec![0x00; 2560]),
        (vec![0xFF; 1312], vec![0xFF; 2560]),
    ];
    for _ in 0..50 {
        let mut public_key = vec![0u8; 1312];
        let mut secret = vec![0u8; 2560];
        rng.fill_bytes(&mut public_key);
        rng.fill_bytes(&mut secret);
        keys.push((public_key, secret));
    }
    for (public_key, secret) in &keys {
        for kind in [KeyToken::NodePublic, KeyToken::AccountPublic] {
            let token = encode_key_token(kind, public_key).unwrap();
            assert_eq!(token.len(), 1799);
            assert!(token.starts_with('p'));
            assert_eq!(&*decode_key_token(kind, &token).unwrap(), public_key);
        }
        for kind in [KeyToken::NodePrivate, KeyToken::AccountSecret] {
            let token = encode_key_token(kind, secret).unwrap();
            assert_eq!(token.len(), 3503);
            assert!(token.starts_with('a'));
            assert_eq!(&*decode_key_token(kind, &token).unwrap(), secret);
        }
    }
}

/// The longer limits are the key tokens' alone (1799 characters for a
/// public key token, 3503 for a secret one, `rippled`'s `maxTokenChars`
/// since XRPLF's 53cb46c3d7): every other base58 value keeps its limit of
/// 128 characters.
#[test]
fn only_key_tokens_read_past_128_characters() {
    let tokens = tokens_file();
    let long_public = text(&tokens["dilithium"], "account_public");
    // Today's decoders refuse it before decoding, as before.
    for err in [
        decode_account_id(long_public).unwrap_err(),
        xrpl_core::address::decode_x_address(long_public).unwrap_err(),
    ] {
        assert!(
            matches!(&err, CoreError::InvalidBase58(m) if m == "longer than 128 characters"),
            "{err}"
        );
    }
    assert!(decode_seed(long_public).is_err());
    assert!(Seed::from_base58(long_public).is_err());

    // A key token is read up to its kind's limit, and not beyond.
    assert_eq!(MAX_KEY_TOKEN_LEN, 3503);
    for (kind, limit) in [
        (KeyToken::NodePublic, 1799),
        (KeyToken::NodePrivate, 3503),
        // With `mldsa65`, an AccountPublic token holds a 1952-byte key too.
        (
            KeyToken::AccountPublic,
            if cfg!(feature = "mldsa65") {
                2673
            } else {
                1799
            },
        ),
        (KeyToken::AccountSecret, 3503),
    ] {
        assert_eq!(kind.max_len(), limit);
        let at_limit = decode_key_token(kind, &"p".repeat(limit)).unwrap_err();
        assert!(
            !at_limit.to_string().contains(&limit.to_string()),
            "{at_limit}"
        );
        let over = decode_key_token(kind, &"p".repeat(limit + 1)).unwrap_err();
        assert!(
            matches!(&over, CoreError::InvalidBase58(m) if m.contains(&limit.to_string())),
            "{over}"
        );
    }
    // The longest real tokens still decode: every Dilithium token in the file
    // is exactly at its kind's limit (1799; with `mldsa65` an AccountPublic
    // token may be longer, and the Dilithium one is still 1799).
    let dilithium = &tokens["dilithium"];
    for (kind, name) in [
        (KeyToken::NodePublic, "node_public"),
        (KeyToken::AccountPublic, "account_public"),
    ] {
        let token = text(dilithium, name);
        assert_eq!(token.len(), 1799, "{name}");
        assert!(token.len() <= kind.max_len(), "{name}");
        assert!(decode_key_token(kind, token).is_ok(), "{name}");
    }
}

#[test]
fn a_token_of_another_kind_or_a_damaged_token_is_refused() {
    let tokens = tokens_file();
    let dilithium = &tokens["dilithium"];
    let public = text(dilithium, "node_public");
    assert!(matches!(
        decode_key_token(KeyToken::AccountPublic, public),
        Err(CoreError::InvalidAddress(_))
    ));
    // A typo breaks the checksum.
    let last = public.chars().last().unwrap();
    let typo = format!(
        "{}{}",
        &public[..public.len() - 1],
        if last == 'z' { 'y' } else { 'z' }
    );
    assert!(matches!(
        decode_key_token(KeyToken::NodePublic, &typo),
        Err(CoreError::InvalidChecksum { .. })
    ));
    // A public key token is not a secret key token, nor the reverse.
    assert!(decode_key_token(KeyToken::NodePrivate, public).is_err());
    assert!(decode_key_token(KeyToken::NodePublic, text(dilithium, "node_private")).is_err());
    // A key of a length no key has is refused both ways.
    assert!(encode_key_token(KeyToken::NodePublic, &[0x02; 1311]).is_err());
    assert!(encode_key_token(KeyToken::AccountSecret, &[1; 2559]).is_err());
    assert!(encode_key_token(KeyToken::AccountPublic, &[0x04; 33]).is_err());
}

/// An error about a secret key token holds no character of it, and no
/// checksum computed from it.
#[test]
fn secret_token_errors_carry_no_part_of_the_secret() {
    let tokens = tokens_file();
    let secret = text(&tokens["dilithium"], "account_secret");
    let n = secret.len();
    let bad_char = format!("{}0{}", &secret[..10], &secret[11..]);
    let typo = format!(
        "{}{}",
        &secret[..n - 1],
        if secret.ends_with('z') { 'y' } else { 'z' }
    );
    for (bad, why) in [
        (bad_char.as_str(), "not base58"),
        (typo.as_str(), "checksum"),
        ("", "wrong length"),
        (
            text(&tokens["dilithium"], "node_private"),
            "wrong version byte",
        ),
    ] {
        let message = decode_key_token(KeyToken::AccountSecret, bad)
            .unwrap_err()
            .to_string();
        assert!(message.contains(why), "{message}");
        assert!(
            !message.contains(&secret[..6]) && !message.contains('['),
            "{message}"
        );
    }
}

#[test]
fn a_dilithium_seed_is_a_family_seed() {
    let seed =
        Seed::from_base58_with_type("snoPBrXtMeMyMHUVTgbuqAfg1SUTb", KeyType::Dilithium).unwrap();
    assert_eq!(seed.key_type(), KeyType::Dilithium);
    assert_eq!(seed.to_base58().as_str(), "snoPBrXtMeMyMHUVTgbuqAfg1SUTb");
    // Read without the key type, the string is secp256k1: it does not say.
    assert_eq!(
        Seed::from_base58("snoPBrXtMeMyMHUVTgbuqAfg1SUTb")
            .unwrap()
            .key_type(),
        KeyType::Secp256k1
    );
    // A family seed derives any key type; an Ed25519 seed only Ed25519.
    for key_type in [KeyType::Secp256k1, KeyType::Ed25519, KeyType::Dilithium] {
        assert_eq!(
            Seed::from_base58_with_type("snoPBrXtMeMyMHUVTgbuqAfg1SUTb", key_type)
                .unwrap()
                .key_type(),
            key_type
        );
    }
    let ed = "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r";
    assert!(Seed::from_base58_with_type(ed, KeyType::Ed25519).is_ok());
    for key_type in [KeyType::Secp256k1, KeyType::Dilithium] {
        assert!(matches!(
            Seed::from_base58_with_type(ed, key_type),
            Err(CoreError::InvalidSeed(_))
        ));
    }
    // A generated dilithium seed, written and read back, is the same key.
    let generated = Seed::generate_with_type(KeyType::Dilithium);
    let text = generated.to_base58();
    assert!(text.starts_with('s') && !text.starts_with("sEd"));
    let again = Seed::from_base58_with_type(&text, KeyType::Dilithium).unwrap();
    assert_eq!(
        again.derive_keypair().unwrap().public_key(),
        generated.derive_keypair().unwrap().public_key()
    );
}

#[test]
fn key_type_dilithium_reads_and_writes_as_rippled_does() {
    assert_eq!("dilithium".parse::<KeyType>().unwrap(), KeyType::Dilithium);
    assert_eq!("Dilithium".parse::<KeyType>().unwrap(), KeyType::Dilithium);
    assert_eq!(KeyType::Dilithium.to_string(), "dilithium");
    assert_eq!(
        serde_json::to_value(KeyType::Dilithium).unwrap(),
        serde_json::json!("dilithium")
    );
    assert_eq!(
        serde_json::from_value::<KeyType>(serde_json::json!("dilithium")).unwrap(),
        KeyType::Dilithium
    );
    let err = "rsa".parse::<KeyType>().unwrap_err().to_string();
    assert!(err.contains("\"dilithium\""), "{err}");
}

#[test]
fn a_dilithium_key_pair_never_shows_its_secret() {
    let keys = dilithium_keys([9; 16]);
    let debug = format!("{keys:?}");
    assert!(debug.contains("REDACTED"), "{debug}");
    assert!(debug.contains("Dilithium"), "{debug}");
    let secret = hex::encode_upper(keys.private_key());
    // Any 16 hex digits of the secret key past rho (its first 32 bytes,
    // which are also the public key's first 32) would be a leak.
    for start in (64..secret.len() - 16).step_by(256) {
        assert!(!debug.contains(&secret[start..start + 16]), "{debug}");
    }
    let seed = Seed::from_bytes([9; 16], KeyType::Dilithium);
    assert_eq!(
        format!("{seed:?}"),
        r#"Seed { key_type: Dilithium, bytes: "[REDACTED]" }"#
    );
}

fn payment(keys: &Keypair) -> serde_json::Value {
    serde_json::json!({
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

/// Task 5: a 1312-byte `SigningPubKey` and a 2420-byte `TxnSignature` are
/// written with the VL prefixes `C5 5F` and `C9 B3` (`73C55F…`, `74C9B3…`
/// in xrpl.js's `dilithium.json`) and read back to the same transaction.
#[test]
fn a_signed_transaction_round_trips_through_the_codec() {
    let keys = dilithium_keys([4; 16]);
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    assert_eq!(encode_vl(1312).unwrap(), [0xC5, 0x5F]);
    assert_eq!(encode_vl(2420).unwrap(), [0xC9, 0xB3]);

    let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
    assert_eq!(signature.len(), dilithium::SIGNATURE_LEN);
    let blob = encode_transaction_json(&signed).unwrap();
    assert!(contains(
        &blob,
        &field(0x73, [0xC5, 0x5F], keys.public_key())
    ));
    assert!(contains(&blob, &field(0x74, [0xC9, 0xB3], &signature)));
    assert_eq!(decode_transaction_binary(&blob).unwrap(), signed);

    // The signature is over the raw signing data (STX\0 and the fields),
    // not a hash of it.
    let data = encode_for_signing(&signed).unwrap();
    assert!(data.starts_with(b"STX\0"));
    assert!(dilithium::verify(keys.public_key(), &data, &signature).unwrap());
    assert!(!dilithium::verify(keys.public_key(), &sha512_half(&data), &signature).unwrap());
}

/// Hedged signing: signing one transaction twice gives two signatures, so
/// two blobs and two transaction IDs; each verifies.
#[test]
fn hedged_signatures_differ_and_each_verifies() {
    let keys = dilithium_keys([5; 16]);
    let tx = payment(&keys);
    let one = sign_transaction(&tx, &keys).unwrap();
    let two = sign_transaction(&tx, &keys).unwrap();
    assert_ne!(one["TxnSignature"], two["TxnSignature"]);
    assert_eq!(one["SigningPubKey"], two["SigningPubKey"]);
    let id = |t: &serde_json::Value| transaction_id(&encode_transaction_json(t).unwrap());
    assert_ne!(id(&one), id(&two));
    assert!(verify_transaction(&one).unwrap());
    assert!(verify_transaction(&two).unwrap());
}

/// A dilithium signer among the multi-signers: it signs the raw `SMT\0`
/// multi-signing data, and the transaction verifies with it and an Ed25519
/// signer; a changed field fails both.
#[test]
fn multisigning_with_a_dilithium_signer() {
    let pq = dilithium_keys([6; 16]);
    let ed =
        Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap()).unwrap();
    let tx = serde_json::json!({"TransactionType": "AccountSet",
        "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "36", "Sequence": 1,
        "SigningPubKey": ""});
    let mut signers = [
        sign_for_multisigning(&tx, &pq.classic_address(), &pq).unwrap(),
        sign_for_multisigning(&tx, &ed.classic_address(), &ed).unwrap(),
    ];
    let pq_signer = &signers[0];
    let data = encode_for_multisigning(&tx, &pq.classic_address()).unwrap();
    assert!(data.starts_with(b"SMT\0"));
    let signature = hex::decode(&pq_signer.txn_signature).unwrap();
    assert!(dilithium::verify(pq.public_key(), &data, &signature).unwrap());
    signers.sort_by_key(|s| decode_account_id(&s.account).unwrap());
    let mut multisigned = tx.clone();
    multisigned["Signers"] = serde_json::json!(signers
        .iter()
        .map(|s| serde_json::json!({"Signer": s}))
        .collect::<Vec<_>>());
    assert!(verify_transaction(&multisigned).unwrap());
    multisigned["Fee"] = serde_json::json!("37");
    assert!(!verify_transaction(&multisigned).unwrap());
}

/// Payment channel claims (`CLM\0`) and `Batch` signatures sign their raw
/// bytes too, through the same key.
#[test]
fn claims_and_batch_signatures_sign_raw_bytes() {
    let keys = dilithium_keys([7; 16]);
    let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    let public_key = hex::encode_upper(keys.public_key());
    let claim = sign_payment_channel_claim(channel, 1_000_000, &keys).unwrap();
    assert_eq!(claim.len(), 2 * dilithium::SIGNATURE_LEN);
    assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &public_key).unwrap());
    assert!(!verify_payment_channel_claim(channel, 1_000_001, &claim, &public_key).unwrap());

    let other = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    let me = keys.classic_address();
    let inner = |from: &str, to: &str, seq: u32| {
        serde_json::json!({"RawTransaction": batch::inner_transaction(&serde_json::json!({
            "TransactionType": "Payment", "Account": from, "Destination": to,
            "Amount": "1000", "Sequence": seq})).unwrap()})
    };
    let mut tx = serde_json::json!({"TransactionType": "Batch", "Account": other,
        "Sequence": 10, "Flags": 0x0001_0000, "Fee": "100",
        "RawTransactions": [inner(other, &me, 11), inner(&me, other, 4)]});
    let signer = batch::sign_batch(&tx, &keys).unwrap();
    let signature = hex::decode(signer.txn_signature.as_deref().unwrap()).unwrap();
    // What a batch signer signs: the batch signing data, then the signer's
    // account ID (as `sign_batch_as` builds it).
    let mut data = batch::batch_signing_data(&tx).unwrap();
    data.extend_from_slice(keys.account_id().as_bytes());
    assert!(data.starts_with(b"BCH\0"));
    assert!(dilithium::verify(keys.public_key(), &data, &signature).unwrap());
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    assert!(batch::verify_batch_signers(&tx).unwrap());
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

/// A remote dilithium key is checked like any other: one that signs the
/// digest where it should sign the data is refused before anything is sent.
#[test]
fn a_remote_dilithium_key_is_checked() {
    struct DigestSigner(Keypair);
    impl AsyncSigningKey for DigestSigner {
        fn public_key(&self) -> &[u8] {
            self.0.public_key()
        }
        async fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            dilithium::sign_digest(self.0.private_key(), &sha512_half(data))
        }
    }
    let keys = dilithium_keys([8; 16]);
    let tx = payment(&keys);
    let signed = block_on(sign_transaction_async(&tx, &keys)).unwrap();
    assert!(verify_transaction(&signed).unwrap());
    let wrong = DigestSigner(keys.clone());
    assert!(matches!(
        block_on(sign_transaction_async(&tx, &wrong)),
        Err(CoreError::SigningKeyFailed(_))
    ));
}

/// The key type is read from the key's length, as `rippled`'s
/// `publicKeyType` does: a 1312-byte key whose first byte is 0xED (one in
/// 256 are) is ML-DSA-44, not Ed25519.
#[test]
fn a_dilithium_key_is_told_by_its_length_not_its_first_byte() {
    let keys = (0u16..4096)
        .map(|i| {
            let mut seed = [0u8; 16];
            seed[..2].copy_from_slice(&i.to_be_bytes());
            dilithium_keys(seed)
        })
        .find(|k| k.public_key()[0] == 0xED)
        .expect("one key in 256 starts with 0xED");
    let signature = keys.sign_message(b"m").unwrap();
    assert!(verify_signing_data(keys.public_key(), b"m", &signature).unwrap());
    let signed = sign_transaction(&payment(&keys), &keys).unwrap();
    assert!(verify_transaction(&signed).unwrap());
}
