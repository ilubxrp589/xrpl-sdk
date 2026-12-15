//! The byte forms `xrpld` reads and writes, and the ciphertext arithmetic
//! its transactors apply (`src/libxrpl/protocol/LatticeConfidential.cpp` at
//! `5f17c29`).
//!
//! A polynomial is 64 coefficients of 44 bits, packed little-endian, 352
//! bytes; every coefficient is below q, and a decoder refuses any other. A
//! public key is 25 polynomials, a ciphertext (u, v) 29, an encryption to n
//! keys c (28) then n parts. A balance message is 64 bytes, one coefficient
//! each, at most 2t = 46.
//!
//! The ledger keeps each holder's balances as ciphertexts and changes them
//! only by these functions: a Send adds its parts, a Convert adds
//! [`trivial`]`(`[`amount_message`]`(amount))`, a merge adds the inbox to
//! the spending balance, and so on.
//!
//! ```
//! use xrpl_lattice::wire;
//!
//! // A first Convert of 100: the inbox is the trivial ciphertext of 100,
//! // the mirror the zero balance plus it.
//! let added = wire::trivial(&wire::amount_message(100));
//! let mirror = wire::add(&wire::zero_balance(), &added);
//! assert_eq!(wire::subtract(&mirror, &added), wire::zero_balance());
//! let bytes = mirror.encode();
//! assert_eq!(bytes.len(), 10_208);
//! assert_eq!(wire::decode_ciphertext(&bytes), Some(mirror));
//! ```

use alloc::vec::Vec;
use core::fmt;

use crate::params::{
    AMOUNT_BITS, COEFFICIENT_BITS, DEGREE, DELTA, KEY_RANK, MAX_ADDS, MESSAGE_BYTES, POLY_BYTES, Q,
    RANDOMNESS_RANK,
};
use crate::ring;

/// A polynomial: 64 coefficients, each in [0, q).
pub type Poly = [u64; DEGREE];

/// A public key b: 25 polynomials (`PublicKey`).
#[derive(Clone, PartialEq, Eq)]
pub struct PublicKey {
    /// The polynomials, each coefficient in [0, q).
    pub b: [Poly; RANDOMNESS_RANK],
}

/// A ciphertext (u, v) that one key decrypts (`Ciphertext`).
#[derive(Clone, PartialEq, Eq)]
pub struct Ciphertext {
    /// u: 28 polynomials.
    pub u: [Poly; KEY_RANK],
    /// v.
    pub v: Poly,
}

/// One encryption to several keys: one c and one part per key
/// (`Encryption`).
#[derive(Clone, PartialEq, Eq)]
pub struct Encryption {
    /// c: 28 polynomials, shared by every part.
    pub c: [Poly; KEY_RANK],
    /// One v per key, in the order of the keys.
    pub parts: Vec<Poly>,
}

// Public values, but 1,600 to 1,900 numbers each: `Debug` gives the shape
// and the first coefficient of the first polynomial.
impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicKey")
            .field("polynomials", &RANDOMNESS_RANK)
            .field("b[0][0]", &self.b.first().and_then(|p| p.first()))
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Ciphertext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ciphertext")
            .field("u[0][0]", &self.u.first().and_then(|p| p.first()))
            .field("v[0]", &self.v.first())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Encryption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Encryption")
            .field("parts", &self.parts.len())
            .field("c[0][0]", &self.c.first().and_then(|p| p.first()))
            .finish_non_exhaustive()
    }
}

/// The 44 low bits.
const COEFFICIENT_MASK: u64 = (1 << COEFFICIENT_BITS) - 1;

/// Read one polynomial of 352 bytes, without the check that each
/// coefficient is below q (xrpld's `unpack` before its check).
fn unpack(bytes: &[u8; POLY_BYTES]) -> Poly {
    let mut out = [0u64; DEGREE];
    let mut acc: u64 = 0;
    let mut bits = 0;
    let mut next = bytes.iter();
    for coefficient in &mut out {
        while bits < COEFFICIENT_BITS {
            // 352 bytes hold exactly 64 × 44 bits, so `next` never runs out.
            acc |= u64::from(next.next().copied().unwrap_or(0)) << bits;
            bits += 8;
        }
        *coefficient = acc & COEFFICIENT_MASK;
        acc >>= COEFFICIENT_BITS;
        bits -= COEFFICIENT_BITS;
    }
    out
}

/// Read one polynomial: exactly 352 bytes, 64 coefficients of 44 bits,
/// little-endian.
///
/// Returns `None` when the size is wrong or a coefficient is not below q.
#[must_use]
pub fn decode_poly(bytes: &[u8]) -> Option<Poly> {
    let bytes: &[u8; POLY_BYTES] = bytes.try_into().ok()?;
    let poly = unpack(bytes);
    poly.iter().all(|&c| c < Q).then_some(poly)
}

