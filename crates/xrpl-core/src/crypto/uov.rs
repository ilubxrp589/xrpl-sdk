//! UOV keys: Unbalanced Oil and Vinegar, the parameter set OV-Ip (GF(256),
//! 119 variables, 45 equations) with a compressed public key ("pkc"), as
//! XRPLF's UOV branches of `xrpld` sign with it ([`KeyType::Uov`](crate::address::KeyType::Uov)).
//! Needs the `pq` feature.
//!
//! `xrpld` builds pqov at commit `fac2ec1fe6d8ea508eab4b98eb5341e1eed930a4`
//! (round 3 of the NIST additional-signatures process) with
//! `_OV256_119_45 _OV_PKC` and no patch (`cmake/deps/pqov.cmake:11-28` at
//! `xrplf/alphanet-uov-falcon` `8b755aec22` and at `xrplf/uov`
//! `666fc1d9d2`). This module is a port of that code's portable path to safe
//! Rust: `src/ov.c`, `src/ov_keypair.c`, `src/ov_keypair_computation.c`,
//! `src/ov_publicmap.c`, `src/ref/blas_matrix_ref.c` and
//! `utils/utils_prng.c` (pqov is CC0 or Apache-2.0), following the layout of
//! xrpl.js's `ov.ts`. Every implementation of pqov computes the same
//! functions (one known-answer digest for all of them in pqov's
//! `SHA256SUMS`), so these are the bytes an `xrpld` makes whether it runs the
//! portable code or the AVX2 code.
//!
//! | | Bytes | What |
//! |---|---|---|
//! | Secret | [`SEED_LEN`] (32) | the seed every part of the key is derived from (`sk_seed`) |
//! | Public key | [`PUBLIC_KEY_LEN`] (46,591) | `pk_seed` (16) ‖ `P3` (45 × 1,035): pqov's `cpk_t` |
//! | Signature | [`SIGNATURE_LEN`] (135) | `w` (119) ‖ `salt` (16): `ov_sign`'s output, no message appended |
//! | Expanded public key | [`EXPANDED_PUBLIC_KEY_LEN`] (321,300) | `P1` ‖ `P2` ‖ `P3`, made to verify |
//! | Expanded secret key | [`EXPANDED_SECRET_KEY_LEN`] (278,087) | `sk_seed` ‖ `O` ‖ `P1` ‖ `S`: pqov's `sk_t` ([`SecretKey::to_bytes`]) |
//!
//! On the ledger a UOV key never travels as it is: a `PQKeySet` publishes its
//! 46,593-byte **key form** `F0 01` ‖ public key, and a transaction names it
//! by the 21-byte reference `F1` ‖ key id (see [`pq_key`](super::pq_key)).
//!
//! # Keys from a seed
//!
//! The 32-byte seed of an account key is SHA-512Half of the 16 bytes of an
//! ordinary `s…` family seed ([`derive_seed`]; `seedFromFamilySeed`,
//! `PQPublicKey.cpp:609-613` at the 12-05 `xrplf/uov` pin and the same in
//! every later UOV branch). The `validator-keys` tool draws a validator's 32
//! bytes at random instead. From the seed (`generate_keypair_pkc`,
//! `src/ov_keypair.c`):
//!
//! 1. SHAKE256(seed) gives `pk_seed` (16 bytes) and the secret matrix `O`
//!    (74 × 45 bytes, by column);
//! 2. AES-128-CTR keyed by `pk_seed` (nonce 0, a 32-bit big-endian counter
//!    from 0, all ten rounds) gives `P1` (upper triangular, 74 × 74) and `P2`
//!    (74 × 45), each entry 45 bytes, one per equation;
//! 3. `P3` = the upper triangle of `Oᵀ(P1·O + P2)`, and
//!    `S` = `(P1 + P1ᵀ)·O + P2`.
//!
//! # Signatures
//!
//! A signature (`ov_sign_core`, `src/ov.c`) draws a 16-byte salt from the
//! operating system's random source, as `xrpld` does (OpenSSL's
//! `RAND_bytes`): two signatures over one message differ, and each
//! verifies. With the salt fixed ([`sign_with_salt`]) a signature is
//! deterministic, which is how the known-answer tests check it. The target is
//! SHAKE256(message ‖ salt) (45 bytes); the vinegar is SHAKE256(message ‖
//! salt ‖ seed ‖ ctr) (74 bytes) for ctr = 0, 1, …, at most 256 times, until
//! the linear system it gives is solvable.
//!
//! The message is whatever is signed, with no hashing and no context string:
//! the raw signing data of a transaction, a multi-signature, a manifest or a
//! validator list (`STX\0`, `SMT\0`, `MAN\0` and the fields), and the 32-byte
//! signing hash of a validation or a proposal (`STValidation.cpp:133-141`,
//! `RCLCxPeerPos.cpp:43-52` at `xrplf/uov` `666fc1d9d2`).
//!
//! Key generation and signing touch secret values only through arithmetic,
//! as pqov's portable code does: no table lookup and no branch depends on a
//! secret (the only visible outcome is whether a vinegar attempt gave a
//! solvable system, as in pqov). Verification handles public values only.
//!
//! ```
//! use xrpl_core::crypto::uov;
//!
//! let seed = [7u8; uov::SEED_LEN];
//! let public_key = uov::public_key(&seed)?;
//! assert_eq!(public_key.len(), uov::PUBLIC_KEY_LEN);
//! let signature = uov::sign(&seed, b"STX\0...the fields...")?;
//! assert_eq!(signature.len(), uov::SIGNATURE_LEN);
//! assert!(uov::verify(&public_key, b"STX\0...the fields...", &signature)?);
//! assert!(!uov::verify(&public_key, b"STX\0...other fields...", &signature)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! # The tests
//!
//! The port is checked byte for byte against pqov's own 100-entry NIST
//! known-answer file for OV-Ip-pkc, regenerated in full and hashed (SHA-256
//! `cf1de4ef…f592`, pqov's `SHA256SUMS`); against the UOV vectors of
//! `xrpld` and xrpl.js; and against pqov `fac2ec1`'s reference C, compiled
//! as a test-only oracle, on random seeds, salts and messages.

