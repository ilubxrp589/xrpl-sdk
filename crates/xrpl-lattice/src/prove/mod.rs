//! Proofs of the five lattice relations, and the transaction parts that
//! carry them, as `xrpld`'s transactors read them back.
//!
//! Each function takes the prover's secret key, the ledger state the proof
//! speaks of (the stored spending balance, the balance to refresh, the
//! issuer's mirror) and 32 bytes of coins, checks that the statement can be
//! proved, and returns the proof with what the transaction carries beside
//! it: the [`SendProof`]'s encryption of the amount to the three keys, the
//! [`RefreshProof`]'s new encryption of the balance, the
//! [`ClawbackProof`]'s message. The statement is the one `xrpld` rebuilds
//! (`src/libxrpl/protocol/LatticeConfidential.cpp`, `verifySend` …
//! `verifyRegister`), so `verify` accepts what this returns, and so does
//! Lether's C (the tests run every proof through both).
//!
//! A proof's bytes are not the C's for the same coins, by design: this
//! crate draws its masks, signs and rejection coins its own way
//! (`UPSTREAM.md`). The transcript, the equations and the byte forms are
//! the verifier's own.
//!
//! **Statements that cannot be proved are refused before any work**, with
//! an [`Error`]: a balance outside [0, 2³²) after the transfer (the amount
//! is more than the balance), a decrypted coefficient above 2t = 46, noise
//! on a rounding boundary. Every key decrypts every ciphertext to some
//! message, so the prover cannot tell another key's ciphertext, or one that
//! took more than t = 23 additions since its last refresh, from a good one:
//! it decrypts to noise, which the two range checks refuse in most cases
//! (a Send, refresh or ConvertBack of noise passes them about once in a
//! hundred; a Clawback, with no balance range, about one time in four, and
//! then proves the noise message, which is all the relation says).
//!
//! **Coins.** 32 bytes from the operating system's random source, fresh for
//! each proof (with the `std` feature, [`coins`] draws them from any
//! [`rand_core::CryptoRng`]). They are hashed with the statement and the
//! witness into the seed of every mask, so coins used twice for one
//! statement give the same proof, and weak coins do not expose the witness
//! by themselves.
//!
//! **Secrets.** The key, the amounts, the encryption's randomness, the
//! witness, the masks and the signs live in buffers that are wiped on drop
//! (`zeroize`), nothing prints them (`Debug` of every output shows sizes
//! only), and the code that touches them has no branch, index or division
//! that depends on them (the constant-time notes in `UPSTREAM.md`). How
//! many rounds of rejection a proof took is public ([`Rounds`]): the scheme
//! makes it independent of the secrets.
//!
//! ```no_run
//! use xrpl_lattice::{keys::SecretKey, prove};
//! # fn demo() -> Result<(), prove::Error> {
//! let issuer = SecretKey::from_seed(&[1; 32]); // 32 random bytes, in real use
//! let context = [7u8; 32]; // context::issuance_set(…)
//! let proof = prove::register(&issuer, &context, &[9; 32])?; // fresh coins, in real use
//! assert!(xrpl_lattice::verify::register(&proof.proof, &context, &issuer.public_key()));
//! # Ok(())
//! # }
//! ```

mod lnp;
mod sample;

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use sha3::digest::{ExtendableOutput, Update, XofReader};
use sha3::Shake256;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::keys::{encrypt_with, Randomness, SecretKey};
use crate::params::{
    AMOUNT_BITS, DEGREE, DELTA, HALF, KEY_RANK, MAX_ADDS, RANDOMNESS_RANK, REFRESH_PARTS,
    SEND_PARTS,
};
use crate::ring;
use crate::verify::codec::S;
use crate::verify::rel::{Rel, Relation};
use crate::verify::store::Store;
use crate::verify::{statement, Inputs, Verifier};
use crate::wire::{
    add, amount_message, encode_message, part_of, subtract, trivial, Ciphertext, Encryption, Poly,
    PublicKey,
};

