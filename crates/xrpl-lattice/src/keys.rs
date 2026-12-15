//! Secret keys, public keys, encryption and decryption.
//!
//! A secret key is (s, e): 28 and 25 polynomials with coefficients 0 or 1.
//! Its public key is b = Aᵀs + e mod q, with the protocol's fixed matrix A
//! (`lether_public_key`). An encryption of a message m to the keys
//! b₁ … bₙ, with randomness r (25 polynomials), e_u (28) and y (n), is
//! c = A r + e_u and v_i = ⟨b_i, r⟩ + y_i + Δ m, each mod q
//! (`lether_encrypt`); the ciphertext of key i is (c, v_i). The key decrypts
//! (u, v) to round((v − ⟨u, s⟩) / Δ) mod 2t + 2, coefficient by coefficient.
//!
//! [`SecretKey::public_key`] and [`encrypt_with`] compute byte for byte what
//! XRPLF/lether's `lether_public_key` and `lether_encrypt` compute
//! (`xrpld/lether-common.c` at `e873392`), for any s, e and randomness: the
//! tests check them against LE's own demo data and, when it is built, the C
//! itself.
//!
//! Neither `xrpld` nor LE defines how a key or an encryption's randomness is
//! drawn (xrpld's tests draw them from `mt19937_64`). Here,
//! [`SecretKey::from_seed`] expands 32 bytes with SHAKE256 into the bits of
//! s and e, and [`encrypt`] expands 32 bytes of coins into ternary r, e_u and
//! y (each coefficient −1, 0 or 1, as xrpld's tests draw them): the caller
//! brings the randomness, from the operating system. These are this crate's
//! rules, so the same seed gives the same key only here.
//!
//! Every function here that touches a secret runs in constant time: no
//! branch, index or division depends on s, e, the randomness or a decrypted
//! message. The secrets are wiped when dropped and never printed.
//!
//! ```
//! use xrpl_lattice::keys::{encrypt, SecretKey};
//! use xrpl_lattice::wire;
//!
//! let alice = SecretKey::from_seed(&[1; 32]); // 32 random bytes, in real use
//! let bob = SecretKey::from_seed(&[2; 32]);
//! let keys = [&alice.public_key(), &bob.public_key()];
//! let sent = encrypt(&keys, &wire::amount_message(40), &[3; 32]).ok_or("keys")?;
//! assert_eq!(bob.decrypt(&wire::part_of(&sent, 1).ok_or("part")?).transfer_value(), 40);
//! # Ok::<(), &'static str>(())
//! ```

use alloc::vec::Vec;
use core::fmt;

use sha3::digest::{ExtendableOutput, Update, XofReader};
use sha3::Shake256;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::params::{AMOUNT_BITS, DEGREE, DELTA, KEY_RANK, MAX_ADDS, RANDOMNESS_RANK};
use crate::pp::A;
use crate::ring;
use crate::wire::{Ciphertext, Encryption, Poly, PublicKey};

/// Coefficients of s.
const S_LEN: usize = KEY_RANK * DEGREE;
/// Coefficients of e, and of r.
const E_LEN: usize = RANDOMNESS_RANK * DEGREE;

/// The domain of [`SecretKey::from_seed`]'s SHAKE256.
const KEYGEN_DOMAIN: &[u8] = b"halcyon-xrpl-lattice keygen v1";
/// The domain of [`Randomness::from_coins`]' SHAKE256.
const ENCRYPT_DOMAIN: &[u8] = b"halcyon-xrpl-lattice encrypt v1";

/// Polynomial `k` of A (row-major, M × N): `lether_pp_A[k * 64 ..]`.
fn a_poly(k: usize) -> &'static [i64; DEGREE] {
    const ZERO: [i64; DEGREE] = [0; DEGREE];
    A.get(k * DEGREE..(k + 1) * DEGREE)
        .and_then(|p| <&[i64; DEGREE]>::try_from(p).ok())
        // k < M × N always: the callers' loops are bounded by the ranks.
        .unwrap_or(&ZERO)
}