use crate::CoreError;
use aes::Aes128;
use ctr::cipher::{KeyIvInit, StreamCipher};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, format, vec, vec::Vec};

/// Variables (`_PUB_N`, `src/params.h`).
const N: usize = 119;
/// Equations (`_PUB_M`), and oil variables (`_O`).
const M: usize = 45;
/// Oil variables (`_O`).
const O: usize = M;
/// Vinegar variables (`_V` = 119 − 45).
const V: usize = N - M;
/// The public seed `P1` and `P2` are expanded from (`LEN_PKSEED`).
const PK_SEED_LEN: usize = 16;
/// Entries of `P1` (upper triangular, `V × V`, packed by row).
const P1_ENTRIES: usize = V * (V + 1) / 2;
/// Entries of `P2` and of `S` (`V × O`, by row).
const P2_ENTRIES: usize = V * O;
/// Entries of `P3` (upper triangular, `O × O`, packed by row).
const P3_ENTRIES: usize = O * (O + 1) / 2;
/// Bytes of `P1` (`_PK_P1_BYTE`).
const P1_LEN: usize = M * P1_ENTRIES;
/// Bytes of `P2` (`_PK_P2_BYTE`), and of `S`.
const P2_LEN: usize = M * P2_ENTRIES;
/// Bytes of `P3` (`_PK_P3_BYTE`).
const P3_LEN: usize = M * P3_ENTRIES;

/// The length of a UOV secret seed (`LEN_SKSEED`): every part of a key comes
/// from these 32 bytes.
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::SEED_LEN, 32);
/// ```
pub const SEED_LEN: usize = 32;

/// The length of a salt (`_SALT_BYTE`): the last 16 bytes of a signature.
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::SALT_LEN, 16);
/// ```
pub const SALT_LEN: usize = 16;

/// The length of a compressed public key: `pk_seed` (16) ‖ `P3` (46,575),
/// pqov's `OV_PK_COMPRESSED_BYTES` (`kPublicKeyBytes`, `PQPublicKey.cpp:51-53`
/// at the 12-05 `xrplf/uov` pin).
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::PUBLIC_KEY_LEN, 46_591);
/// ```
pub const PUBLIC_KEY_LEN: usize = PK_SEED_LEN + P3_LEN;

/// The length of a signature: `w` (119) ‖ `salt` (16), pqov's
/// `OV_SIGNATUREBYTES`. A `TxnSignature` of this length has the one-byte
/// length prefix `87`; [`verify`] refuses any other length, as `xrpld` does
/// before it calls pqov (`PQPublicKey.cpp:525, 562` at the 12-05 pin).
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::SIGNATURE_LEN, 135);
/// ```
pub const SIGNATURE_LEN: usize = N + SALT_LEN;

/// The length of an expanded public key, `P1` ‖ `P2` ‖ `P3` (pqov's
/// `OV_PK_UNCOMPRESSED_BYTES`): what [`verify`] computes from a public key.
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::EXPANDED_PUBLIC_KEY_LEN, 321_300);
/// ```
pub const EXPANDED_PUBLIC_KEY_LEN: usize = P1_LEN + P2_LEN + P3_LEN;

/// The length of an expanded secret key, `sk_seed` ‖ `O` ‖ `P1` ‖ `S` (pqov's
/// `OV_SK_UNCOMPRESSED_BYTES`, the `sk` of its known-answer file).
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::EXPANDED_SECRET_KEY_LEN, 278_087);
/// ```
pub const EXPANDED_SECRET_KEY_LEN: usize = SEED_LEN + V * O + P1_LEN + P2_LEN;

/// The most vinegar vectors a signature tries (`MAX_ATTEMPT_VINEGAR`,
/// `src/ov.c`); the counter that tells them apart is one byte.
pub const MAX_VINEGAR_ATTEMPTS: usize = 256;

