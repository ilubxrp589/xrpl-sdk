//! Keys, encryption and decryption.
//!
//! Byte for byte as XRPLF/lether computes them, checked three ways:
//!
//! - LE's own demo data (`tests/vectors/lether_demo_q43.json`, extracted by
//!   `tools/extract_le.py` from `demos/register-q43/data.h` and
//!   `demos/convert-q43/data.h` at `e873392`, which LE's Sage scripts wrote):
//!   a public key b = Aᵀs + e from its s and e, and an encryption from its
//!   keys, randomness and message (the check LE's own
//!   `xrpld/selftest-encrypt.c` makes);
//! - the C itself, when `LATTICE_ORACLE` names a build of LE's
//!   `xrpld/lether-common.c` and `lether-pp.c` with a small stdin driver
//!   (the protocol is in [`the_c_agrees_at_random`]; the build lives outside
//!   this repository and is never linked into the crate): random keys and
//!   encryptions, compared byte for byte;
//! - decryption of what was encrypted, up to the t = 23 adds a balance holds.
//!
//! The §6 vectors of the plan (xrpld's `LatticeConfidentialVectors`) hold no
//! secret and no randomness, so they cannot check key generation or
//! encryption; and xrpld defines no derivation of a key from a seed (its
//! tests draw s and e from `mt19937_64`). [`SecretKey::from_seed`] and
//! [`encrypt`]'s coins are this crate's own rule; what is checked against
//! LE is the arithmetic from s, e and the randomness on.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_lattice::keys::{encrypt, encrypt_with, Randomness, SecretKey};
use xrpl_lattice::params::{
    AMOUNT_BITS, DEGREE, KEY_RANK, MAX_ADDS, POLY_BYTES, PUBLIC_KEY_BYTES, Q, RANDOMNESS_RANK,
};
use xrpl_lattice::wire::{self, Poly};

const DEMO: &str = include_str!("vectors/lether_demo_q43.json");

/// sha256 of `tests/vectors/lether_demo_q43.json` as extracted.
const DEMO_SHA256: &str = "0fc13d4ddb762817fd634396ba18d869401770635388dff9b3280ea46cf58ff4";

fn demo() -> Value {
    assert_eq!(hex::encode(Sha256::digest(DEMO.as_bytes())), DEMO_SHA256);
    serde_json::from_str(DEMO).unwrap()
}

fn bits<const N: usize>(text: &str) -> [u8; N] {
    let v: Vec<u8> = text.bytes().map(|b| b - b'0').collect();
    assert!(v.iter().all(|&b| b <= 1));
    v.try_into().unwrap()
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_i64().unwrap())
        .collect()
}

/// A fixed test seed: never a key of any account.
fn seed(n: u8) -> [u8; 32] {
    core::array::from_fn(|i| n.wrapping_mul(31).wrapping_add(u8::try_from(i).unwrap()))
}

#[test]
fn a_public_key_is_lether_s_from_its_s_and_e() {
    let d = demo();
    let reg = &d["register"];
    let s = bits::<{ KEY_RANK * DEGREE }>(reg["s_bits"].as_str().unwrap());
    let e = bits::<{ RANDOMNESS_RANK * DEGREE }>(reg["e_bits"].as_str().unwrap());
    let key = SecretKey::from_bits(&s, &e).unwrap();
    let want = hex::decode(reg["public_key"].as_str().unwrap()).unwrap();
    assert_eq!(want.len(), PUBLIC_KEY_BYTES);
    assert_eq!(key.public_key().encode(), want);

    // s and e are binary: anything else is refused.
    let mut not_binary = s;
    not_binary[100] = 2;
    assert!(SecretKey::from_bits(&not_binary, &e).is_none());
    let mut not_binary = e;
    not_binary[0] = 0xFF;
    assert!(SecretKey::from_bits(&s, &not_binary).is_none());
}

