//! Verification of the five lattice proofs, as `xrpld` verifies them.
//!
//! Each function takes the statement exactly as `xrpld`'s wrapper builds it
//! (`src/libxrpl/protocol/LatticeConfidential.cpp`, `verifySend` …
//! `verifyRegister`: the stored spending, not a sum; the relation forms the
//! sums itself), the 32-byte context hash and the proof bytes, and returns
//! the verdict of Lether's C (`lether_<relation>_verify`, `xrpld/lether-rel.c`,
//! on LaZer's `lnp-tbox` verifier) for the same inputs: `true` only when the
//! proof holds for the statement and is exactly `proof.len()` bytes long.
//!
//! A relation's verifier needs tables that depend on no transaction (the
//! commitment keys and the fixed rows of the statement; about 6 MB for
//! Send). [`Verifier`] builds them once and keeps them; it holds no lock and
//! no secret, and is `Sync`, so one value serves any number of threads. The
//! free functions use one process-wide [`Verifier`] with the `std` feature,
//! and build the tables of the relation for each call without it.
//!
//! ```no_run
//! use xrpl_lattice::{verify, wire};
//! # fn demo(proof: &[u8], context: &[u8; 32], key: &wire::PublicKey) {
//! let ok = verify::register(proof, context, key);
//! # let _ = ok;
//! # }
//! ```

pub(crate) mod arith;
pub(crate) mod codec;
pub(crate) mod rel;
pub(crate) mod store;
pub(crate) mod tbox;
pub(crate) mod xof;

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use sha3::digest::Update;

pub use codec::Proof;
pub use rel::Relation;

use arith::{add, neg, sub, P, ZERO};
use rel::{Rel, Shape, KEY_EXACT, LOG2Q};
use store::Store;
use tbox::{Reduced, Statement};
use xof::{absorb, shake, Writer};

use crate::params::{DELTA, HALF, KEY_RANK, MAX_ADDS, Q, RANDOMNESS_RANK};
use crate::wire::{amount_message, Ciphertext, Encryption, Poly, PublicKey};

/// The statement of one proof, as the C's `lether_statement` holds it.
pub(crate) struct Inputs<'a> {
    pub(crate) ctx: &'a [u8; 32],
    /// The prover's key.
    pub(crate) key: &'a PublicKey,
    /// The key of each part (Send, refresh).
    pub(crate) keys: &'a [&'a PublicKey],
    /// The encryption (Send, refresh).
    pub(crate) enc: Option<&'a Encryption>,
    /// The ciphertext the proof decrypts (all but register).
    pub(crate) dec: Option<&'a Ciphertext>,
    /// The message (ConvertBack, Clawback).
    pub(crate) msg: Option<&'a Poly>,
}

fn reduce(p: &Poly) -> P {
    let mut out = ZERO;
    for (o, &c) in out.iter_mut().zip(p) {
        *o = arith::rq(i128::from(c));
    }
    out
}

/// Δ m modulo q, coefficient by coefficient (`lether_mulmod`).
fn delta_times(m: &Poly) -> P {
    let mut out = ZERO;
    for (o, &c) in out.iter_mut().zip(m) {
        *o = arith::mulq(DELTA, arith::rq(i128::from(c)));
    }
    out
}