/// Why a statement was not proved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A coefficient's noise is on a rounding boundary (|noise| = h = q/96):
    /// past what the decryption proof can show. Never seen for a key's own
    /// ciphertexts with at most t = 23 additions.
    NotDecryptable,
    /// The balance the proof shows is outside [0, 2³²): after a Send or a
    /// ConvertBack, the amount is more than the balance.
    BalanceOutOfRange,
    /// A coefficient of the decrypted message is above 2t = 46.
    MessageOutOfRange,
    /// A rejection loop ran out of rounds (4,096; an honest prove does so
    /// with probability below 2⁻²⁵⁰), or a Gaussian value out of tries:
    /// bad coins or a bug.
    Rounds,
    /// The witness does not satisfy the relation's equations. The checks
    /// above should catch every such statement first; this is the backstop.
    Witness,
    /// The proof did not pass this crate's own verifier, or did not fit
    /// [`crate::params::MAX_PROOF_BYTES`]. Never expected.
    Internal,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::NotDecryptable => "the ciphertext's noise is past what a proof shows",
            Error::BalanceOutOfRange => "the balance is outside 0 to 2^32 - 1",
            Error::MessageOutOfRange => "a message coefficient is above 2t",
            Error::Rounds => "a rejection loop ran out of rounds",
            Error::Witness => "the witness does not satisfy the relation",
            Error::Internal => "the proof failed its own check",
        })
    }
}

#[cfg(feature = "std")]
impl std::error::Error for Error {}

/// How many rounds a proof's two rejection loops took: the tbox's (z3, z4,
/// z5) and the quadratic proof's (z1, z2). Public by design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rounds {
    /// Rounds of `__lnp_tbox_compute_z345`.
    pub tbox: u32,
    /// Rounds of `lnp_quad_prove`.
    pub quad: u32,
}

/// A proof and its rounds (ConvertBack, Register).
#[derive(Clone, PartialEq, Eq)]
pub struct Proved {
    /// The proof's bytes (the transaction's `ZKProof`).
    pub proof: Vec<u8>,
    /// Its rounds.
    pub rounds: Rounds,
}

impl fmt::Debug for Proved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Proved")
            .field("proof", &self.proof.len())
            .field("rounds", &self.rounds)
            .finish()
    }
}

/// A Send: the encryption of the amount to the sender (as −amount), the
/// destination and the issuer, and its proof.
#[derive(Clone, PartialEq, Eq)]
pub struct SendProof {
    /// c and the three parts (sender, destination, issuer).
    pub encryption: Encryption,
    /// The proof's bytes.
    pub proof: Vec<u8>,
    /// Its rounds.
    pub rounds: Rounds,
}

impl SendProof {
    /// The sender's ciphertext (c, v₀): it encrypts −amount, and the ledger
    /// adds it to the sender's spending balance.
    #[must_use]
    pub fn sender(&self) -> Option<Ciphertext> {
        part_of(&self.encryption, 0)
    }

    /// The destination's ciphertext (c, v₁), added to its inbox.
    #[must_use]
    pub fn destination(&self) -> Option<Ciphertext> {
        part_of(&self.encryption, 1)
    }

    /// The issuer's ciphertext (c, v₂), added to its mirror.
    #[must_use]
    pub fn issuer(&self) -> Option<Ciphertext> {
        part_of(&self.encryption, 2)
    }
}

impl fmt::Debug for SendProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SendProof")
            .field("parts", &self.encryption.parts.len())
            .field("proof", &self.proof.len())
            .field("rounds", &self.rounds)
            .finish()
    }
}

/// A refresh (`ConfidentialMPTMergeInbox` with a proof): the balance
/// encrypted again to the holder and the issuer, and its proof.
#[derive(Clone, PartialEq, Eq)]
pub struct RefreshProof {
    /// c and the two parts (holder, issuer).
    pub encryption: Encryption,
    /// The proof's bytes.
    pub proof: Vec<u8>,
    /// Its rounds.
    pub rounds: Rounds,
}

impl fmt::Debug for RefreshProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RefreshProof")
            .field("parts", &self.encryption.parts.len())
            .field("proof", &self.proof.len())
            .field("rounds", &self.rounds)
            .finish()
    }
}

/// A Clawback: the message the issuer's mirror decrypts to (public in the
/// transaction), and its proof.
#[derive(Clone, PartialEq, Eq)]
pub struct ClawbackProof {
    /// The mirror's message, each coefficient at most 2t.
    pub message: Poly,
    /// The proof's bytes.
    pub proof: Vec<u8>,
    /// Its rounds.
    pub rounds: Rounds,
}

