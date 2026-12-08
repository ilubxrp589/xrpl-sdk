//! `xrpld`'s seeded key generation (`generateSecretKey(KeyType::Falcon,
//! seed)`, `SecretKey.cpp:349-396`; `xrpl_falcon_keypair_from_seed`,
//! `falcon_keys.c:50-90` of XRPLF/rippled `xrplf/falcon` @f8b9b53bea), its
//! public key of a secret key (`falcon_keys.c:92-152`), and the secret keys
//! it refuses.
//!
//! The seeded answers: rippled's own vector (`Falcon.cpp:166-190`, the one
//! seed xrpld's and xrpl.js's tests pin), and 100 seeds a real `xrpld` of
//! `xrplf/alphanet-uov-falcon` @`8b755aec22` derived with `wallet_propose`
//! (`tests/vectors/xrpld_seeded_keys.txt`: the seed and SHA-512Half of the
//! public key, a line each). To add vectors, append lines to that file (or
//! rows to `SEEDED`); every one is checked.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use sha2::{Digest, Sha512};
use shake::{ExtendableOutput, Shake256, Update, XofReader};
use xrpl_falcon::{
    keypair_from_keygen_seed, keypair_from_seed, keypair_from_xrpl_seed, public_key, sign, verify,
    Error, PUBLIC_KEY_HEADER, SECRET_KEY_HEADER, XRPL_SEED_DOMAIN,
};

/// Seeded known answers beside the file: the 16 seed bytes (hex) and
/// SHA-512Half of the 897-byte public key `xrpld` derives (hex).
const SEEDED: &[(&str, &str)] = &[
    // rippled Falcon.cpp:166-190 (testSeed() = 00 01 .. 0F, kSeededPublicKeyHash);
    // xrpl.js fixtures/falcon.json has the full key for the same seed.
    (
        "000102030405060708090A0B0C0D0E0F",
        "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE",
    ),
];

fn sha512_half(bytes: &[u8]) -> String {
    hex::encode_upper(&Sha512::digest(bytes)[..32])
}

/// The first 48 bytes of SHAKE256(`input`): xrpld's keygen seed.
fn seed48(input: &[u8]) -> [u8; 48] {
    let mut hasher = Shake256::default();
    hasher.update(input);
    let mut out = [0u8; 48];
    hasher.finalize_xof().read(&mut out);
    out
}

fn domain_and(seed: &[u8; 16]) -> Vec<u8> {
    let mut input = XRPL_SEED_DOMAIN.to_vec();
    input.extend_from_slice(seed);
    input
}

/// The rows of `tests/vectors/xrpld_seeded_keys.txt`, then `SEEDED`.
fn seeded_vectors() -> Vec<(&'static str, &'static str)> {
    include_str!("vectors/xrpld_seeded_keys.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| line.split_once(' ').unwrap())
        .chain(SEEDED.iter().copied())
        .collect()
}

#[test]
fn every_seeded_vector_matches() {
    let vectors = seeded_vectors();
    assert!(vectors.len() >= 101, "{} vectors", vectors.len());
    for (seed_hex, public_hash) in vectors {
        let seed: [u8; 16] = hex::decode(seed_hex).unwrap().try_into().unwrap();
        let (secret, public) = keypair_from_xrpl_seed(&seed).unwrap();
        assert_eq!(sha512_half(&public), public_hash, "seed {seed_hex}");
        assert_eq!(public_key(&*secret).unwrap(), public);
    }
}

/// Every intermediate value of rippled's seeded vector.
#[test]
fn rippleds_seeded_vector_step_by_step() {
    let seed: [u8; 16] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let input = domain_and(&seed);
    // "XRPL Falcon-512 key" ‖ seed: 35 bytes, no length prefix, no NUL.
    assert_eq!(input.len(), 35);
    assert_eq!(
        hex::encode_upper(&input[..19]),
        "5852504C2046616C636F6E2D353132206B6579"
    );
    // Falcon.cpp:166-173 pins this seed48.
    let seed48 = seed48(&input);
    assert_eq!(
        hex::encode_upper(seed48),
        "68DC67934BD02718BCEC8544A58FD3D36F39365C7BB5BBAD77067E5B4ED129F0\
         2227E83337617C3488F6131F42198D57"
    );
    let from_seed = keypair_from_seed(&input).unwrap();
    let from_xrpl_seed = keypair_from_xrpl_seed(&seed).unwrap();
    let from_pqclean = keypair_from_keygen_seed(&seed48).unwrap();
    for (secret, public) in [&from_seed, &from_xrpl_seed, &from_pqclean] {
        assert_eq!(*public, from_seed.1);
        assert_eq!(**secret, *from_seed.0);
        assert_eq!(public[0], PUBLIC_KEY_HEADER);
        assert_eq!(secret[0], SECRET_KEY_HEADER);
    }
    assert_eq!(
        sha512_half(&from_seed.1),
        "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE"
    );
}

/// The port of `xrpld`'s key function gives what PQClean's own
/// `crypto_sign_keypair` gives for the same `seed48`, and the public key of
/// each secret key is its public key.
#[test]
fn xrplds_key_function_and_pqcleans_keypair_agree_for_64_seeds() {
    for i in 0u8..64 {
        let seed: [u8; 16] =
            core::array::from_fn(|j| i.wrapping_mul(37) ^ u8::try_from(j).unwrap());
        let (secret, public) = keypair_from_xrpl_seed(&seed).unwrap();
        let (secret2, public2) = keypair_from_keygen_seed(&seed48(&domain_and(&seed))).unwrap();
        assert_eq!(public, public2, "seed {i}");
        assert_eq!(*secret, *secret2, "seed {i}");
        assert_eq!(public_key(&*secret).unwrap(), public, "seed {i}");
    }
}

#[test]
fn a_seed_always_gives_the_same_key_and_each_byte_matters() {
    let seed = [0x5Au8; 16];
    let (_, public) = keypair_from_xrpl_seed(&seed).unwrap();
    assert_eq!(keypair_from_xrpl_seed(&seed).unwrap().1, public);
    for i in 0..16 {
        let mut other = seed;
        other[i] ^= 1;
        assert_ne!(
            keypair_from_xrpl_seed(&other).unwrap().1,
            public,
            "byte {i}"
        );
    }
    // Without the domain, the same seed is another key.
    assert_ne!(keypair_from_seed(&seed).unwrap().1, public);
}

/// The secret keys `xrpld` refuses (`refuses_bad_secret_keys`,
/// `Falcon.cpp:360-389`), refused here by the same code: by
/// [`public_key`] and by [`sign`], before signing draws anything.
#[test]
fn malformed_secret_keys_are_refused() {
    let (secret, _) = keypair_from_xrpl_seed(&[3; 16]).unwrap();
    let refused = |bytes: &[u8], why: &str| {
        assert_eq!(public_key(bytes), Err(Error::MalformedSecretKey), "{why}");
        assert_eq!(
            sign(bytes, b"m", &[1; 40], &[2; 48]),
            Err(Error::MalformedSecretKey),
            "{why}"
        );
    };
    // Another header byte.
    for header in [0x58, 0x5A, 0x09, 0x39, 0x00] {
        let mut bytes = *secret;
        bytes[0] = header;
        refused(&bytes, "header");
    }
    // The forbidden value -2^(bits-1) of trim_i8 (codec.c:282-287): -32 as
    // f's first 6-bit coefficient, -128 as F's first 8-bit one.
    let mut bytes = *secret;
    bytes[1] = 0b1000_0000 | (bytes[1] & 0b11);
    refused(&bytes, "f = -32");
    let mut bytes = *secret;
    bytes[1 + 384 + 384] = 0x80;
    refused(&bytes, "F = -128");
    // f = 0 is not invertible mod q.
    let mut bytes = *secret;
    bytes[1..385].fill(0);
    refused(&bytes, "f = 0");
    // Random bytes behind a good header: F does not give a G that fits
    // (or a coefficient is a forbidden value).
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    for _ in 0..50 {
        let mut bytes = [0u8; 1281];
        for byte in bytes.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = state.to_le_bytes()[0];
        }
        bytes[0] = SECRET_KEY_HEADER;
        refused(&bytes, "random");
    }
}