/// The statement of a relation (`rel_set_statement`), modulo q.
pub(crate) fn statement(rel: &Rel, inp: &Inputs<'_>) -> Statement {
    let ncols = rel.ncols();
    let mut ds_var: Vec<Vec<P>> = Vec::new();
    let mut rows: Vec<P> = vec![ZERO; rel.nprime];
    match rel.shape {
        Shape::Send | Shape::Refresh => {
            // The parts' rows: each key, and ∓Δ on m (Send) or Δ on the
            // balance bits (refresh).
            for (i, key) in inp.keys.iter().enumerate() {
                let mut row = vec![ZERO; ncols];
                for (p, b) in row.iter_mut().zip(&key.b) {
                    *p = reduce(b);
                }
                let (col, value) = if rel.shape == Shape::Send {
                    let d = if i == 0 { Q - DELTA } else { DELTA };
                    (rel.mp_col, d)
                } else {
                    (rel.bin_bal, DELTA)
                };
                if let Some(p) = row.get_mut(col) {
                    *p = arith::constant(value);
                }
                ds_var.push(row);
            }
            // rows n..n+m: c; n+m..2n+m: the prover's key; then the parts.
            let n = rows.len();
            let (_, rest) = rows.split_at_mut(RANDOMNESS_RANK.min(n));
            let (c_rows, rest) = rest.split_at_mut(KEY_RANK.min(rest.len()));
            let (key_rows, part_rows) = rest.split_at_mut(RANDOMNESS_RANK.min(rest.len()));
            for (r, b) in key_rows.iter_mut().zip(&inp.key.b) {
                *r = reduce(b);
            }
            if let Some(enc) = inp.enc {
                for (r, c) in c_rows.iter_mut().zip(&enc.c) {
                    *r = reduce(c);
                }
                // refresh: the balance message's shift t Δ moves to the
                // target, on every coefficient.
                let shift = if rel.shape == Shape::Refresh {
                    u64::from(MAX_ADDS) * DELTA % Q
                } else {
                    0
                };
                for (r, v) in part_rows.iter_mut().zip(&enc.parts) {
                    let mut p = reduce(v);
                    for x in &mut p {
                        *x = arith::rq(i128::from(*x) - i128::from(shift));
                    }
                    *r = p;
                }
            }
        }
        Shape::Decrypt => {
            for (r, b) in rows.iter_mut().zip(&inp.key.b) {
                *r = reduce(b);
            }
        }
        Shape::Key => {}
    }
    let u: Vec<P> = rows.iter().map(neg).collect();

    let mut st = Statement {
        ds_var,
        u,
        bar_c: Vec::new(),
        bar_ct: ZERO,
        delta_h: Vec::new(),
        delta_m: Vec::new(),
        sf: ZERO,
        pk: Vec::new(),
    };
    if rel.has_dec() {
        let mut bar_c: Vec<P> = Vec::with_capacity(KEY_RANK);
        let mut v = ZERO;
        if let Some(dec) = inp.dec {
            bar_c = dec.u.iter().map(reduce).collect();
            v = reduce(&dec.v);
        }
        if rel.shape == Shape::Send {
            // The sender's balance after: its spending plus its part.
            if let Some(enc) = inp.enc {
                for (b, c) in bar_c.iter_mut().zip(&enc.c) {
                    *b = add(b, &reduce(c));
                }
                if let Some(p0) = enc.parts.first() {
                    v = add(&v, &reduce(p0));
                }
            }
        }
        let clawback = rel.length_m == 0;
        if rel.shape == Shape::Decrypt && !clawback {
            // ConvertBack: the spending less the public amount.
            if let Some(m) = inp.msg {
                v = sub(&v, &delta_times(m));
            }
        }
        st.bar_c = bar_c;
        st.bar_ct = neg(&v);
        st.delta_h = (0..rel.length_h.max(1))
            .map(|j| {
                if rel.length_h == 0 {
                    ZERO
                } else if j + 1 < rel.length_h {
                    arith::constant(1 << j)
                } else {
                    arith::constant(DELTA - (1 << (rel.length_h - 1)))
                }
            })
            .collect();
        st.delta_m = (0..rel.length_m.max(1))
            .map(|j| {
                if rel.length_m == 0 {
                    ZERO
                } else {
                    let w: u64 = if j + 1 < rel.length_m {
                        1 << j
                    } else {
                        2 * u64::from(MAX_ADDS) + 1 - (1 << (rel.length_m - 1))
                    };
                    arith::constant(arith::mulq(w, DELTA))
                }
            })
            .collect();
        let mut sf = [Q - HALF; crate::params::DEGREE];
        if clawback {
            if let Some(m) = inp.msg {
                sf = sub(&delta_times(m), &[HALF; crate::params::DEGREE]);
            }
        }
        st.sf = sf;
    }
    if rel.flags & KEY_EXACT != 0 {
        st.pk = inp.key.b.iter().map(reduce).collect();
    }
    st
}