/// 64-bit words that hold one matrix entry: 45 bytes, one per equation,
/// padded to 48. Every entry of `P1`, `P2`, `P3` and `S` is one of these.
const WORDS: usize = 6;
type Lane = [u64; WORDS];
/// The low bit of each byte of a word.
const LOW: u64 = 0x0101_0101_0101_0101;
/// A field element times x⁰ … x⁷, each in the low byte of a word.
type Powers = [u64; 8];
/// x⁸ = x⁴ + x³ + x + 1 (the AES polynomial, 0x11B).
const REDUCTION: u8 = 0x1B;

/// x · `a` in GF(256), with no branch on `a`.
fn xtime(a: u8) -> u8 {
    (a << 1) ^ (a >> 7).wrapping_mul(REDUCTION)
}

/// `a` · `b` in GF(256), by shifts and masks (pqov's `gf256_mul`): the same
/// time for every input.
fn gf_mul(a: u8, b: u8) -> u8 {
    let mut product = 0u8;
    let mut shifted = a;
    for bit in 0..8 {
        product ^= shifted & 0u8.wrapping_sub((b >> bit) & 1);
        shifted = xtime(shifted);
    }
    product
}

/// `a`⁻¹ = `a`²⁵⁴ in GF(256) (0 for 0), by a fixed chain of squarings: the
/// exponent is public, so the time does not depend on `a`.
fn gf_inv(a: u8) -> u8 {
    let mut power = a;
    let mut result = 1u8;
    // a^2, a^4, …, a^128, and their product a^(2+4+…+128) = a^254.
    for _ in 0..7 {
        power = gf_mul(power, power);
        result = gf_mul(result, power);
    }
    result
}

/// 1 if `x` is not zero, else 0, with no branch.
fn nonzero(x: u8) -> u8 {
    u8::from(x != 0)
}

/// `s` · x^k for k = 0 … 7.
fn powers(s: u8) -> Powers {
    let mut out = [0u64; 8];
    let mut power = s;
    for slot in &mut out {
        *slot = u64::from(power);
        power = xtime(power);
    }
    out
}

/// `acc` += `s` · `vec` over one entry, where `p` = [`powers`]`(s)`: bit k of
/// each byte of `vec` selects `s` · x^k by a multiplication by 0 or 1 in each
/// byte (no lookup, no branch).
#[inline(always)]
fn madd(acc: &mut Lane, vec: &Lane, p: &Powers) {
    let [p0, p1, p2, p3, p4, p5, p6, p7] = *p;
    for (a, &v) in acc.iter_mut().zip(vec.iter()) {
        *a ^= (v & LOW).wrapping_mul(p0)
            ^ ((v >> 1) & LOW).wrapping_mul(p1)
            ^ ((v >> 2) & LOW).wrapping_mul(p2)
            ^ ((v >> 3) & LOW).wrapping_mul(p3)
            ^ ((v >> 4) & LOW).wrapping_mul(p4)
            ^ ((v >> 5) & LOW).wrapping_mul(p5)
            ^ ((v >> 6) & LOW).wrapping_mul(p6)
            ^ ((v >> 7) & LOW).wrapping_mul(p7);
    }
}

/// One entry (45 bytes) as a lane.
fn lane(bytes: &[u8]) -> Lane {
    let mut padded = [0u8; WORDS * 8];
    for (out, byte) in padded.iter_mut().zip(bytes.iter().take(M)) {
        *out = *byte;
    }
    let mut lane = [0u64; WORDS];
    let (words, _) = padded.as_chunks::<8>();
    for (word, chunk) in lane.iter_mut().zip(words.iter()) {
        *word = u64::from_le_bytes(*chunk);
    }
    lane
}

/// The 45 bytes of a lane, then 3 bytes of padding (zero).
fn lane_bytes(lane: &Lane) -> [u8; WORDS * 8] {
    let mut out = [0u8; WORDS * 8];
    let (chunks, _) = out.as_chunks_mut::<8>();
    for (chunk, word) in chunks.iter_mut().zip(lane.iter()) {
        *chunk = word.to_le_bytes();
    }
    out
}

/// Append the 45 bytes of each entry of `lanes` to `out`.
fn extend_with_entries<'a>(out: &mut Vec<u8>, lanes: impl IntoIterator<Item = &'a Lane>) {
    for entry in lanes {
        out.extend(lane_bytes(entry).iter().take(M));
    }
}

/// The (row, column) of each entry of an upper triangular `n × n` matrix
/// packed by row, from `first`: (first, first), (first, first + 1), …
fn upper_triangle(first: usize, n: usize) -> impl Iterator<Item = (usize, usize)> {
    (first..n).flat_map(move |r| (r..n).map(move |c| (r, c)))
}

/// `pqov`'s public-input generator (`prng_gen_publicinputs`,
/// `utils/utils_prng.c`): AES-128-CTR keyed by `pk_seed`, nonce 0 and a
/// 32-bit big-endian counter from 0, over `len` bytes.
fn public_inputs(pk_seed: &[u8; PK_SEED_LEN], len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let mut cipher = ctr::Ctr32BE::<Aes128>::new(pk_seed.into(), &[0u8; 16].into());
    cipher.apply_keystream(&mut out);
    out
}