/// Polynomial `k` of a flat list of coefficients.
fn poly_at(flat: &[i64], k: usize) -> &[i64; DEGREE] {
    const ZERO: [i64; DEGREE] = [0; DEGREE];
    flat.get(k * DEGREE..(k + 1) * DEGREE)
        .and_then(|p| <&[i64; DEGREE]>::try_from(p).ok())
        .unwrap_or(&ZERO)
}

/// Reduce an accumulator into a polynomial in [0, q).
fn reduce_poly(acc: &[i128; DEGREE]) -> Poly {
    let mut out = [0u64; DEGREE];
    for (o, &x) in out.iter_mut().zip(acc) {
        *o = ring::reduce(x);
    }
    out
}

/// A polynomial in [0, q) as centred `i64`s.
fn centred(poly: &Poly) -> [i64; DEGREE] {
    let mut out = [0i64; DEGREE];
    for (o, &x) in out.iter_mut().zip(poly) {
        *o = ring::centre(ring::reduce(i128::from(x)));
    }
    out
}

/// s and e, each coefficient 0 or 1, wiped on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
struct Secret {
    s: [i64; S_LEN],
    e: [i64; E_LEN],
}

/// A lattice secret key (s, e). It is wiped when dropped, and `Debug`
/// prints nothing of it.
pub struct SecretKey(alloc::boxed::Box<Secret>);

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey { .. }")
    }
}

impl SecretKey {
    /// The key of a 32-byte seed: SHAKE256("halcyon-xrpl-lattice keygen v1"
    /// ‖ seed) gives 424 bytes, whose bits, least significant first, are the
    /// 1,792 coefficients of s and then the 1,600 of e. This crate's own
    /// derivation (xrpld defines none): the seed should be 32 bytes from the
    /// operating system's random source, kept as secret as the key.
    #[must_use]
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        let mut xof = Shake256::default();
        xof.update(KEYGEN_DOMAIN);
        xof.update(seed);
        let mut reader = xof.finalize_xof();
        let mut bytes = Zeroizing::new([0u8; (S_LEN + E_LEN) / 8]);
        reader.read(bytes.as_mut());
        let mut secret = alloc::boxed::Box::new(Secret {
            s: [0; S_LEN],
            e: [0; E_LEN],
        });
        let bits = bytes
            .iter()
            .flat_map(|&byte| (0..8).map(move |k| i64::from((byte >> k) & 1)));
        for (slot, bit) in secret.s.iter_mut().chain(secret.e.iter_mut()).zip(bits) {
            *slot = bit;
        }
        SecretKey(secret)
    }

    /// The key of its s (1,792 coefficients) and e (1,600), each 0 or 1:
    /// polynomial after polynomial, as `lether_public_key` takes them.
    ///
    /// Returns `None` when a coefficient is neither 0 nor 1.
    #[must_use]
    pub fn from_bits(
        s: &[u8; KEY_RANK * DEGREE],
        e: &[u8; RANDOMNESS_RANK * DEGREE],
    ) -> Option<Self> {
        // One verdict for all, without a branch on any one coefficient.
        let over = s.iter().chain(e.iter()).fold(0u8, |acc, &b| acc | (b >> 1));
        if over != 0 {
            return None;
        }
        let mut secret = alloc::boxed::Box::new(Secret {
            s: [0; S_LEN],
            e: [0; E_LEN],
        });
        for (slot, &b) in secret.s.iter_mut().zip(s.iter()) {
            *slot = i64::from(b);
        }
        for (slot, &b) in secret.e.iter_mut().zip(e.iter()) {
            *slot = i64::from(b);
        }
        Some(SecretKey(secret))
    }

    /// s (1,792 coefficients, each 0 or 1), for the prover's witness.
    pub(crate) fn s(&self) -> &[i64] {
        &self.0.s
    }

    /// e (1,600 coefficients, each 0 or 1), for the prover's witness.
    pub(crate) fn e(&self) -> &[i64] {
        &self.0.e
    }

    /// The public key b = Aᵀs + e mod q (`lether_public_key`).
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        let mut b = [[0u64; DEGREE]; RANDOMNESS_RANK];
        let mut acc = Zeroizing::new([0i128; DEGREE]);
        for (i, out) in b.iter_mut().enumerate() {
            for (a, &e) in acc.iter_mut().zip(poly_at(&self.0.e, i)) {
                *a = i128::from(e);
            }
            for j in 0..KEY_RANK {
                ring::mul_acc(
                    &mut acc,
                    a_poly(j * RANDOMNESS_RANK + i),
                    poly_at(&self.0.s, j),
                );
            }
            *out = reduce_poly(&acc);
        }
        PublicKey { b }
    }

    /// Decrypt a ciphertext (u, v) under this key: round((v − ⟨u, s⟩) / Δ)
    /// mod 48 on each coefficient, as xrpld's tests decrypt (`decryptRaw`,
    /// `messageOf`), in constant time.
    ///
    /// A ciphertext of a balance that took more than t = 23 fresh
    /// ciphertexts since its last refresh, or of another key, decrypts to
    /// noise.
    #[must_use]
    pub fn decrypt(&self, ciphertext: &Ciphertext) -> DecryptedMessage {
        let mut product = Zeroizing::new([0i128; DEGREE]);
        let mut u = [0i64; DEGREE];
        for (j, poly) in ciphertext.u.iter().enumerate() {
            for (x, &c) in u.iter_mut().zip(poly) {
                *x = ring::centre(ring::reduce(i128::from(c)));
            }
            ring::mul_acc(&mut product, &u, poly_at(&self.0.s, j));
        }
        let mut message = [0u8; DEGREE];
        for ((m, &v), &p) in message.iter_mut().zip(&ciphertext.v).zip(product.iter()) {
            let mut raw = ring::centre(ring::reduce(i128::from(v) - p));
            *m = ring::round_message(raw);
            raw.zeroize();
        }
        DecryptedMessage { message }
    }
}