/// The transcript's hash of the public parameters and the statement
/// (`__lnp_hash_statement_arp`, `__lnp_hash_pp_and_statement`).
pub(crate) fn statement_hash(rel: &Rel, store: &Store, st: &Statement, ctx: &[u8; 32]) -> [u8; 32] {
    let mut h = absorb(&[&[0u8; 32]]);
    if rel.nprime > 0 {
        let mut w = Writer::new();
        for row in &st.ds_var {
            w.polys(row, LOG2Q);
        }
        w.polys(&st.u, LOG2Q);
        let mut arp = store.prefix.clone();
        arp.update(&w.end());
        h.update(&shake(arp));
    }
    h.update(ctx);
    if rel.has_dec() {
        let mut w = Writer::new();
        w.polys(&st.bar_c, LOG2Q);
        w.polys(core::slice::from_ref(&st.bar_ct), LOG2Q);
        w.polys(&st.delta_h, LOG2Q);
        w.polys(&st.delta_m, LOG2Q);
        w.polys(core::slice::from_ref(&st.sf), LOG2Q);
        h.update(&w.end());
    }
    if rel.flags & KEY_EXACT != 0 {
        let mut w = Writer::new();
        w.polys(&st.pk, LOG2Q);
        h.update(&w.end());
    }
    shake(h)
}

/// `abdlop_hashcomm`: the transcript after tA1 (and no tB: the tbox's l
/// is 0).
pub(crate) fn commitment_hash(rel: &Rel, hash: &[u8; 32], t_a1: &[P]) -> [u8; 32] {
    let mut w = Writer::new();
    w.polys(t_a1, LOG2Q - rel.d);
    shake(absorb(&[hash, &w.end()]))
}

/// The proof of `inp` under `rel`, with its store.
pub(crate) fn run(rel: &Rel, store: &Store, inp: &Inputs<'_>, proof: &[u8]) -> bool {
    let Some(pr) = Proof::decode(rel.relation, proof) else {
        return false;
    };
    let st = statement(rel, inp);
    let hash = commitment_hash(rel, &statement_hash(rel, store, &st, inp.ctx), &pr.t_a1);
    let z = Reduced::new(&pr);
    tbox::verify(rel, store, &st, &pr, hash, &z)
}

/// The five relations' tables, built once.
///
/// Building them takes some milliseconds per relation; verifying only reads
/// them, so one shared `&Verifier` serves any number of threads at once.
pub struct Verifier {
    stores: [OnceStore; 5],
}

impl fmt::Debug for Verifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Verifier").finish_non_exhaustive()
    }
}

impl Default for Verifier {
    fn default() -> Self {
        Self::new()
    }
}

/// With `std`, a relation's tables are built on its first proof.
#[cfg(feature = "std")]
type OnceStore = std::sync::OnceLock<Store>;

/// Without `std` there is no thread-safe lazy cell without `unsafe`: the
/// tables are built with the [`Verifier`].
#[cfg(not(feature = "std"))]
struct OnceStore(Store);

#[cfg(any(test, not(feature = "std")))]
const ORDER: [Relation; 5] = [
    Relation::Send,
    Relation::Refresh,
    Relation::ConvertBack,
    Relation::Clawback,
    Relation::Register,
];

fn index(relation: Relation) -> usize {
    match relation {
        Relation::Send => 0,
        Relation::Refresh => 1,
        Relation::ConvertBack => 2,
        Relation::Clawback => 3,
        Relation::Register => 4,
    }
}