/// SHAKE256 over `parts`, concatenated, into `out`.
fn shake256(parts: &[&[u8]], out: &mut [u8]) {
    use shake::{ExtendableOutput, Update, XofReader};
    let mut hasher = shake::Shake256::default();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize_xof().read(out);
}

/// What a seed expands to, before `P3` and `S` are computed: the public seed,
/// `O` (by column, as pqov stores it, and as [`powers`] by row), `P1` and
/// `F2` = `P1·O + P2`.
struct Expansion {
    pk_seed: [u8; PK_SEED_LEN],
    /// `O` as SHAKE256 gives it: column i is bytes `i·V .. (i+1)·V`.
    o: Zeroizing<Vec<u8>>,
    /// [`powers`] of `O(row, column)`, by row: `o_rows[row][column]`.
    o_rows: Zeroizing<Vec<[Powers; O]>>,
    p1: Vec<Lane>,
    /// `P1·O + P2`, by row (`V` rows of `O` entries).
    f2: Zeroizing<Vec<[Lane; O]>>,
}

/// For each packed entry (r, c) of `P1`, `target[r][j]` += `P1(r, c)·O(c, j)`
/// (`batch_trimat_madd`), or with `transpose`, `target[c][j]` +=
/// `P1(r, c)·O(r, j)` (`batch_trimatTr_madd`).
fn add_p1_times_o(target: &mut [[Lane; O]], p1: &[Lane], o_rows: &[[Powers; O]], transpose: bool) {
    for (entry, (r, c)) in p1.iter().zip(upper_triangle(0, V)) {
        let (row, source) = if transpose { (c, r) } else { (r, c) };
        let (Some(row), Some(source)) = (target.get_mut(row), o_rows.get(source)) else {
            continue;
        };
        for (acc, p) in row.iter_mut().zip(source.iter()) {
            madd(acc, entry, p);
        }
    }
}

/// `generate_keypair_pkc` up to `calculate_F2_P3`: `pk_seed` ‖ `O` from the
/// seed, `P1` ‖ `P2` from `pk_seed`, and `F2`.
fn expand(seed: &[u8; SEED_LEN]) -> Expansion {
    let mut buf = Zeroizing::new(vec![0u8; PK_SEED_LEN + V * O]);
    shake256(&[seed], &mut buf);
    let mut pk_seed = [0u8; PK_SEED_LEN];
    for (out, byte) in pk_seed.iter_mut().zip(buf.iter()) {
        *out = *byte;
    }
    let o = Zeroizing::new(buf.iter().skip(PK_SEED_LEN).copied().collect::<Vec<u8>>());
    let mut o_rows = Zeroizing::new(vec![[[0u64; 8]; O]; V]);
    for (column, values) in o.chunks_exact(V).enumerate() {
        for (row, &value) in o_rows.iter_mut().zip(values.iter()) {
            if let Some(slot) = row.get_mut(column) {
                *slot = powers(value);
            }
        }
    }
    let stream = public_inputs(&pk_seed, P1_LEN + P2_LEN);
    let (p1_bytes, p2_bytes) = stream.split_at(P1_LEN);
    let p1: Vec<Lane> = p1_bytes.chunks_exact(M).map(lane).collect();
    let mut f2 = Zeroizing::new(vec![[[0u64; WORDS]; O]; V]);
    for (row, entries) in f2.iter_mut().zip(p2_bytes.chunks_exact(M * O)) {
        for (slot, entry) in row.iter_mut().zip(entries.chunks_exact(M)) {
            *slot = lane(entry);
        }
    }
    add_p1_times_o(&mut f2, &p1, &o_rows, false);
    Expansion {
        pk_seed,
        o,
        o_rows,
        p1,
        f2,
    }
}

/// The compressed public key `pk_seed` ‖ `P3`, where `P3` is the upper
/// triangle of `Oᵀ·F2` (`batch_upper_matTr_x_mat`): an entry off the
/// diagonal is `(OᵀF2)(i, j) + (OᵀF2)(j, i)`.
fn compressed_public_key(expansion: &Expansion) -> Vec<u8> {
    let mut full = Zeroizing::new(vec![[[0u64; WORDS]; O]; O]);
    for (f2_row, o_row) in expansion.f2.iter().zip(expansion.o_rows.iter()) {
        for (full_row, p) in full.iter_mut().zip(o_row.iter()) {
            for (acc, entry) in full_row.iter_mut().zip(f2_row.iter()) {
                madd(acc, entry, p);
            }
        }
    }
    let mut public_key = Vec::with_capacity(PUBLIC_KEY_LEN);
    public_key.extend_from_slice(&expansion.pk_seed);
    let zero = [0u64; WORDS];
    for (i, j) in upper_triangle(0, O) {
        let upper = full.get(i).and_then(|r| r.get(j)).unwrap_or(&zero);
        let mut entry = *upper;
        if i != j {
            let lower = full.get(j).and_then(|r| r.get(i)).unwrap_or(&zero);
            for (a, b) in entry.iter_mut().zip(lower.iter()) {
                *a ^= b;
            }
        }
        extend_with_entries(&mut public_key, [&entry]);
    }
    public_key
}