/// A decrypted message: 64 coefficients in [0, 47]. Wiped when dropped;
/// `Debug` prints nothing of it.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct DecryptedMessage {
    message: [u8; DEGREE],
}

impl fmt::Debug for DecryptedMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DecryptedMessage { .. }")
    }
}

impl DecryptedMessage {
    /// The coefficients, each in [0, 47].
    #[must_use]
    pub fn coefficients(&self) -> &[u8; DEGREE] {
        &self.message
    }

    /// The value of a balance message: the sum over j < 32 of
    /// 2^j (m_j − t). The zero balance is 0.
    #[must_use]
    pub fn balance_value(&self) -> i64 {
        let t = i64::from(MAX_ADDS);
        self.message
            .iter()
            .take(AMOUNT_BITS)
            .enumerate()
            .fold(0, |acc, (j, &m)| acc + ((i64::from(m) - t) << j))
    }

    /// The value of a transfer message: the sum over j < 32 of 2^j m_j.
    #[must_use]
    pub fn transfer_value(&self) -> u64 {
        self.message
            .iter()
            .take(AMOUNT_BITS)
            .enumerate()
            .fold(0, |acc, (j, &m)| acc + (u64::from(m) << j))
    }
}

/// An encryption's randomness: r (1,600 coefficients), e_u (1,792) and
/// y (64 a part). Wiped when dropped; `Debug` prints only the number of
/// parts.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Randomness {
    r: Vec<i64>,
    eu: Vec<i64>,
    y: Vec<i64>,
}

impl fmt::Debug for Randomness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Randomness")
            .field("parts", &self.parts())
            .finish_non_exhaustive()
    }
}

impl Randomness {
    /// Randomness as `lether_encrypt` takes it: r (25 polynomials), e_u (28)
    /// and y (one polynomial a part), any `i64`s.
    ///
    /// Returns `None` when r or e_u is of another size, or y is not a whole
    /// number (one or more) of polynomials.
    #[must_use]
    pub fn new(r: Vec<i64>, eu: Vec<i64>, y: Vec<i64>) -> Option<Self> {
        let made = Randomness { r, eu, y };
        let fits = made.r.len() == E_LEN
            && made.eu.len() == S_LEN
            && !made.y.is_empty()
            && made.y.len().is_multiple_of(DEGREE);
        fits.then_some(made)
    }