impl Verifier {
    /// A verifier. With the `std` feature each relation's tables are built
    /// on its first proof; without it, all five are built here.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(feature = "std")]
        let stores = core::array::from_fn(|_| std::sync::OnceLock::new());
        #[cfg(not(feature = "std"))]
        let stores = ORDER.map(|r| OnceStore(Store::new(r.rel())));
        Self { stores }
    }

    pub(crate) fn store(&self, relation: Relation) -> Option<&Store> {
        let cell = self.stores.get(index(relation))?;
        #[cfg(feature = "std")]
        let store = cell.get_or_init(|| Store::new(relation.rel()));
        #[cfg(not(feature = "std"))]
        let store = &cell.0;
        Some(store)
    }

    /// `verifySend`: the sender's Send of `send` (three parts: sender,
    /// destination, issuer) from its stored `spending`.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn send(
        &self,
        proof: &[u8],
        context: &[u8; 32],
        sender: &PublicKey,
        destination: &PublicKey,
        issuer: &PublicKey,
        spending: &Ciphertext,
        send: &Encryption,
    ) -> bool {
        send_with(
            Some(self),
            proof,
            context,
            sender,
            destination,
            issuer,
            spending,
            send,
        )
    }

    /// `verifyRefresh`: `refresh` (two parts: holder, issuer) encrypts the
    /// holder's `balance` (spending plus inbox) again.
    #[must_use]
    pub fn refresh(
        &self,
        proof: &[u8],
        context: &[u8; 32],
        holder: &PublicKey,
        issuer: &PublicKey,
        balance: &Ciphertext,
        refresh: &Encryption,
    ) -> bool {
        refresh_with(Some(self), proof, context, holder, issuer, balance, refresh)
    }

    /// `verifyConvertBack`: the holder's stored `spending` less `amount` is
    /// a balance of 32 bits.
    #[must_use]
    pub fn convert_back(
        &self,
        proof: &[u8],
        context: &[u8; 32],
        holder: &PublicKey,
        spending: &Ciphertext,
        amount: u32,
    ) -> bool {
        convert_back_with(Some(self), proof, context, holder, spending, amount)
    }

    /// `verifyClawback`: the issuer's `mirror` decrypts to `message` under
    /// the issuer's key.
    #[must_use]
    pub fn clawback(
        &self,
        proof: &[u8],
        context: &[u8; 32],
        issuer: &PublicKey,
        mirror: &Ciphertext,
        message: &Poly,
    ) -> bool {
        clawback_with(Some(self), proof, context, issuer, mirror, message)
    }

    /// `verifyRegister`: `key` is Aᵀs + e with s and e binary.
    #[must_use]
    pub fn register(&self, proof: &[u8], context: &[u8; 32], key: &PublicKey) -> bool {
        register_with(Some(self), proof, context, key)
    }
}

/// The verifier of the free functions: one for the process with `std`;
/// without it, none (each call builds its relation's tables).
pub(crate) fn shared() -> Option<&'static Verifier> {
    #[cfg(feature = "std")]
    {
        static SHARED: std::sync::OnceLock<Verifier> = std::sync::OnceLock::new();
        Some(SHARED.get_or_init(Verifier::new))
    }
    #[cfg(not(feature = "std"))]
    {
        let _ = ORDER;
        None
    }
}

/// Verify with `verifier`'s tables, or with tables built for this call.
fn verify_with(
    verifier: Option<&Verifier>,
    relation: Relation,
    inp: &Inputs<'_>,
    proof: &[u8],
) -> bool {
    let rel = relation.rel();
    match verifier {
        Some(v) => v
            .store(relation)
            .is_some_and(|store| run(rel, store, inp, proof)),
        None => run(rel, &Store::new(rel), inp, proof),
    }
}

#[allow(clippy::too_many_arguments)]
fn send_with(
    verifier: Option<&Verifier>,
    proof: &[u8],
    context: &[u8; 32],
    sender: &PublicKey,
    destination: &PublicKey,
    issuer: &PublicKey,
    spending: &Ciphertext,
    send: &Encryption,
) -> bool {
    if send.parts.len() != crate::params::SEND_PARTS {
        return false;
    }
    let keys = [sender, destination, issuer];
    let inp = Inputs {
        ctx: context,
        key: sender,
        keys: &keys,
        enc: Some(send),
        dec: Some(spending),
        msg: None,
    };
    verify_with(verifier, Relation::Send, &inp, proof)
}

fn refresh_with(
    verifier: Option<&Verifier>,
    proof: &[u8],
    context: &[u8; 32],
    holder: &PublicKey,
    issuer: &PublicKey,
    balance: &Ciphertext,
    refresh: &Encryption,
) -> bool {
    if refresh.parts.len() != crate::params::REFRESH_PARTS {
        return false;
    }
    let keys = [holder, issuer];
    let inp = Inputs {
        ctx: context,
        key: holder,
        keys: &keys,
        enc: Some(refresh),
        dec: Some(balance),
        msg: None,
    };
    verify_with(verifier, Relation::Refresh, &inp, proof)
}

