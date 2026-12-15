//! The byte forms and the ciphertext arithmetic, against `xrpld`'s own tests
//! (`src/tests/libxrpl/protocol/LatticeConfidential.cpp` at `5f17c29`,
//! ported test by test) and its test vectors (`LatticeConfidentialVectors*.cpp`
//! and `ConfidentialTransferLatticeVectors.cpp`, kept in
//! `tests/vectors/xrpld_5f17c29_lattice.json`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_lattice::params::{
    AMOUNT_BITS, CIPHERTEXT_BYTES, COEFFICIENT_BITS, DEGREE, DELTA, KEY_RANK, MAX_ADDS,
    MESSAGE_BYTES, POLY_BYTES, PUBLIC_KEY_BYTES, Q, RANDOMNESS_RANK, REFRESH_PARTS, SEND_PARTS,
};
use xrpl_lattice::wire::{self, Ciphertext, Poly};

const VECTORS: &str = include_str!("vectors/xrpld_5f17c29_lattice.json");

/// sha256 of `tests/vectors/xrpld_5f17c29_lattice.json` as extracted
/// (`tools/extract_x.py`).
const VECTORS_SHA256: &str = "f1675dd9438a7b4b1fff5067b8e674cf0a7cca495d00d9552baabe1cc0f1472d";

fn vectors() -> Value {
    serde_json::from_str(VECTORS).unwrap()
}

fn decode_base64(text: &str) -> Vec<u8> {
    fn value(c: u8) -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {c}"),
        }
    }
    let body = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in body.bytes() {
        acc = (acc << 6) | value(c);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).unwrap());
        }
    }
    out
}