/// A UOV secret key, expanded from its seed as `ov_sign` uses it: `O`,
/// `P1` and `S` = `(P1 + P1ᵀ)·O + P2` (pqov's `sk_t`). Wiped on drop; `Debug`
/// shows nothing of it.
///
/// Expanding costs about as much as making the public key, so a key that
/// signs many times should be expanded once and kept.
///
/// ```
/// use xrpl_core::crypto::uov::{self, SecretKey};
///
/// let seed = [3u8; uov::SEED_LEN];
/// let key = SecretKey::from_seed(&seed);
/// let signature = key.sign_with_salt(b"hello", &[0xA5; uov::SALT_LEN])?;
/// // The same bytes as signing from the seed with the same salt.
/// assert_eq!(signature, uov::sign_with_salt(&seed, b"hello", &[0xA5; uov::SALT_LEN])?);
/// assert!(uov::verify(&uov::public_key(&seed)?, b"hello", &signature)?);
/// assert!(!format!("{key:?}").contains("03"));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey {
    seed: [u8; SEED_LEN],
    /// `O` by column (`V` bytes each), as pqov stores it.
    o: Vec<u8>,
    p1: Vec<Lane>,
    /// `S`, by row.
    s: Vec<[Lane; O]>,
}

impl core::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("uov::SecretKey([REDACTED])")
    }
}

impl SecretKey {
    /// Expand `seed` (pqov's `expand_sk`, which gives the same bytes as the
    /// secret key of `generate_keypair_pkc`).
    #[must_use]
    pub fn from_seed(seed: &[u8; SEED_LEN]) -> Self {
        Self::from_expansion(seed, expand(seed))
    }

    fn from_expansion(seed: &[u8; SEED_LEN], expansion: Expansion) -> Self {
        let mut s: Vec<[Lane; O]> = expansion.f2.to_vec();
        add_p1_times_o(&mut s, &expansion.p1, &expansion.o_rows, true);
        Self {
            seed: *seed,
            o: expansion.o.to_vec(),
            p1: expansion.p1,
            s,
        }
    }

    /// The seed this key was expanded from.
    #[must_use]
    pub fn seed(&self) -> &[u8; SEED_LEN] {
        &self.seed
    }

    /// The key in pqov's layout (`sk_t`, [`EXPANDED_SECRET_KEY_LEN`] bytes):
    /// `sk_seed` ‖ `O` (by column) ‖ `P1` ‖ `S`, as `crypto_sign_keypair`
    /// writes it and as pqov's known-answer files hold it. In a buffer wiped
    /// on drop.
    ///
    /// ```
    /// use xrpl_core::crypto::uov::{SecretKey, EXPANDED_SECRET_KEY_LEN, SEED_LEN};
    ///
    /// let bytes = SecretKey::from_seed(&[9; SEED_LEN]).to_bytes();
    /// assert_eq!(bytes.len(), EXPANDED_SECRET_KEY_LEN);
    /// assert_eq!(bytes[..SEED_LEN], [9; SEED_LEN]);
    /// ```
    #[must_use]
    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let mut out = Zeroizing::new(Vec::with_capacity(EXPANDED_SECRET_KEY_LEN));
        out.extend_from_slice(&self.seed);
        out.extend_from_slice(&self.o);
        extend_with_entries(&mut out, self.p1.iter());
        extend_with_entries(&mut out, self.s.iter().flatten());
        out
    }

    /// Sign `message` with `salt`, as `ov_sign_core` does once
    /// `randombytes` has given it `salt`: deterministic for a fixed salt.
    /// [`sign`] draws the salt from the operating system; use this one only
    /// to reproduce a known signature.
    ///
    /// # Errors
    ///
    /// [`CoreError::SigningFailed`] if no vinegar of the 256 attempts gives a
    /// solvable system (probability about 2⁻¹⁴⁸⁹ for a random key; pqov fails
    /// the same way).
    pub fn sign_with_salt(
        &self,
        message: &[u8],
        salt: &[u8; SALT_LEN],
    ) -> Result<Vec<u8>, CoreError> {
        // H(M ‖ salt): the target.
        let mut target = [0u8; M];
        shake256(&[message, salt], &mut target);
        let target = lane(&target);
        let mut vinegar = Zeroizing::new([0u8; V]);
        let mut rows = Zeroizing::new([[0u8; O + 1]; M]);
        for attempt in 0..=u8::MAX {
            // H(M ‖ salt ‖ sk_seed ‖ ctr): the vinegar.
            shake256(&[message, salt, &self.seed, &[attempt]], &mut *vinegar);
            // l1(i) = Σ_k vinegar[k] · S(k, i): the matrix of the system.
            let mut l1 = Zeroizing::new([[0u64; WORDS]; O]);
            for (s_row, &v) in self.s.iter().zip(vinegar.iter()) {
                let p = powers(v);
                for (acc, entry) in l1.iter_mut().zip(s_row.iter()) {
                    madd(acc, entry, &p);
                }
            }
            // target + Σ_{i ≤ j} vinegar[i] · vinegar[j] · P1(i, j): the
            // constant (batch_quad_trimat_eval, then gf256v_add).
            let mut constant = Zeroizing::new(target);
            let mut entries = self.p1.iter();
            for (i, &vi) in vinegar.iter().enumerate() {
                for (&vj, entry) in vinegar.iter().skip(i).zip(entries.by_ref()) {
                    madd(&mut constant, entry, &powers(gf_mul(vi, vj)));
                }
            }
            // Row eq of the system: l1(0)[eq] … l1(O−1)[eq] | constant[eq].
            let columns = Zeroizing::new(l1.iter().map(lane_bytes).collect::<Vec<_>>());
            let constant = Zeroizing::new(lane_bytes(&constant));
            for (eq, row) in rows.iter_mut().enumerate() {
                for (cell, column) in row.iter_mut().zip(columns.iter()) {
                    *cell = column.get(eq).copied().unwrap_or(0);
                }
                if let Some(last) = row.last_mut() {
                    *last = constant.get(eq).copied().unwrap_or(0);
                }
            }
            let Some(x) = solve(&mut rows) else {
                continue;
            };
            // w = (vinegar + O·x) ‖ x, then the salt.
            let mut signature = Vec::with_capacity(SIGNATURE_LEN);
            let mut w = Zeroizing::new(*vinegar);
            for (column, &xi) in self.o.chunks_exact(V).zip(x.iter()) {
                for (wj, &o) in w.iter_mut().zip(column.iter()) {
                    *wj ^= gf_mul(o, xi);
                }
            }
            signature.extend_from_slice(&*w);
            signature.extend_from_slice(&*x);
            signature.extend_from_slice(salt);
            return Ok(signature);
        }
        Err(CoreError::SigningFailed(format!(
            "UOV signing found no solvable system in {MAX_VINEGAR_ATTEMPTS} vinegar attempts"
        )))
    }
}