/// Write one polynomial as 352 bytes (xrpld's `pack`). Each coefficient
/// should be below q; its 44 low bits are written.
#[must_use]
pub fn encode_poly(poly: &Poly) -> [u8; POLY_BYTES] {
    let mut out = [0u8; POLY_BYTES];
    let mut acc: u64 = 0;
    let mut bits = 0;
    let mut slot = out.iter_mut();
    for &coefficient in poly {
        acc |= (coefficient & COEFFICIENT_MASK) << bits;
        bits += COEFFICIENT_BITS;
        while bits >= 8 {
            if let Some(byte) = slot.next() {
                // The low 8 bits.
                #[allow(clippy::cast_possible_truncation)]
                let low = acc as u8;
                *byte = low;
            }
            acc >>= 8;
            bits -= 8;
        }
    }
    out
}

/// Read `N` polynomials, one after another.
fn decode_polys<const N: usize>(bytes: &[u8]) -> Option<[Poly; N]> {
    if bytes.len() != N * POLY_BYTES {
        return None;
    }
    let mut out = [[0u64; DEGREE]; N];
    for (poly, chunk) in out.iter_mut().zip(bytes.chunks_exact(POLY_BYTES)) {
        *poly = decode_poly(chunk)?;
    }
    Some(out)
}

fn append(out: &mut Vec<u8>, polys: &[Poly]) {
    for poly in polys {
        out.extend_from_slice(&encode_poly(poly));
    }
}

/// Read a public key: exactly 8,800 bytes (`decodePublicKey`).
///
/// Returns `None` when the size is wrong or a coefficient is not below q.
#[must_use]
pub fn decode_public_key(bytes: &[u8]) -> Option<PublicKey> {
    decode_polys(bytes).map(|b| PublicKey { b })
}

/// Read a ciphertext, u then v: exactly 10,208 bytes (`decodeCiphertext`).
///
/// Returns `None` when the size is wrong or a coefficient is not below q.
#[must_use]
pub fn decode_ciphertext(bytes: &[u8]) -> Option<Ciphertext> {
    let (u, v) = bytes.split_at_checked(KEY_RANK * POLY_BYTES)?;
    Some(Ciphertext {
        u: decode_polys(u)?,
        v: decode_poly(v)?,
    })
}

/// Read an encryption to `parts` keys, c then each part: exactly
/// (28 + `parts`) × 352 bytes (`decodeEncryption`).
///
/// Returns `None` when `parts` is 0, the size is wrong or a coefficient is
/// not below q.
#[must_use]
pub fn decode_encryption(bytes: &[u8], parts: usize) -> Option<Encryption> {
    if parts == 0 || bytes.len() != (KEY_RANK + parts).checked_mul(POLY_BYTES)? {
        return None;
    }
    let (c, rest) = bytes.split_at_checked(KEY_RANK * POLY_BYTES)?;
    Some(Encryption {
        c: decode_polys(c)?,
        parts: rest
            .chunks_exact(POLY_BYTES)
            .map(decode_poly)
            .collect::<Option<Vec<_>>>()?,
    })
}

/// Read a balance message: exactly 64 bytes, one coefficient each
/// (`decodeMessage`; the end of a lattice Clawback's `ZKProof`).
///
/// Returns `None` when the size is wrong or a coefficient is over 2t = 46.
#[must_use]
pub fn decode_message(bytes: &[u8]) -> Option<Poly> {
    let bytes: &[u8; MESSAGE_BYTES] = bytes.try_into().ok()?;
    let limit = 2 * MAX_ADDS;
    if bytes.iter().any(|&b| b > limit) {
        return None;
    }
    Some(bytes.map(u64::from))
}

/// Write a balance message as its 64 bytes, the form [`decode_message`]
/// reads.
///
/// Returns `None` when a coefficient is over 2t = 46.
#[must_use]
pub fn encode_message(message: &Poly) -> Option<[u8; MESSAGE_BYTES]> {
    let mut out = [0u8; MESSAGE_BYTES];
    for (byte, &m) in out.iter_mut().zip(message) {
        *byte = u8::try_from(m).ok().filter(|&b| b <= 2 * MAX_ADDS)?;
    }
    Some(out)
}