impl ClawbackProof {
    /// The transaction's `ZKProof`: the proof, then the message's 64 bytes
    /// (`latticeProofPart`, `latticeMessagePart`).
    #[must_use]
    pub fn zk_proof(&self) -> Vec<u8> {
        let mut out = self.proof.clone();
        if let Some(m) = encode_message(&self.message) {
            out.extend_from_slice(&m);
        }
        out
    }
}

impl fmt::Debug for ClawbackProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClawbackProof")
            .field("proof", &self.proof.len())
            .field("rounds", &self.rounds)
            .finish_non_exhaustive()
    }
}

/// 32 coins from `rng` (with the `std` feature).
#[cfg(feature = "std")]
#[must_use]
pub fn coins<R: rand_core::CryptoRng + ?Sized>(rng: &mut R) -> [u8; 32] {
    let mut out = [0u8; 32];
    rng.fill_bytes(&mut out);
    out
}

/// The witness: the relation's columns, one polynomial each (the C's
/// `witness` and `lether_layout`). Wiped on drop; `Debug` gives the size.
#[derive(Zeroize, ZeroizeOnDrop)]
pub(crate) struct Witness {
    pub(crate) cols: Vec<S>,
}

impl fmt::Debug for Witness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Witness")
            .field("cols", &self.cols.len())
            .finish()
    }
}

impl Witness {
    fn new(cols: usize) -> Self {
        Self {
            cols: vec![[0; DEGREE]; cols],
        }
    }

    /// Polynomials from a flat list, from column `col`.
    fn put(&mut self, col: usize, flat: &[i64]) {
        for (k, chunk) in flat.chunks(DEGREE).enumerate() {
            if let Some(dst) = self.cols.get_mut(col + k) {
                for (d, &s) in dst.iter_mut().zip(chunk) {
                    *d = s;
                }
            }
        }
    }
}

/// The decryption witness of a ciphertext (the C oracle's `dec_witness`,
/// `xrpld`'s test `decryptionWitness`): the message, the bits of its noise
/// plus h, the bits of each message coefficient, the bits of the balance.
#[derive(Zeroize, ZeroizeOnDrop)]
struct Decryption {
    message: [i64; DEGREE],
    binh: Vec<i64>,
    binm: Vec<i64>,
    balance: [i64; DEGREE],
}

/// `decompose`: elem in [0, bound) as length bits, the last one the flag
/// elem ≥ β = bound − 2^(length−1), in constant time.
fn decompose(out: &mut [i64], column: usize, elem: i64, bound: i64, length: usize) {
    let beta = bound - (1i64 << (length - 1));
    let flag = 1 + ((elem - beta) >> 63);
    let rest = elem - beta * flag;
    for j in 0..length - 1 {
        if let Some(o) = out.get_mut(j * DEGREE + column) {
            *o = (rest >> j) & 1;
        }
    }
    if let Some(o) = out.get_mut((length - 1) * DEGREE + column) {
        *o = flag;
    }
}

/// [x < 0] as 0 or 1.
fn neg_bit(x: i64) -> i64 {
    (x >> 63) & 1
}