/// Solve the `O × O` system in `rows` (each row `O` coefficients and the
/// constant) as pqov's `gf256mat_gaussian_elim_ref` and
/// `gf256mat_back_substitute_ref` do, in constant time: every row below is
/// added to the pivot row while its pivot is zero (by mask), the pivot row is
/// scaled by the pivot's inverse, and the rows below are cleared. `None` when
/// the system is singular (some pivot stays zero); only that outcome is
/// visible.
fn solve(rows: &mut [[u8; O + 1]; M]) -> Option<Zeroizing<[u8; O]>> {
    let mut solvable = 1u8;
    for i in 0..O {
        let (head, tail) = rows.split_at_mut(i + 1);
        let pivot_row = head.last_mut()?;
        for other in tail.iter() {
            let mask = 0u8.wrapping_sub(1 ^ nonzero(pivot_row.get(i).copied().unwrap_or(0)));
            for (a, &b) in pivot_row.iter_mut().zip(other.iter()).skip(i) {
                *a ^= b & mask;
            }
        }
        let pivot = pivot_row.get(i).copied().unwrap_or(0);
        solvable &= nonzero(pivot);
        let inverse = gf_inv(pivot);
        for a in pivot_row.iter_mut().skip(i) {
            *a = gf_mul(*a, inverse);
        }
        for other in tail.iter_mut() {
            let factor = other.get(i).copied().unwrap_or(0);
            for (b, &a) in other.iter_mut().zip(pivot_row.iter()).skip(i) {
                *b ^= gf_mul(a, factor);
            }
        }
    }
    if solvable == 0 {
        return None;
    }
    let mut x = Zeroizing::new([0u8; O]);
    for (xi, row) in x.iter_mut().zip(rows.iter()) {
        *xi = row.last().copied().unwrap_or(0);
    }
    for i in (1..O).rev() {
        let xi = x.get(i).copied().unwrap_or(0);
        for (xj, row) in x.iter_mut().zip(rows.iter()).take(i) {
            *xj ^= gf_mul(xi, row.get(i).copied().unwrap_or(0));
        }
    }
    Some(x)
}

/// `seed` as a fixed-size array, or the error for another length.
fn seed_array(seed: &[u8]) -> Result<&[u8; SEED_LEN], CoreError> {
    seed.try_into().map_err(|_| CoreError::InvalidKeyLength {
        expected: SEED_LEN,
        got: seed.len(),
    })
}

/// The 32-byte UOV seed of a 16-byte XRPL family seed: SHA-512Half of the 16
/// bytes (`seedFromFamilySeed`, `PQPublicKey.cpp:609-613` at the 12-05
/// `xrplf/uov` pin; `UOVKey.cpp:564-566` at `666fc1d9d2`; xrpl.js
/// `deriveKeypair`). In a buffer wiped on drop.
///
/// ```
/// use xrpl_core::address::decode_seed;
/// use xrpl_core::crypto::uov;
///
/// // xrpld's wallet vector (UOVVectors.h:66-85 at xrplf/uov 666fc1d9d2).
/// let (entropy, _) = decode_seed("snMwVWs2hZzfDUF3p2tHZ3EgmyhFs")?;
/// assert_eq!(hex::encode_upper(&*uov::derive_seed(&entropy)),
///     "77AAED2698D56D6676323629160F4EEF21CFD9EE3D0745CC78FA291461F98278");
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn derive_seed(entropy: &[u8; 16]) -> Zeroizing<[u8; SEED_LEN]> {
    super::secret_sha512_half(&[entropy])
}