/// The bytes of xrpld's vector `name`.
fn vector(name: &str) -> Vec<u8> {
    let all = vectors();
    let v = all["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("no vector {name}"))
        .clone();
    decode_base64(v["base64"].as_str().unwrap())
}

/// xrpld's test `Reader`: the parts of a vector in order.
struct Reader {
    bytes: Vec<u8>,
    offset: usize,
}

impl Reader {
    fn new(name: &str) -> Self {
        Self {
            bytes: vector(name),
            offset: 0,
        }
    }
    fn take(&mut self, size: usize) -> &[u8] {
        let out = &self.bytes[self.offset..self.offset + size];
        self.offset += size;
        out
    }
    fn key(&mut self) -> wire::PublicKey {
        wire::decode_public_key(self.take(PUBLIC_KEY_BYTES)).unwrap()
    }
    fn ciphertext(&mut self) -> Ciphertext {
        wire::decode_ciphertext(self.take(CIPHERTEXT_BYTES)).unwrap()
    }
    fn encryption(&mut self, parts: usize) -> wire::Encryption {
        wire::decode_encryption(self.take((KEY_RANK + parts) * POLY_BYTES), parts).unwrap()
    }
    fn rest(&mut self) -> Vec<u8> {
        let n = self.bytes.len() - self.offset;
        self.take(n).to_vec()
    }
}

/// xrpld's test `readPoly`: 64 coefficients of 44 bits, without the check
/// that each is below q.
fn read_poly(bytes: &[u8]) -> Poly {
    assert_eq!(bytes.len(), POLY_BYTES);
    let mut out = [0u64; DEGREE];
    let (mut acc, mut bits, mut next) = (0u64, 0usize, 0usize);
    for c in &mut out {
        while bits < COEFFICIENT_BITS {
            acc |= u64::from(bytes[next]) << bits;
            next += 1;
            bits += 8;
        }
        *c = acc & ((1 << COEFFICIENT_BITS) - 1);
        acc >>= COEFFICIENT_BITS;
        bits -= COEFFICIENT_BITS;
    }
    out
}

/// xrpld's test `writeCoefficient`: set coefficient `index` of the
/// polynomial at `poly` to `value` (44 bits).
fn write_coefficient(poly: &mut [u8], index: usize, value: u64) {
    for bit in 0..COEFFICIENT_BITS {
        let at = index * COEFFICIENT_BITS + bit;
        let mask = 1u8 << (at % 8);
        if value >> bit & 1 == 1 {
            poly[at / 8] |= mask;
        } else {
            poly[at / 8] &= !mask;
        }
    }
}

fn zero_ciphertext() -> Ciphertext {
    Ciphertext {
        u: [[0; DEGREE]; KEY_RANK],
        v: [0; DEGREE],
    }
}

#[test]
fn the_vectors_are_xrpld_s() {
    assert_eq!(
        hex::encode(Sha256::digest(VECTORS.as_bytes())),
        VECTORS_SHA256
    );
    let all = vectors();
    let list = all["vectors"].as_array().unwrap();
    assert_eq!(list.len(), 11);
    let mut checked = 0;
    for v in list {
        let name = v["name"].as_str().unwrap();
        let text = v["base64"].as_str().unwrap();
        assert_eq!(
            hex::encode(Sha256::digest(text.as_bytes())),
            v["base64_sha256"],
            "{name}"
        );
        let bytes = decode_base64(text);
        // The size the file's comment declares.
        assert_eq!(
            bytes.len() as u64,
            v["declared_bytes"].as_u64().unwrap(),
            "{name}"
        );
        // Every key, ciphertext and encryption of the layout decodes, and
        // writes back to its bytes; the proof that follows is of a length a
        // verifier reads.
        let mut offset = 0;
        for part in v["parts"].as_array().unwrap() {
            let what = part[0].as_str().unwrap();
            let size = usize::try_from(part[1].as_u64().unwrap()).unwrap();
            let slice = &bytes[offset..offset + size];
            match size {
                PUBLIC_KEY_BYTES => {
                    let key =
                        wire::decode_public_key(slice).unwrap_or_else(|| panic!("{name} {what}"));
                    assert_eq!(key.encode(), slice, "{name} {what}");
                }
                CIPHERTEXT_BYTES => {
                    let c =
                        wire::decode_ciphertext(slice).unwrap_or_else(|| panic!("{name} {what}"));
                    assert_eq!(c.encode(), slice, "{name} {what}");
                }
                s if s == (KEY_RANK + SEND_PARTS) * POLY_BYTES
                    || s == (KEY_RANK + REFRESH_PARTS) * POLY_BYTES =>
                {
                    let parts = s / POLY_BYTES - KEY_RANK;
                    let e = wire::decode_encryption(slice, parts)
                        .unwrap_or_else(|| panic!("{name} {what}"));
                    assert_eq!(e.encode(), slice, "{name} {what}");
                }
                POLY_BYTES => {
                    // The clawback's message, as one polynomial: each
                    // coefficient a message byte.
                    let m = wire::decode_poly(slice).unwrap();
                    let bytes = wire::encode_message(&m).unwrap();
                    assert_eq!(wire::decode_message(&bytes), Some(m));
                    assert!(wire::message_value(&m).is_some());
                }
                4 | 32 => {}
                other => panic!("{name}: a part of {other} bytes"),
            }
            offset += size;
        }
        let proof = bytes.len() - offset;
        assert_eq!(proof as u64, v["proof_bytes"].as_u64().unwrap());
        assert!(xrpl_lattice::params::is_proof_length(proof), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 11);
}

#[test]
fn encode_and_decode_round_trip() {
    let mut r = Reader::new("kSendVector");
    let key_bytes = r.take(PUBLIC_KEY_BYTES).to_vec();
    let key = wire::decode_public_key(&key_bytes).unwrap();
    for i in 0..RANDOMNESS_RANK {
        assert_eq!(
            key.b[i],
            read_poly(&key_bytes[i * POLY_BYTES..(i + 1) * POLY_BYTES]),
            "{i}"
        );
    }

    r.take(2 * PUBLIC_KEY_BYTES);
    let ciphertext_bytes = r.take(CIPHERTEXT_BYTES).to_vec();
    let ciphertext = wire::decode_ciphertext(&ciphertext_bytes).unwrap();
    assert_eq!(ciphertext.encode(), ciphertext_bytes);
    assert_eq!(
        ciphertext.v,
        read_poly(&ciphertext_bytes[KEY_RANK * POLY_BYTES..])
    );

    let encryption_bytes = r.take((KEY_RANK + SEND_PARTS) * POLY_BYTES).to_vec();
    let encryption = wire::decode_encryption(&encryption_bytes, SEND_PARTS).unwrap();
    assert_eq!(
        encryption.parts[SEND_PARTS - 1],
        read_poly(&encryption_bytes[(KEY_RANK + SEND_PARTS - 1) * POLY_BYTES..])
    );
    assert!(wire::decode_encryption(&encryption_bytes, SEND_PARTS - 1).is_none());
    assert!(wire::decode_encryption(&encryption_bytes, SEND_PARTS + 1).is_none());
    assert!(wire::decode_encryption(&[], 0).is_none());

    let part = wire::part_of(&encryption, 1).unwrap();
    assert_eq!(part.u, encryption.c);
    assert_eq!(part.v, encryption.parts[1]);
    // A part the encryption does not have.
    assert!(wire::part_of(&encryption, SEND_PARTS).is_none());

    // A polynomial writes back to its bytes.
    let first = &key_bytes[..POLY_BYTES];
    assert_eq!(wire::encode_poly(&wire::decode_poly(first).unwrap()), first);
}

#[test]
fn decode_refuses_a_wrong_size_or_an_unreduced_coefficient() {
    let key = vec![0u8; PUBLIC_KEY_BYTES];
    assert!(wire::decode_public_key(&key).is_some());
    assert!(wire::decode_public_key(&key[..key.len() - 1]).is_none());
    let mut longer = key.clone();
    longer.push(0);
    assert!(wire::decode_public_key(&longer).is_none());

    // q − 1 is the largest coefficient and q the smallest one refused, in the
    // first and the last coefficient of the first and the last polynomial.
    for offset in [0, PUBLIC_KEY_BYTES - POLY_BYTES] {
        for index in [0, DEGREE - 1] {
            let mut bytes = key.clone();
            write_coefficient(&mut bytes[offset..], index, Q - 1);
            let decoded = wire::decode_public_key(&bytes).unwrap();
            assert_eq!(decoded.b[offset / POLY_BYTES][index], Q - 1);
            write_coefficient(&mut bytes[offset..], index, Q);
            assert!(
                wire::decode_public_key(&bytes).is_none(),
                "{offset} {index}"
            );
            write_coefficient(&mut bytes[offset..], index, (1 << COEFFICIENT_BITS) - 1);
            assert!(
                wire::decode_public_key(&bytes).is_none(),
                "{offset} {index}"
            );
        }
    }

    let mut ciphertext = vec![0u8; CIPHERTEXT_BYTES];
    assert!(wire::decode_ciphertext(&ciphertext).is_some());
    assert!(wire::decode_ciphertext(&ciphertext[..CIPHERTEXT_BYTES - 1]).is_none());
    write_coefficient(&mut ciphertext[KEY_RANK * POLY_BYTES..], DEGREE - 1, Q);
    assert!(
        wire::decode_ciphertext(&ciphertext).is_none(),
        "an unreduced v"
    );

    // A polynomial alone.
    assert!(wire::decode_poly(&[0; POLY_BYTES]).is_some());
    assert!(wire::decode_poly(&[0; POLY_BYTES - 1]).is_none());
    let mut poly = [0u8; POLY_BYTES];
    write_coefficient(&mut poly, 17, Q);
    assert!(wire::decode_poly(&poly).is_none());
}

#[test]
fn add_is_modulo_q() {
    let mut r = Reader::new("kSendVector");
    r.take(3 * PUBLIC_KEY_BYTES);
    let spending = r.ciphertext();
    let send = r.encryption(SEND_PARTS);

    assert_eq!(
        wire::add(&spending, &wire::zero_transfer()).encode(),
        spending.encode()
    );
    assert_eq!(
        wire::add(&wire::zero_transfer(), &spending).encode(),
        spending.encode()
    );

    let part0 = wire::part_of(&send, 0).unwrap();
    let sum = wire::add(&spending, &part0);
    assert_eq!(sum.encode(), wire::add(&part0, &spending).encode());
    for i in 0..KEY_RANK {
        for j in 0..DEGREE {
            assert_eq!(sum.u[i][j], (spending.u[i][j] + send.c[i][j]) % Q);
        }
    }
    for j in 0..DEGREE {
        assert_eq!(sum.v[j], (spending.v[j] + send.parts[0][j]) % Q);
    }

    let mut top = zero_ciphertext();
    top.u[0][0] = Q - 1;
    top.v[63] = Q - 1;
    let mut one = zero_ciphertext();
    one.u[0][0] = 1;
    one.v[63] = 2;
    let wrapped = wire::add(&top, &one);
    assert_eq!(wrapped.u[0][0], 0);
    assert_eq!(wrapped.v[63], 1);
}

#[test]
fn subtract_undoes_add_modulo_q() {
    let mut r = Reader::new("kSendVector");
    r.take(3 * PUBLIC_KEY_BYTES);
    let spending = r.ciphertext();
    let send = r.encryption(SEND_PARTS);
    let part = wire::part_of(&send, 0).unwrap();
    assert_eq!(
        wire::add(&wire::subtract(&spending, &part), &part).encode(),
        spending.encode()
    );
    assert_eq!(
        wire::subtract(&wire::add(&spending, &part), &part).encode(),
        spending.encode()
    );

    let mut one = zero_ciphertext();
    one.u[27][63] = 1;
    one.v[0] = 5;
    let below = wire::subtract(&wire::zero_transfer(), &one);
    assert_eq!(below.u[27][63], 8_796_093_022_932);
    assert_eq!(below.v[0], 8_796_093_022_928);
    assert_eq!(below.u[0][0], 0);
}

#[test]
fn trivial_is_delta_times_the_message() {
    let mut message = [0u64; DEGREE];
    message[0] = 1;
    message[5] = 46;
    message[63] = Q - 1;
    let ciphertext = wire::trivial(&message);
    for i in 0..KEY_RANK {
        assert_eq!(ciphertext.u[i], [0; DEGREE]);
    }
    let mut expected = [0u64; DEGREE];
    expected[0] = 183_251_937_978;
    expected[5] = 8_429_589_146_988; // 46 Δ
    expected[63] = 8_612_841_084_955; // q − Δ
    assert_eq!(ciphertext.v, expected);

    assert_eq!(
        wire::trivial(&[0; DEGREE]).encode(),
        wire::zero_transfer().encode()
    );
    assert_eq!(
        wire::trivial(&[u64::from(MAX_ADDS); DEGREE]).encode(),
        wire::zero_balance().encode()
    );
}

#[test]
fn decode_message_takes_one_byte_a_coefficient_up_to_2t() {
    let mut bytes = vec![0u8; MESSAGE_BYTES];
    bytes[0] = 46;
    bytes[63] = 46;
    let message = wire::decode_message(&bytes).unwrap();
    assert_eq!(message[0], 46);
    assert_eq!(message[63], 46);
    assert_eq!(message[1], 0);
    assert_eq!(wire::encode_message(&message).unwrap().to_vec(), bytes);

    assert!(wire::decode_message(&bytes[..63]).is_none(), "63 bytes");
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(wire::decode_message(&longer).is_none(), "65 bytes");
    for index in [0, 63] {
        let mut over = bytes.clone();
        over[index] = 47;
        assert!(wire::decode_message(&over).is_none(), "2t + 1 at {index}");
        let mut poly = message;
        poly[index] = 47;
        assert!(wire::encode_message(&poly).is_none(), "2t + 1 at {index}");
    }
}

#[test]
fn message_value_at_its_extremes() {
    let zero = [23u64; DEGREE];
    assert_eq!(wire::message_value(&zero), Some(0));
    assert_eq!(wire::message_value(&[0; DEGREE]), Some(-98_784_247_785)); // −23 (2³² − 1)
    assert_eq!(wire::message_value(&[46; DEGREE]), Some(98_784_247_785));

    // Coefficients from 32 on carry no value.
    let mut upper = zero;
    upper[32] = 46;
    upper[63] = 0;
    assert_eq!(wire::message_value(&upper), Some(0));

    let mut top = zero;
    top[31] = 24;
    assert_eq!(wire::message_value(&top), Some(2_147_483_648));
    let mut bottom = zero;
    bottom[0] = 22;
    assert_eq!(wire::message_value(&bottom), Some(-1));

    for index in [0, 63] {
        let mut over = zero;
        over[index] = 47;
        assert_eq!(wire::message_value(&over), None, "2t + 1 at {index}");
    }
    let mut far = zero;
    far[7] = Q - 1;
    assert_eq!(wire::message_value(&far), None);
}

#[test]
fn trivial_zeros() {
    let transfer = wire::zero_transfer();
    let balance = wire::zero_balance();
    for i in 0..KEY_RANK {
        assert_eq!(transfer.u[i], [0; DEGREE]);
        assert_eq!(balance.u[i], [0; DEGREE]);
    }
    assert_eq!(transfer.v, [0; DEGREE]);
    assert_eq!(balance.v, [DELTA * u64::from(MAX_ADDS); DEGREE]);
}

#[test]
fn amount_message_holds_the_bits() {
    assert_eq!(wire::amount_message(0), [0; DEGREE]);
    let mut five = [0u64; DEGREE];
    five[0] = 1;
    five[2] = 1;
    assert_eq!(wire::amount_message(5), five);
    let mut top = [0u64; DEGREE];
    top[31] = 1;
    assert_eq!(wire::amount_message(0x8000_0000), top);
    let mut all = [0u64; DEGREE];
    all[..AMOUNT_BITS].fill(1);
    assert_eq!(wire::amount_message(0xFFFF_FFFF), all);
}

/// The other vectors' parts, read as xrpld's tests read them.
#[test]
fn every_vector_reads_as_xrpld_s_tests_read_it() {
    let mut r = Reader::new("kRefreshVector");
    let (_holder, _issuer, _balance) = (r.key(), r.key(), r.ciphertext());
    let refresh = r.encryption(REFRESH_PARTS);
    assert_eq!(refresh.parts.len(), REFRESH_PARTS);
    assert!(xrpl_lattice::params::is_proof_length(r.rest().len()));

    let mut r = Reader::new("kConvertBackVector");
    let (_holder, _spending) = (r.key(), r.ciphertext());
    let amount = u32::from_le_bytes(r.take(4).try_into().unwrap());
    assert!(u64::from(amount) <= xrpl_lattice::params::MAX_AMOUNT);
    assert!(xrpl_lattice::params::is_proof_length(r.rest().len()));

    let mut r = Reader::new("kClawbackVector");
    let (_issuer, _mirror) = (r.key(), r.ciphertext());
    let message = read_poly(r.take(POLY_BYTES));
    assert!(message.iter().all(|&m| m <= 2 * u64::from(MAX_ADDS)));
    assert!(wire::message_value(&message).is_some());
    assert!(xrpl_lattice::params::is_proof_length(r.rest().len()));

    for name in [
        "kRegisterVector",
        "kRegisterSmallKeyErrorVector",
        "kRegisterLargeKeyErrorVector",
    ] {
        let mut r = Reader::new(name);
        r.key();
        assert!(
            xrpl_lattice::params::is_proof_length(r.rest().len()),
            "{name}"
        );
    }
    for name in [
        "kIssuerSmallKeyErrorVector",
        "kIssuerLargeKeyErrorVector",
        "kHolderSmallKeyErrorVector",
        "kHolderLargeKeyErrorVector",
    ] {
        let mut r = Reader::new(name);
        r.take(32);
        r.key();
        assert!(
            xrpl_lattice::params::is_proof_length(r.rest().len()),
            "{name}"
        );
    }
}

/// The byte form is xrpld's at random: 44 bits a coefficient, little-endian.
#[test]
fn polynomials_pack_as_xrpld_packs_them() {
    let mut x = 0x0123_4567_89AB_CDEFu64;
    for _ in 0..200 {
        let poly: Poly = core::array::from_fn(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % Q
        });
        let bytes = wire::encode_poly(&poly);
        assert_eq!(read_poly(&bytes), poly);
        assert_eq!(wire::decode_poly(&bytes), Some(poly));
    }
}