fn decryption(rel: &Rel, key: &SecretKey, ct: &Ciphertext) -> Result<Decryption, Error> {
    // raw = v − ⟨u, s⟩, centred (`decryptRaw`).
    let mut product = Zeroizing::new([0i128; DEGREE]);
    let mut u = [0i64; DEGREE];
    let mut s = Zeroizing::new([0i64; DEGREE]);
    for (j, poly) in ct.u.iter().enumerate() {
        for (x, &c) in u.iter_mut().zip(poly) {
            *x = ring::centre(ring::reduce(i128::from(c)));
        }
        if let Some(src) = key.s().get(j * DEGREE..(j + 1) * DEGREE) {
            s.copy_from_slice(src);
        }
        ring::mul_acc(&mut product, &u, &s);
    }
    #[allow(clippy::cast_possible_wrap)]
    let (delta, h) = (DELTA as i64, HALF as i64);
    let t = i64::from(MAX_ADDS);
    let mut out = Decryption {
        message: [0; DEGREE],
        binh: vec![0; rel.length_h * DEGREE],
        binm: vec![0; rel.length_m * DEGREE],
        balance: [0; DEGREE],
    };
    let (mut bad_noise, mut bad_m) = (0i64, 0i64);
    for (i, (&v, &p)) in ct.v.iter().zip(product.iter()).enumerate() {
        let raw = Zeroizing::new(ring::centre(ring::reduce(i128::from(v) - p)));
        let m = i64::from(ring::round_message(*raw));
        let noise = Zeroizing::new(ring::centre(ring::reduce(
            i128::from(*raw) - i128::from(m) * i128::from(delta),
        )));
        // |noise| < h, and m ≤ 2t (decompose needs m < 2t + 1).
        bad_noise |= neg_bit(h - 1 - *noise) | neg_bit(*noise + h - 1);
        bad_m |= neg_bit(2 * t - m);
        if let Some(o) = out.message.get_mut(i) {
            *o = m;
        }
        if rel.length_h > 0 {
            decompose(&mut out.binh, i, *noise + h, delta, rel.length_h);
        }
        if rel.length_m > 0 {
            decompose(&mut out.binm, i, m, 2 * t + 1, rel.length_m);
        }
    }
    // The value: Σ 2^j (m_j − t), j < 32; in [0, 2³²) when the relation has
    // a balance range.
    let value = Zeroizing::new(
        out.message
            .iter()
            .take(AMOUNT_BITS)
            .enumerate()
            .fold(0i64, |a, (j, &m)| a + ((m - t) << j)),
    );
    let bad_range = if rel.length_m > 0 {
        neg_bit(*value) | neg_bit((1i64 << 32) - 1 - *value)
    } else {
        0
    };
    for (j, b) in out.balance.iter_mut().take(AMOUNT_BITS).enumerate() {
        *b = (*value >> j) & 1;
    }
    // One verdict, after the fixed loops.
    if bad_noise != 0 {
        return Err(Error::NotDecryptable);
    }
    if bad_m != 0 {
        return Err(Error::MessageOutOfRange);
    }
    if bad_range != 0 {
        return Err(Error::BalanceOutOfRange);
    }
    Ok(out)
}

/// Coins for the encryption of a Send or a refresh, apart from the proof's.
fn encryption_coins(coins: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let mut xof = Shake256::default();
    xof.update(b"halcyon-xrpl-lattice prove v1 encryption");
    xof.update(coins);
    let mut out = Zeroizing::new([0u8; 32]);
    xof.finalize_xof().read(out.as_mut());
    out
}

/// A relation's prover: the same tables as its verifier.
///
/// Built once, it serves any number of threads; it holds no secret.
pub struct Prover {
    verifier: Verifier,
}

impl fmt::Debug for Prover {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prover").finish_non_exhaustive()
    }
}

impl Default for Prover {
    fn default() -> Self {
        Self::new()
    }
}

impl Prover {
    /// A prover. With the `std` feature each relation's tables are built on
    /// its first proof; without it, all five are built here.
    #[must_use]
    pub fn new() -> Self {
        Self {
            verifier: Verifier::new(),
        }
    }

    /// The Send of `amount` from `sender` (whose stored spending balance is
    /// `spending`) to `destination`, with the issuer's key `issuer`.
    ///
    /// # Errors
    ///
    /// [`Error::BalanceOutOfRange`] when `amount` is more than the balance,
    /// [`Error::NotDecryptable`] when `sender` does not decrypt `spending`,
    /// or another [`Error`].
    #[allow(clippy::too_many_arguments)]
    pub fn send(
        &self,
        sender: &SecretKey,
        spending: &Ciphertext,
        destination: &PublicKey,
        issuer: &PublicKey,
        amount: u32,
        context: &[u8; 32],
        coins: &[u8; 32],
    ) -> Result<SendProof, Error> {
        send_with(
            Some(&self.verifier),
            sender,
            spending,
            destination,
            issuer,
            amount,
            context,
            coins,
        )
    }

    /// The refresh of `holder`'s `balance` (spending plus inbox), encrypted
    /// again to the holder and to `issuer`.
    ///
    /// # Errors
    ///
    /// [`Error::NotDecryptable`], [`Error::BalanceOutOfRange`] or another
    /// [`Error`].
    pub fn refresh(
        &self,
        holder: &SecretKey,
        balance: &Ciphertext,
        issuer: &PublicKey,
        context: &[u8; 32],
        coins: &[u8; 32],
    ) -> Result<RefreshProof, Error> {
        refresh_with(
            Some(&self.verifier),
            holder,
            balance,
            issuer,
            context,
            coins,
        )
    }