#[test]
fn an_encryption_is_lether_s_from_its_randomness() {
    let d = demo();
    let conv = &d["convert"];
    let parts = usize::try_from(conv["parts"].as_u64().unwrap()).unwrap();
    assert_eq!(parts, 2);
    let key_bytes = hex::decode(conv["keys"].as_str().unwrap()).unwrap();
    let keys: Vec<wire::PublicKey> = key_bytes
        .chunks(PUBLIC_KEY_BYTES)
        .map(|k| wire::decode_public_key(k).unwrap())
        .collect();
    let refs: Vec<&wire::PublicKey> = keys.iter().collect();
    let message: Vec<u64> = ints(&conv["message"]).iter().map(|&m| m as u64).collect();
    let message: Poly = message.try_into().unwrap();
    let randomness =
        Randomness::new(ints(&conv["r"]), ints(&conv["eu"]), ints(&conv["y"])).unwrap();
    let encryption = encrypt_with(&refs, &message, &randomness).unwrap();
    let encoded = encryption.encode();
    let c = hex::decode(conv["c"].as_str().unwrap()).unwrap();
    let v = hex::decode(conv["v"].as_str().unwrap()).unwrap();
    assert_eq!(&encoded[..KEY_RANK * POLY_BYTES], c.as_slice());
    assert_eq!(&encoded[KEY_RANK * POLY_BYTES..], v.as_slice());

    // Randomness of the wrong sizes, and no keys, are refused.
    assert!(Randomness::new(vec![0; 1599], vec![0; 1792], vec![0; 128]).is_none());
    assert!(Randomness::new(vec![0; 1600], vec![0; 1791], vec![0; 128]).is_none());
    assert!(Randomness::new(vec![0; 1600], vec![0; 1792], vec![0; 100]).is_none());
    assert!(Randomness::new(vec![0; 1600], vec![0; 1792], vec![]).is_none());
    assert!(
        encrypt_with(&refs[..1], &message, &randomness).is_none(),
        "2 parts, 1 key"
    );
    assert!(encrypt(&[], &message, &seed(1)).is_none());
}

#[test]
fn a_seed_gives_one_key() {
    let a = SecretKey::from_seed(&seed(1));
    let b = SecretKey::from_seed(&seed(1));
    let c = SecretKey::from_seed(&seed(2));
    assert_eq!(a.public_key(), b.public_key());
    assert_ne!(a.public_key(), c.public_key());
    // Every coefficient is reduced: the key writes and reads back.
    let bytes = a.public_key().encode();
    assert_eq!(wire::decode_public_key(&bytes), Some(a.public_key()));
}

#[test]
fn nothing_secret_is_printed() {
    let key = SecretKey::from_seed(&seed(3));
    let printed = format!("{key:?}");
    assert!(!printed.chars().any(|c| c.is_ascii_digit()), "{printed}");
    let enc = encrypt(&[&key.public_key()], &wire::amount_message(9), &seed(4)).unwrap();
    let message = key.decrypt(&wire::part_of(&enc, 0).unwrap());
    let printed = format!("{message:?}");
    assert!(!printed.contains('9'), "{printed}");
    let randomness = Randomness::from_coins(&seed(5), 1);
    let printed = format!("{randomness:?}");
    assert!(!printed.contains('-'), "{printed}");
}