/// The seed and the public key of a 16-byte XRPL family seed, as `xrpld`
/// derives an account's UOV key (`generateKeyPair(KeyType::UOV, seed)`):
/// [`derive_seed`], then the public key ([`public_key`]). There is no
/// account index: the same key serves an account and a validator.
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// let (seed, public_key) = uov::derive_keypair(&[1; 16]);
/// assert_eq!(seed.len(), uov::SEED_LEN);
/// assert_eq!(public_key, uov::public_key(&seed[..])?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn derive_keypair(entropy: &[u8; 16]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
    let seed = derive_seed(entropy);
    let public_key = compressed_public_key(&expand(&seed));
    (Zeroizing::new(seed.to_vec()), public_key)
}

/// The compressed public key (46,591 bytes) of a 32-byte seed
/// (`generate_keypair_pkc`'s `cpk_t`).
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// // xrpld's first UOV vector: SHA-256 of the key form F0 01 ‖ public key.
/// let public_key = uov::public_key(&hex::decode(
///     "000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F")?)?;
/// let mut form = vec![0xF0, 0x01];
/// form.extend_from_slice(&public_key);
/// use sha2::Digest;
/// assert_eq!(hex::encode_upper(sha2::Sha256::digest(&form)),
///     "4DCE7B4290E90E8CABC66177870BC0C509864F8476E49474EE548A57A9322234");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `seed` is 32 bytes.
pub fn public_key(seed: &[u8]) -> Result<Vec<u8>, CoreError> {
    Ok(compressed_public_key(&expand(seed_array(seed)?)))
}

/// The public key and the expanded secret key of a 32-byte seed, from one
/// expansion (`generate_keypair_pkc`): cheaper than [`public_key`] and
/// [`SecretKey::from_seed`] apart.
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// let seed = [4u8; uov::SEED_LEN];
/// let (public_key, secret) = uov::keypair(&seed);
/// assert_eq!(public_key, uov::public_key(&seed)?);
/// assert_eq!(*secret.to_bytes(), *uov::SecretKey::from_seed(&seed).to_bytes());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn keypair(seed: &[u8; SEED_LEN]) -> (Vec<u8>, SecretKey) {
    let expansion = expand(seed);
    let public_key = compressed_public_key(&expansion);
    (public_key, SecretKey::from_expansion(seed, expansion))
}

/// Sign `message` with the key of a 32-byte seed and a fresh 16-byte salt
/// from the operating system's random source, as `xrpld` signs (pqov's
/// `randombytes` is OpenSSL's `RAND_bytes` there). Two signatures over one
/// message differ; each verifies. Expands the key each time
/// ([`SecretKey`] keeps it).
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `seed` is 32 bytes; as
/// [`SecretKey::sign_with_salt`].
#[cfg(feature = "std")]
pub fn sign(seed: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut salt = [0u8; SALT_LEN];
    super::signing::fill_random(&mut salt);
    sign_with_salt(seed, message, &salt)
}

/// Sign `message` with the key of a 32-byte seed and the given `salt`:
/// deterministic, as pqov's `ov_sign` once `randombytes` has given it the
/// salt. For known-answer tests; to sign, use [`sign`].
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// // xrpld's first UOV vector (UOV.cpp:53-96 at xrplf/alphanet-uov-falcon 8b755aec22).
/// let seed = hex::decode("000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F")?;
/// let salt = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
///             0xA8, 0xA9, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF];
/// let signature = uov::sign_with_salt(&seed, b"xrpld uov test vector message 0.", &salt)?;
/// assert!(hex::encode_upper(&signature).starts_with("59499B80EE9FBB1E322E5AD748CCF39F"));
/// assert!(signature.ends_with(&salt));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// As [`sign`].
pub fn sign_with_salt(
    seed: &[u8],
    message: &[u8],
    salt: &[u8; SALT_LEN],
) -> Result<Vec<u8>, CoreError> {
    SecretKey::from_seed(seed_array(seed)?).sign_with_salt(message, salt)
}