    /// The ConvertBack of `amount` from `holder`'s stored `spending`.
    ///
    /// # Errors
    ///
    /// [`Error::BalanceOutOfRange`] when `amount` is more than the balance,
    /// or another [`Error`].
    pub fn convert_back(
        &self,
        holder: &SecretKey,
        spending: &Ciphertext,
        amount: u32,
        context: &[u8; 32],
        coins: &[u8; 32],
    ) -> Result<Proved, Error> {
        convert_back_with(
            Some(&self.verifier),
            holder,
            spending,
            amount,
            context,
            coins,
        )
    }

    /// The issuer's Clawback of a holder whose mirror is `mirror`.
    ///
    /// # Errors
    ///
    /// [`Error::NotDecryptable`], [`Error::MessageOutOfRange`] or another
    /// [`Error`].
    pub fn clawback(
        &self,
        issuer: &SecretKey,
        mirror: &Ciphertext,
        context: &[u8; 32],
        coins: &[u8; 32],
    ) -> Result<ClawbackProof, Error> {
        clawback_with(Some(&self.verifier), issuer, mirror, context, coins)
    }

    /// The register proof of `key`'s public key.
    ///
    /// # Errors
    ///
    /// [`Error::Rounds`] or [`Error::Internal`], never for a good key.
    pub fn register(
        &self,
        key: &SecretKey,
        context: &[u8; 32],
        coins: &[u8; 32],
    ) -> Result<Proved, Error> {
        register_with(Some(&self.verifier), key, context, coins)
    }
}

/// Prove `w` for `inp` under `relation`, then check the proof with the
/// verifier.
fn run(
    verifier: Option<&Verifier>,
    relation: Relation,
    inp: &Inputs<'_>,
    w: &Witness,
    coins: &[u8; 32],
) -> Result<(Vec<u8>, Rounds), Error> {
    let rel = relation.rel();
    let owned;
    let store: &Store = match verifier.and_then(|v| v.store(relation)) {
        Some(s) => s,
        None => {
            owned = Store::new(rel);
            &owned
        }
    };
    let st = statement(rel, inp);
    let (proof, rounds) = lnp::prove(rel, store, &st, inp.ctx, w, coins)?;
    let bytes = proof.encode();
    if !crate::params::is_proof_length(bytes.len()) || !crate::verify::run(rel, store, inp, &bytes)
    {
        return Err(Error::Internal);
    }
    Ok((bytes, rounds))
}