#[test]
fn each_key_decrypts_its_part() {
    let keys: Vec<SecretKey> = (10..13).map(|n| SecretKey::from_seed(&seed(n))).collect();
    let public: Vec<wire::PublicKey> = keys.iter().map(SecretKey::public_key).collect();
    let refs: Vec<&wire::PublicKey> = public.iter().collect();
    for (n, amount) in [0u32, 1, 40, 0x8000_0000, 0xFFFF_FFFF, 123_456_789]
        .into_iter()
        .enumerate()
    {
        let enc = encrypt(
            &refs,
            &wire::amount_message(amount),
            &seed(50 + u8::try_from(n).unwrap()),
        )
        .unwrap();
        assert_eq!(enc.parts.len(), 3);
        for (i, key) in keys.iter().enumerate() {
            let m = key.decrypt(&wire::part_of(&enc, i).unwrap());
            assert_eq!(m.transfer_value(), u64::from(amount), "key {i}, {amount}");
            assert_eq!(
                &m.coefficients()[..],
                &wire::amount_message(amount).map(|c| u8::try_from(c).unwrap())[..]
            );
        }
        // Another key does not read it.
        let other = SecretKey::from_seed(&seed(99));
        if amount != 0 {
            assert_ne!(
                other
                    .decrypt(&wire::part_of(&enc, 0).unwrap())
                    .transfer_value(),
                u64::from(amount)
            );
        }
    }
}

#[test]
fn coins_give_one_encryption() {
    let key = SecretKey::from_seed(&seed(20)).public_key();
    let m = wire::amount_message(77);
    let a = encrypt(&[&key], &m, &seed(1)).unwrap();
    let b = encrypt(&[&key], &m, &seed(1)).unwrap();
    let c = encrypt(&[&key], &m, &seed(2)).unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    // From coins, the randomness is ternary, as xrpld's tests draw it.
    assert_eq!(
        encrypt_with(&[&key], &m, &Randomness::from_coins(&seed(1), 1)),
        Some(a)
    );
}

/// A balance holds up to t = 23 fresh ciphertexts: the trivial zero balance
/// plus or minus 23 transfers of the largest amount still decrypts.
#[test]
fn a_balance_holds_t_adds_at_the_extremes() {
    let key = SecretKey::from_seed(&seed(30));
    let public = key.public_key();
    let max = wire::amount_message(0xFFFF_FFFF);
    let mut up = wire::zero_balance();
    let mut down = wire::zero_balance();
    for n in 0..MAX_ADDS {
        let enc = encrypt(&[&public], &max, &seed(100 + n)).unwrap();
        let part = wire::part_of(&enc, 0).unwrap();
        up = wire::add(&up, &part);
        down = wire::subtract(&down, &part);
        let k = i64::from(n) + 1;
        assert_eq!(
            key.decrypt(&up).balance_value(),
            k * 0xFFFF_FFFF,
            "{k} adds"
        );
        assert_eq!(
            key.decrypt(&down).balance_value(),
            -k * 0xFFFF_FFFF,
            "{k} subtractions"
        );
    }
    // The coefficients are 2t and 0: the extremes of a balance message.
    assert!(key.decrypt(&up).coefficients()[..AMOUNT_BITS]
        .iter()
        .all(|&m| m == 46));
    assert!(key.decrypt(&down).coefficients()[..AMOUNT_BITS]
        .iter()
        .all(|&m| m == 0));
    assert!(key.decrypt(&up).coefficients()[AMOUNT_BITS..]
        .iter()
        .all(|&m| m == 23));
    // The trivial ciphertexts decrypt under every key.
    assert_eq!(key.decrypt(&wire::zero_balance()).balance_value(), 0);
    assert_eq!(key.decrypt(&wire::zero_transfer()).transfer_value(), 0);
    let t = wire::trivial(&wire::amount_message(1_000));
    assert_eq!(key.decrypt(&t).transfer_value(), 1_000);
    assert_eq!(
        key.decrypt(&wire::add(&wire::zero_balance(), &t))
            .balance_value(),
        1_000
    );
}