fn convert_back_with(
    verifier: Option<&Verifier>,
    proof: &[u8],
    context: &[u8; 32],
    holder: &PublicKey,
    spending: &Ciphertext,
    amount: u32,
) -> bool {
    let msg = amount_message(amount);
    let inp = Inputs {
        ctx: context,
        key: holder,
        keys: &[],
        enc: None,
        dec: Some(spending),
        msg: Some(&msg),
    };
    verify_with(verifier, Relation::ConvertBack, &inp, proof)
}

fn clawback_with(
    verifier: Option<&Verifier>,
    proof: &[u8],
    context: &[u8; 32],
    issuer: &PublicKey,
    mirror: &Ciphertext,
    message: &Poly,
) -> bool {
    let inp = Inputs {
        ctx: context,
        key: issuer,
        keys: &[],
        enc: None,
        dec: Some(mirror),
        msg: Some(message),
    };
    verify_with(verifier, Relation::Clawback, &inp, proof)
}

fn register_with(
    verifier: Option<&Verifier>,
    proof: &[u8],
    context: &[u8; 32],
    key: &PublicKey,
) -> bool {
    let inp = Inputs {
        ctx: context,
        key,
        keys: &[],
        enc: None,
        dec: None,
        msg: None,
    };
    verify_with(verifier, Relation::Register, &inp, proof)
}

/// [`Verifier::send`] on the shared verifier (`std`), or on tables built
/// for this call.
#[must_use]
pub fn send(
    proof: &[u8],
    context: &[u8; 32],
    sender: &PublicKey,
    destination: &PublicKey,
    issuer: &PublicKey,
    spending: &Ciphertext,
    send: &Encryption,
) -> bool {
    send_with(
        shared(),
        proof,
        context,
        sender,
        destination,
        issuer,
        spending,
        send,
    )
}

/// [`Verifier::refresh`] on the shared verifier (`std`), or on tables
/// built for this call.
#[must_use]
pub fn refresh(
    proof: &[u8],
    context: &[u8; 32],
    holder: &PublicKey,
    issuer: &PublicKey,
    balance: &Ciphertext,
    refresh: &Encryption,
) -> bool {
    refresh_with(shared(), proof, context, holder, issuer, balance, refresh)
}

/// [`Verifier::convert_back`] on the shared verifier (`std`), or on tables
/// built for this call.
#[must_use]
pub fn convert_back(
    proof: &[u8],
    context: &[u8; 32],
    holder: &PublicKey,
    spending: &Ciphertext,
    amount: u32,
) -> bool {
    convert_back_with(shared(), proof, context, holder, spending, amount)
}

/// [`Verifier::clawback`] on the shared verifier (`std`), or on tables
/// built for this call.
#[must_use]
pub fn clawback(
    proof: &[u8],
    context: &[u8; 32],
    issuer: &PublicKey,
    mirror: &Ciphertext,
    message: &Poly,
) -> bool {
    clawback_with(shared(), proof, context, issuer, mirror, message)
}

/// [`Verifier::register`] on the shared verifier (`std`), or on tables
/// built for this call.
#[must_use]
pub fn register(proof: &[u8], context: &[u8; 32], key: &PublicKey) -> bool {
    register_with(shared(), proof, context, key)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::indexing_slicing, clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_rows_line_up() {
        for r in ORDER {
            let rel = r.rel();
            // z4's rows are the fixed rows; z5's the variable ones.
            assert_eq!(rel.nprime4(), rel.nfixed, "{r:?}");
            assert_eq!(store::fixed_rows(rel).len(), rel.nfixed);
            assert_eq!(rel.qm_l, rel.qe_l + 2);
            assert_eq!(rel.lext, rel.qm_l + 1);
            assert_eq!(rel.ps + rel.nbin, rel.m1);
            assert_eq!(rel.gamma * rel.m, Q - 1);
        }
        assert_eq!(index(Relation::Register), 4);
        assert_eq!(RANDOMNESS_RANK, 25);
    }
}