#[test]
fn a_secret_key_of_another_length_is_refused() {
    for len in [0, 32, 1280, 1282, 2560] {
        let error = Error::InvalidLength {
            expected: 1281,
            got: len,
        };
        assert_eq!(public_key(&vec![0x59; len]), Err(error));
        assert_eq!(sign(&vec![0x59; len], b"m", &[0; 40], &[0; 48]), Err(error));
    }
}

/// The C code keeps no global state and each thread's random stream is its
/// own: eight threads signing at once give what one thread gives.
#[test]
fn threads_do_not_mix_their_random_streams() {
    let (secret, public) = keypair_from_xrpl_seed(&[8; 16]).unwrap();
    let secret: &[u8] = &secret[..];
    let expected: Vec<[u8; 666]> = (0u8..8)
        .map(|i| sign(secret, &[i; 32], &[i; 40], &[i ^ 0xFF; 48]).unwrap())
        .collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0u8..8)
            .map(|i| {
                scope.spawn(move || {
                    (0..4)
                        .map(|_| sign(secret, &[i; 32], &[i; 40], &[i ^ 0xFF; 48]).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for (i, handle) in handles.into_iter().enumerate() {
            for signature in handle.join().unwrap() {
                assert_eq!(signature, expected[i]);
                assert!(verify(&public, &[u8::try_from(i).unwrap(); 32], &signature));
            }
        }
    });
}

/// Each signature draws a fresh nonce and sampler seed: other bytes give
/// another signature, and each verifies. The nonce is the signature's bytes
/// 1..41.
#[test]
fn the_random_inputs_decide_the_signature() {
    let (secret, public) = keypair_from_xrpl_seed(&[9; 16]).unwrap();
    let one = sign(&*secret, b"m", &[1; 40], &[1; 48]).unwrap();
    let two = sign(&*secret, b"m", &[2; 40], &[1; 48]).unwrap();
    let three = sign(&*secret, b"m", &[1; 40], &[2; 48]).unwrap();
    assert_eq!(one[1..41], [1; 40]);
    assert_eq!(two[1..41], [2; 40]);
    assert_ne!(one, two);
    assert_ne!(one, three);
    assert_eq!(one[..41], three[..41]);
    for signature in [one, two, three] {
        assert!(verify(&public, b"m", &signature));
    }
    // An empty message and a long one sign too.
    for message in [&b""[..], &[0xAB; 10_000][..]] {
        let signature = sign(&*secret, message, &[4; 40], &[5; 48]).unwrap();
        assert!(verify(&public, message, &signature));
    }
}