/// Random keys and encryptions, compared with the C (`lether_public_key`,
/// `lether_encrypt`) when `LATTICE_ORACLE` names its driver; skipped
/// otherwise. The driver reads decimal integers on stdin: `K` then s (1,792)
/// and e (1,600) and writes b (1,600); or `E` then the number of parts n,
/// the keys (n × 1,600, in [0, q)), r (1,600), e_u (1,792), y (n × 64) and
/// the message (64), and writes c (1,792) and v (n × 64).
#[test]
fn the_c_agrees_at_random() {
    let Ok(oracle) = std::env::var("LATTICE_ORACLE") else {
        eprintln!("LATTICE_ORACLE is not set: the comparison with the C is skipped");
        return;
    };
    let rounds: u32 = std::env::var("LATTICE_ORACLE_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(50);
    let run = |input: String| -> Vec<u64> {
        use std::io::Write;
        let mut child = std::process::Command::new(&oracle)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout)
            .unwrap()
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect()
    };
    let coefficients = |bytes: &[u8]| -> Vec<u64> {
        bytes
            .chunks(POLY_BYTES)
            .flat_map(|p| wire::decode_poly(p).unwrap())
            .collect()
    };
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut compared = (0, 0);
    for round in 0..rounds {
        // Key generation from random binary s and e.
        let s: [u8; KEY_RANK * DEGREE] = core::array::from_fn(|_| u8::from(next() & 1 == 1));
        let e: [u8; RANDOMNESS_RANK * DEGREE] = core::array::from_fn(|_| u8::from(next() & 1 == 1));
        let mut input = String::from("K");
        for b in s.iter().chain(&e) {
            input.push_str(&format!(" {b}"));
        }
        let key = SecretKey::from_bits(&s, &e).unwrap().public_key();
        assert_eq!(
            run(input),
            coefficients(&key.encode()),
            "key, round {round}"
        );
        compared.0 += 1;

        // An encryption to 1 to 3 random keys, with randomness of every
        // kind: ternary, LE's demo sizes, and the full i64 range.
        let parts = 1 + (round as usize % 3);
        let keys: Vec<wire::PublicKey> = (0..parts)
            .map(|_| {
                let b: Vec<u8> = (0..PUBLIC_KEY_BYTES / 11)
                    .flat_map(|_| {
                        let mut chunk = [0u8; 11];
                        let mut poly = [0u64; 2];
                        poly[0] = next() % Q;
                        poly[1] = next() % Q;
                        let joined = u128::from(poly[0]) | (u128::from(poly[1]) << 44);
                        chunk.copy_from_slice(&joined.to_le_bytes()[..11]);
                        chunk
                    })
                    .collect();
                wire::decode_public_key(&b).unwrap()
            })
            .collect();
        let bound: Box<dyn Fn(u64) -> i64> = match round % 3 {
            0 => Box::new(|v| (v % 3) as i64 - 1),
            1 => Box::new(|v| (v % 40_001) as i64 - 20_000),
            _ => Box::new(|v| v as i64),
        };
        let r: Vec<i64> = (0..RANDOMNESS_RANK * DEGREE)
            .map(|_| bound(next()))
            .collect();
        let eu: Vec<i64> = (0..KEY_RANK * DEGREE).map(|_| bound(next())).collect();
        let y: Vec<i64> = (0..parts * DEGREE).map(|_| bound(next())).collect();
        let message: Poly = core::array::from_fn(|_| match round % 2 {
            0 => next() % 47,
            _ => next() % Q,
        });
        let mut input = format!("E {parts}");
        for k in &keys {
            for c in coefficients(&k.encode()) {
                input.push_str(&format!(" {c}"));
            }
        }
        for v in r.iter().chain(&eu).chain(&y) {
            input.push_str(&format!(" {v}"));
        }
        for m in &message {
            input.push_str(&format!(" {m}"));
        }
        let refs: Vec<&wire::PublicKey> = keys.iter().collect();
        let randomness = Randomness::new(r, eu, y).unwrap();
        let enc = encrypt_with(&refs, &message, &randomness).unwrap();
        assert_eq!(
            run(input),
            coefficients(&enc.encode()),
            "encryption, round {round}"
        );
        compared.1 += 1;
    }
    eprintln!(
        "the C agrees: {} keys, {} encryptions",
        compared.0, compared.1
    );
}