    /// Ternary randomness for `parts` parts from 32 bytes of coins:
    /// SHAKE256("halcyon-xrpl-lattice encrypt v1" ‖ coins) gives 8 bytes a
    /// coefficient, x, and the coefficient is ⌊3x / 2⁶⁴⌋ − 1, for r, then
    /// e_u, then y. This crate's own rule; the coins should be 32 fresh bytes
    /// from the operating system's random source, used once.
    #[must_use]
    pub fn from_coins(coins: &[u8; 32], parts: usize) -> Self {
        let mut xof = Shake256::default();
        xof.update(ENCRYPT_DOMAIN);
        xof.update(coins);
        let mut reader = xof.finalize_xof();
        let mut draw = |n: usize| -> Vec<i64> {
            let mut out = Vec::with_capacity(n);
            let mut word = Zeroizing::new([0u8; 8]);
            for _ in 0..n {
                reader.read(word.as_mut());
                let x = u128::from(u64::from_le_bytes(*word));
                // (3x) >> 64 is 0, 1 or 2.
                #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                let t = ((x * 3) >> 64) as i64;
                out.push(t - 1);
            }
            out
        };
        let r = draw(E_LEN);
        let eu = draw(S_LEN);
        let y = draw(parts.saturating_mul(DEGREE));
        Randomness { r, eu, y }
    }

    /// r (1,600 coefficients), for the prover's witness.
    pub(crate) fn r(&self) -> &[i64] {
        &self.r
    }

    /// The number of parts y is for.
    fn parts(&self) -> usize {
        self.y.len() / DEGREE
    }
}

/// Encrypt `message` to `keys` with fresh ternary randomness drawn from
/// `coins` ([`Randomness::from_coins`]): [`encrypt_with`].
///
/// Returns `None` when `keys` is empty.
#[must_use]
pub fn encrypt(keys: &[&PublicKey], message: &Poly, coins: &[u8; 32]) -> Option<Encryption> {
    if keys.is_empty() {
        return None;
    }
    encrypt_with(keys, message, &Randomness::from_coins(coins, keys.len()))
}

/// Encrypt `message` to `keys` with the given randomness:
/// c = A r + e_u and v_i = ⟨b_i, r⟩ + y_i + Δ m, each mod q, exactly as
/// `lether_encrypt` computes them (the message and the keys are taken
/// centred, as there).
///
/// Returns `None` when the randomness is for another number of parts than
/// there are keys.
#[must_use]
pub fn encrypt_with(
    keys: &[&PublicKey],
    message: &Poly,
    randomness: &Randomness,
) -> Option<Encryption> {
    if keys.is_empty() || keys.len() != randomness.parts() {
        return None;
    }
    let mut acc = Zeroizing::new([0i128; DEGREE]);
    let mut c = [[0u64; DEGREE]; KEY_RANK];
    for (i, out) in c.iter_mut().enumerate() {
        for (a, &e) in acc.iter_mut().zip(poly_at(&randomness.eu, i)) {
            *a = i128::from(e);
        }
        for j in 0..RANDOMNESS_RANK {
            ring::mul_acc(
                &mut acc,
                a_poly(i * RANDOMNESS_RANK + j),
                poly_at(&randomness.r, j),
            );
        }
        *out = reduce_poly(&acc);
    }
    let m = Zeroizing::new(centred(message));
    let mut parts = Vec::with_capacity(keys.len());
    for (i, key) in keys.iter().enumerate() {
        for ((a, &y), &mk) in acc.iter_mut().zip(poly_at(&randomness.y, i)).zip(m.iter()) {
            *a = i128::from(y) + i128::from(DELTA) * i128::from(mk);
        }
        for (j, b) in key.b.iter().enumerate() {
            ring::mul_acc(&mut acc, &centred(b), poly_at(&randomness.r, j));
        }
        parts.push(reduce_poly(&acc));
    }
    Some(Encryption { c, parts })
}