/// Whether `signature` is a signature by `public_key` (46,591 bytes) over
/// `message` (`ov_expand_and_verify`, `src/ov.c`): `P1` and `P2` are expanded
/// from the key's seed and the public map, evaluated at `w`, must equal
/// SHAKE256(message ‖ salt). A signature that is not exactly 135 bytes is
/// `Ok(false)`, unread. Every value here is public.
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `public_key` is 46,591 bytes.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    if public_key.len() != PUBLIC_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        });
    }
    if signature.len() != SIGNATURE_LEN {
        return Ok(false);
    }
    let (seed, p3) = public_key.split_at(PK_SEED_LEN);
    let (w, salt) = signature.split_at(N);
    let mut pk_seed = [0u8; PK_SEED_LEN];
    pk_seed.copy_from_slice(seed);
    let stream = public_inputs(&pk_seed, P1_LEN + P2_LEN);
    let (p1, p2) = stream.split_at(P1_LEN);
    // ov_publicmap: Σ_{i ≤ j} w_i · w_j · P(i, j), each entry added to the
    // bucket of its coefficient w_i · w_j, then Σ coefficient · bucket.
    let mut buckets = Box::new([[0u8; M]; 256]);
    let mut add = |entries: &[u8], pairs: &mut dyn Iterator<Item = (usize, usize)>| {
        for (entry, (i, j)) in entries.chunks_exact(M).zip(pairs) {
            let wi = w.get(i).copied().unwrap_or(0);
            let wj = w.get(j).copied().unwrap_or(0);
            if let Some(bucket) = buckets.get_mut(usize::from(gf_mul(wi, wj))) {
                for (b, e) in bucket.iter_mut().zip(entry.iter()) {
                    *b ^= e;
                }
            }
        }
    };
    add(p1, &mut upper_triangle(0, V));
    add(p2, &mut (0..V).flat_map(|i| (V..N).map(move |j| (i, j))));
    add(p3, &mut upper_triangle(V, N));
    let mut evaluated = [0u8; M];
    for (coefficient, bucket) in (0..=u8::MAX).zip(buckets.iter()).skip(1) {
        for (z, &b) in evaluated.iter_mut().zip(bucket.iter()) {
            *z ^= gf_mul(coefficient, b);
        }
    }
    let mut expected = [0u8; M];
    shake256(&[message, salt], &mut expected);
    let difference = evaluated
        .iter()
        .zip(expected.iter())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    Ok(difference == 0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// GF(256) with the AES polynomial: the multiplication by shifts agrees
    /// with a table made from the generator 0x03, and the inverse is one.
    #[test]
    fn field_arithmetic() {
        let mut exp = [0u8; 255];
        let mut log = [0usize; 256];
        let mut power = 1u8;
        for (k, slot) in exp.iter_mut().enumerate() {
            *slot = power;
            log[usize::from(power)] = k;
            power ^= xtime(power);
        }
        assert_eq!(power, 1, "0x03 generates the 255 nonzero elements");
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                let want = if a == 0 || b == 0 {
                    0
                } else {
                    exp[(log[usize::from(a)] + log[usize::from(b)]) % 255]
                };
                assert_eq!(gf_mul(a, b), want, "{a} * {b}");
            }
            if a != 0 {
                assert_eq!(gf_mul(a, gf_inv(a)), 1, "{a}^-1");
            }
        }
        assert_eq!(gf_inv(0), 0);
    }

    /// The lane multiplication is the field multiplication in every byte.
    #[test]
    fn lanes_multiply_bytewise() {
        let bytes: Vec<u8> = (0u8..45)
            .map(|b| b.wrapping_mul(37).wrapping_add(11))
            .collect();
        for s in [0u8, 1, 2, 0x53, 0xCA, 0xFF] {
            let mut acc = [0u64; WORDS];
            madd(&mut acc, &lane(&bytes), &powers(s));
            let got = lane_bytes(&acc);
            for (k, &b) in bytes.iter().enumerate() {
                assert_eq!(got[k], gf_mul(s, b));
            }
            assert_eq!(got[M..], [0, 0, 0], "padding stays zero");
        }
    }

    #[test]
    fn sizes_are_pqovs() {
        assert_eq!(
            (V, O, P1_ENTRIES, P2_ENTRIES, P3_ENTRIES),
            (74, 45, 2775, 3330, 1035)
        );
        assert_eq!((P1_LEN, P2_LEN, P3_LEN), (124_875, 149_850, 46_575));
    }

    /// A singular system is refused; a solvable one is solved.
    #[test]
    fn the_solver() {
        let mut singular = [[0u8; O + 1]; M];
        assert!(solve(&mut singular).is_none());
        // Identity matrix with constant k + 1 in row k: x = the constants.
        let mut identity = [[0u8; O + 1]; M];
        for (k, row) in identity.iter_mut().enumerate() {
            row[k] = 1;
            row[O] = u8::try_from(k).unwrap() + 1;
        }
        let x = solve(&mut identity).unwrap();
        assert!(x.iter().enumerate().all(|(k, &v)| usize::from(v) == k + 1));
    }

    #[test]
    fn wrong_lengths() {
        assert!(public_key(&[0; 31]).is_err());
        assert!(sign_with_salt(&[0; 33], b"m", &[0; SALT_LEN]).is_err());
        assert!(verify(&[0; PUBLIC_KEY_LEN - 1], b"m", &[0; SIGNATURE_LEN]).is_err());
        let pk = public_key(&[1; SEED_LEN]).unwrap();
        let sig = sign_with_salt(&[1; SEED_LEN], b"m", &[2; SALT_LEN]).unwrap();
        assert!(verify(&pk, b"m", &sig).unwrap());
        assert!(!verify(&pk, b"m", &sig[..SIGNATURE_LEN - 1]).unwrap());
        let mut longer = sig.clone();
        longer.push(0);
        assert!(!verify(&pk, b"m", &longer).unwrap());
    }
}