#[allow(clippy::too_many_arguments)]
fn send_with(
    verifier: Option<&Verifier>,
    sender: &SecretKey,
    spending: &Ciphertext,
    destination: &PublicKey,
    issuer: &PublicKey,
    amount: u32,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<SendProof, Error> {
    let rel = Relation::Send.rel();
    let key = sender.public_key();
    let keys = [&key, destination, issuer];
    // The amount is secret.
    let mp = Zeroizing::new(amount_message(amount));
    let randomness = Randomness::from_coins(&encryption_coins(coins), SEND_PARTS);
    let mut enc = encrypt_with(&keys, &mp, &randomness).ok_or(Error::Internal)?;
    // The sender's part encrypts −amount.
    if let Some(v0) = enc.parts.first_mut() {
        for (x, &m) in v0.iter_mut().zip(mp.iter()) {
            *x = ring::reduce(i128::from(*x) - 2 * i128::from(DELTA) * i128::from(m));
        }
    }
    let after = add(spending, &part_of(&enc, 0).ok_or(Error::Internal)?);
    let dec = decryption(rel, sender, &after)?;
    let mut w = Witness::new(rel.m1);
    w.put(0, randomness.r());
    w.put(rel.sk, sender.s());
    // Each coefficient is a bit.
    #[allow(clippy::cast_possible_wrap)]
    let mp_s: Zeroizing<Vec<i64>> = Zeroizing::new(mp.iter().map(|&c| c as i64).collect());
    w.put(rel.mp_col, &mp_s);
    w.put(rel.bin_h, &dec.binh);
    w.put(rel.bin_m, &dec.binm);
    w.put(rel.bin_bal, &dec.balance);
    let inp = Inputs {
        ctx: context,
        key: &key,
        keys: &keys,
        enc: Some(&enc),
        dec: Some(spending),
        msg: None,
    };
    let (proof, rounds) = run(verifier, Relation::Send, &inp, &w, coins)?;
    Ok(SendProof {
        encryption: enc,
        proof,
        rounds,
    })
}

fn refresh_with(
    verifier: Option<&Verifier>,
    holder: &SecretKey,
    balance: &Ciphertext,
    issuer: &PublicKey,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<RefreshProof, Error> {
    let rel = Relation::Refresh.rel();
    let key = holder.public_key();
    let keys = [&key, issuer];
    let dec = decryption(rel, holder, balance)?;
    // The balance message: the value's bits plus t on every coefficient.
    let mut msg: Poly = [u64::from(MAX_ADDS); DEGREE];
    for (m, &b) in msg.iter_mut().zip(&dec.balance) {
        // b is 0 or 1.
        #[allow(clippy::cast_sign_loss)]
        let b = b as u64;
        *m += b;
    }
    let randomness = Randomness::from_coins(&encryption_coins(coins), REFRESH_PARTS);
    let enc = encrypt_with(&keys, &msg, &randomness).ok_or(Error::Internal)?;
    msg.zeroize();
    let mut w = Witness::new(rel.m1);
    w.put(0, randomness.r());
    w.put(rel.sk, holder.s());
    w.put(rel.bin_h, &dec.binh);
    w.put(rel.bin_m, &dec.binm);
    w.put(rel.bin_bal, &dec.balance);
    let inp = Inputs {
        ctx: context,
        key: &key,
        keys: &keys,
        enc: Some(&enc),
        dec: Some(balance),
        msg: None,
    };
    let (proof, rounds) = run(verifier, Relation::Refresh, &inp, &w, coins)?;
    Ok(RefreshProof {
        encryption: enc,
        proof,
        rounds,
    })
}

fn convert_back_with(
    verifier: Option<&Verifier>,
    holder: &SecretKey,
    spending: &Ciphertext,
    amount: u32,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<Proved, Error> {
    let rel = Relation::ConvertBack.rel();
    let key = holder.public_key();
    let msg = amount_message(amount);
    let after = subtract(spending, &trivial(&msg));
    let dec = decryption(rel, holder, &after)?;
    let mut w = Witness::new(rel.m1);
    w.put(rel.sk, holder.s());
    w.put(rel.bin_h, &dec.binh);
    w.put(rel.bin_m, &dec.binm);
    w.put(rel.bin_bal, &dec.balance);
    let inp = Inputs {
        ctx: context,
        key: &key,
        keys: &[],
        enc: None,
        dec: Some(spending),
        msg: Some(&msg),
    };
    let (proof, rounds) = run(verifier, Relation::ConvertBack, &inp, &w, coins)?;
    Ok(Proved { proof, rounds })
}

fn clawback_with(
    verifier: Option<&Verifier>,
    issuer: &SecretKey,
    mirror: &Ciphertext,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<ClawbackProof, Error> {
    let rel = Relation::Clawback.rel();
    let key = issuer.public_key();
    let dec = decryption(rel, issuer, mirror)?;
    let mut message: Poly = [0; DEGREE];
    for (m, &d) in message.iter_mut().zip(&dec.message) {
        // d in [0, 46].
        #[allow(clippy::cast_sign_loss)]
        let d = d as u64;
        *m = d;
    }
    let mut w = Witness::new(rel.m1);
    w.put(rel.sk, issuer.s());
    w.put(rel.bin_h, &dec.binh);
    let inp = Inputs {
        ctx: context,
        key: &key,
        keys: &[],
        enc: None,
        dec: Some(mirror),
        msg: Some(&message),
    };
    let (proof, rounds) = run(verifier, Relation::Clawback, &inp, &w, coins)?;
    Ok(ClawbackProof {
        message,
        proof,
        rounds,
    })
}

fn register_with(
    verifier: Option<&Verifier>,
    key: &SecretKey,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<Proved, Error> {
    let rel = Relation::Register.rel();
    let public = key.public_key();
    let mut w = Witness::new(rel.m1);
    w.put(rel.sk, key.s());
    w.put(rel.sk + KEY_RANK, key.e());
    debug_assert_eq!(rel.m1, KEY_RANK + RANDOMNESS_RANK);
    let inp = Inputs {
        ctx: context,
        key: &public,
        keys: &[],
        enc: None,
        dec: None,
        msg: None,
    };
    let (proof, rounds) = run(verifier, Relation::Register, &inp, &w, coins)?;
    Ok(Proved { proof, rounds })
}

/// [`Prover::send`] on the shared tables (`std`), or on tables built for
/// this call.
///
/// # Errors
///
/// As [`Prover::send`].
#[allow(clippy::too_many_arguments)]
pub fn send(
    sender: &SecretKey,
    spending: &Ciphertext,
    destination: &PublicKey,
    issuer: &PublicKey,
    amount: u32,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<SendProof, Error> {
    send_with(
        crate::verify::shared(),
        sender,
        spending,
        destination,
        issuer,
        amount,
        context,
        coins,
    )
}

/// [`Prover::refresh`] on the shared tables (`std`), or on tables built for
/// this call.
///
/// # Errors
///
/// As [`Prover::refresh`].
pub fn refresh(
    holder: &SecretKey,
    balance: &Ciphertext,
    issuer: &PublicKey,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<RefreshProof, Error> {
    refresh_with(
        crate::verify::shared(),
        holder,
        balance,
        issuer,
        context,
        coins,
    )
}

/// [`Prover::convert_back`] on the shared tables (`std`), or on tables
/// built for this call.
///
/// # Errors
///
/// As [`Prover::convert_back`].
pub fn convert_back(
    holder: &SecretKey,
    spending: &Ciphertext,
    amount: u32,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<Proved, Error> {
    convert_back_with(
        crate::verify::shared(),
        holder,
        spending,
        amount,
        context,
        coins,
    )
}

/// [`Prover::clawback`] on the shared tables (`std`), or on tables built
/// for this call.
///
/// # Errors
///
/// As [`Prover::clawback`].
pub fn clawback(
    issuer: &SecretKey,
    mirror: &Ciphertext,
    context: &[u8; 32],
    coins: &[u8; 32],
) -> Result<ClawbackProof, Error> {
    clawback_with(crate::verify::shared(), issuer, mirror, context, coins)
}

/// [`Prover::register`] on the shared tables (`std`), or on tables built
/// for this call.
///
/// # Errors
///
/// As [`Prover::register`].
pub fn register(key: &SecretKey, context: &[u8; 32], coins: &[u8; 32]) -> Result<Proved, Error> {
    register_with(crate::verify::shared(), key, context, coins)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn decompose_matches_the_c() {
        // decompose(elem, bound, length) of the oracle, for the noise and
        // the message layouts.
        for (bound, length) in [(DELTA as i64, 38usize), (47, 6)] {
            for elem in [0i64, 1, bound / 3, bound - (1 << (length - 1)), bound - 1] {
                let mut out = vec![0i64; length * DEGREE];
                decompose(&mut out, 5, elem, bound, length);
                let beta = bound - (1 << (length - 1));
                let mut back = out[(length - 1) * DEGREE + 5] * beta;
                for j in 0..length - 1 {
                    back += out[j * DEGREE + 5] << j;
                }
                assert_eq!(back, elem, "{bound} {elem}");
            }
        }
    }

    #[test]
    fn a_zero_balance_decrypts_to_its_witness() {
        let key = SecretKey::from_seed(&[4; 32]);
        let dec = decryption(Relation::Send.rel(), &key, &crate::wire::zero_balance()).unwrap();
        assert!(dec.message.iter().all(|&m| m == i64::from(MAX_ADDS)));
        assert!(dec.balance.iter().all(|&b| b == 0));
        // Another key's encryption decrypts to noise: refused by a range.
        let other = SecretKey::from_seed(&[5; 32]);
        let enc =
            crate::keys::encrypt(&[&other.public_key()], &amount_message(9), &[1; 32]).unwrap();
        let ct = add(&crate::wire::zero_balance(), &part_of(&enc, 0).unwrap());
        assert!(matches!(
            decryption(Relation::Send.rel(), &key, &ct).err(),
            Some(Error::MessageOutOfRange | Error::BalanceOutOfRange)
        ));
    }

    #[test]
    fn noise_on_the_boundary_is_refused_as_the_c_refuses_it() {
        // v = 23 Δ − h: round(v / Δ) = 23 (half rounds up), noise −h.
        let key = SecretKey::from_seed(&[6; 32]);
        let mut ct = crate::wire::zero_balance();
        ct.v[5] = DELTA * u64::from(MAX_ADDS) - HALF;
        assert_eq!(
            decryption(Relation::Refresh.rel(), &key, &ct).err(),
            Some(Error::NotDecryptable)
        );
        // One less is fine: noise −h + 1, message 23.
        ct.v[5] += 1;
        let dec = decryption(Relation::Refresh.rel(), &key, &ct).unwrap();
        assert_eq!(dec.message[5], i64::from(MAX_ADDS));
    }
}