/// The amount a balance message holds: the sum over j < 32 of
/// 2^j (m_j − t), from −t (2³² − 1) to t (2³² − 1) (`messageValue`).
///
/// Returns `None` when a coefficient is over 2t = 46.
///
/// ```
/// use xrpl_lattice::wire;
///
/// let mut message = [23; 64]; // t everywhere: 0
/// message[0] = 24;
/// message[3] = 24;
/// assert_eq!(wire::message_value(&message), Some(9));
/// message[63] = 47;
/// assert_eq!(wire::message_value(&message), None);
/// ```
#[must_use]
pub fn message_value(message: &Poly) -> Option<i64> {
    let limit = u64::from(2 * MAX_ADDS);
    if message.iter().any(|&m| m > limit) {
        return None;
    }
    let t = i64::from(MAX_ADDS);
    Some(
        message
            .iter()
            .take(AMOUNT_BITS)
            .enumerate()
            .map(|(j, &m)| {
                // m ≤ 46, j < 32.
                let m = i64::try_from(m).unwrap_or(0);
                (m - t) << j
            })
            .sum(),
    )
}

impl PublicKey {
    /// The key's 8,800 bytes, the form [`decode_public_key`] reads.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(RANDOMNESS_RANK * POLY_BYTES);
        append(&mut out, &self.b);
        out
    }
}

impl Ciphertext {
    /// The ciphertext's 10,208 bytes, u then v (`encode`).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((KEY_RANK + 1) * POLY_BYTES);
        append(&mut out, &self.u);
        out.extend_from_slice(&encode_poly(&self.v));
        out
    }
}

impl Encryption {
    /// The encryption's bytes, c then each part. A Send writes the first
    /// 10,208 (c and the sender's part) as `SenderEncryptedAmount` and one
    /// part, 352 bytes, in each of `DestinationEncryptedAmount` and
    /// `IssuerEncryptedAmount`.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((KEY_RANK + self.parts.len()) * POLY_BYTES);
        append(&mut out, &self.c);
        append(&mut out, &self.parts);
        out
    }
}

fn map2(
    a: &[Poly; KEY_RANK],
    b: &[Poly; KEY_RANK],
    f: fn(&Poly, &Poly) -> Poly,
) -> [Poly; KEY_RANK] {
    let mut out = [[0u64; DEGREE]; KEY_RANK];
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = f(x, y);
    }
    out
}

/// a + b, coefficient by coefficient, modulo q (`add`): the message of the
/// sum is the sum of the messages, and its level the sum of their levels.
#[must_use]
pub fn add(a: &Ciphertext, b: &Ciphertext) -> Ciphertext {
    Ciphertext {
        u: map2(&a.u, &b.u, ring::add),
        v: ring::add(&a.v, &b.v),
    }
}

/// a − b, coefficient by coefficient, modulo q (`subtract`).
#[must_use]
pub fn subtract(a: &Ciphertext, b: &Ciphertext) -> Ciphertext {
    Ciphertext {
        u: map2(&a.u, &b.u, ring::subtract),
        v: ring::subtract(&a.v, &b.v),
    }
}

/// The ciphertext the key of part `part` decrypts: (c, v_part) (`partOf`).
///
/// Returns `None` when the encryption has no such part.
#[must_use]
pub fn part_of(encryption: &Encryption, part: usize) -> Option<Ciphertext> {
    Some(Ciphertext {
        u: encryption.c,
        v: *encryption.parts.get(part)?,
    })
}

/// (0, 0): the trivial ciphertext of a zero transfer, the empty inbox
/// (`zeroTransfer`).
#[must_use]
pub fn zero_transfer() -> Ciphertext {
    Ciphertext {
        u: [[0; DEGREE]; KEY_RANK],
        v: [0; DEGREE],
    }
}

/// (0, Δ t) with t on every coefficient: the trivial ciphertext of a zero
/// balance, the empty spending balance and issuer mirror (`zeroBalance`).
#[must_use]
pub fn zero_balance() -> Ciphertext {
    Ciphertext {
        u: [[0; DEGREE]; KEY_RANK],
        v: [DELTA * u64::from(MAX_ADDS); DEGREE],
    }
}

/// (0, Δ m mod q): the trivial ciphertext of a message, which every key
/// decrypts (`trivial`). Convert and ConvertBack use it for their public
/// amount.
#[must_use]
pub fn trivial(message: &Poly) -> Ciphertext {
    let mut v = [0u64; DEGREE];
    for (o, &m) in v.iter_mut().zip(message) {
        *o = ring::reduce(i128::from(DELTA) * i128::from(m));
    }
    Ciphertext {
        u: [[0; DEGREE]; KEY_RANK],
        v,
    }
}

/// The transfer message of an amount: its bits in the first 32
/// coefficients (`amountMessage`).
#[must_use]
pub fn amount_message(amount: u32) -> Poly {
    let mut out = [0u64; DEGREE];
    for (j, c) in out.iter_mut().take(AMOUNT_BITS).enumerate() {
        *c = u64::from((amount >> j) & 1);
    }
    out
}
