//! What a relation's verifier computes once (`lin_verifier_store_init`):
//! the commitment keys A1, A2′ and B′ (`abdlop_keygen` from 32 zero bytes),
//! the statement rows that depend on no transaction, σ of them, and the
//! SHAKE128 state after the transcript's bytes of those rows.

use alloc::vec::Vec;

use sha3::digest::Update;
use sha3::Shake128;

use super::arith::{from_i64, Nt, P, ZERO};
use super::rel::{Rel, Shape, LOG2Q};
use super::tbox::ods_of;
use super::xof::{dom2, upoly, Writer};
use crate::params::{DEGREE, KEY_RANK, Q, RANDOMNESS_RANK};
use crate::pp::A;

/// The seed of the public parameters (`rel_ppseed`).
const PP_SEED: [u8; 32] = [0; 32];

/// A relation's store.
pub(crate) struct Store {
    /// A1 (kmsis × m1), A2′ (kmsis × (m2 − kmsis)), B′ (lext × (m2 −
    /// kmsis)), row-major, NTT form.
    pub(crate) a1: Vec<Nt>,
    pub(crate) a2: Vec<Nt>,
    pub(crate) bp: Vec<Nt>,
    /// σ of the fixed rows' nonzero entries: (row, column, σ(Ds)).
    pub(crate) ods_fix: Vec<(usize, usize, Nt)>,
    /// SHAKE128 after the fixed rows' bytes (`hprefix`).
    pub(crate) prefix: Shake128,
}

/// Polynomial (i, j) of A (M × N, row-major), in [0, q).
pub(crate) fn a_poly(i: usize, j: usize) -> P {
    let mut out = ZERO;
    let at = (i * RANDOMNESS_RANK + j) * DEGREE;
    if let Some(src) = A.get(at..at + DEGREE) {
        for (o, &c) in out.iter_mut().zip(src) {
            *o = from_i64(c);
        }
    }
    out
}

/// Polynomial (k, i) of A, that is (i, k) of Aᵀ.
pub(crate) fn at_poly(k: usize, i: usize) -> P {
    a_poly(k, i)
}

/// The constant c (centred i64) as a polynomial.
fn constant_i64(c: i64) -> P {
    let mut out = ZERO;
    if let Some(first) = out.first_mut() {
        *first = from_i64(c);
    }
    out
}

/// The rows of Ds that depend on no transaction (`rel_init`).
pub(crate) fn fixed_rows(rel: &Rel) -> Vec<Vec<P>> {
    let ncols = rel.ncols();
    let mut rows: Vec<Vec<P>> = Vec::with_capacity(rel.nfixed);
    match rel.shape {
        Shape::Send | Shape::Refresh => {
            // Id (n) | A (m) | Aᵀ at the secret's columns (n)
            for i in 0..RANDOMNESS_RANK {
                let mut row = alloc::vec![ZERO; ncols];
                if let Some(p) = row.get_mut(i) {
                    *p = constant_i64(1);
                }
                rows.push(row);
            }
            for i in 0..KEY_RANK {
                let mut row = alloc::vec![ZERO; ncols];
                for (j, p) in row.iter_mut().take(RANDOMNESS_RANK).enumerate() {
                    *p = a_poly(i, j);
                }
                rows.push(row);
            }
            for i in 0..RANDOMNESS_RANK {
                let mut row = alloc::vec![ZERO; ncols];
                for (k, p) in row.iter_mut().skip(rel.sk).take(KEY_RANK).enumerate() {
                    *p = at_poly(k, i);
                }
                rows.push(row);
            }
        }
        Shape::Decrypt => {
            for i in 0..RANDOMNESS_RANK {
                let mut row = alloc::vec![ZERO; ncols];
                for (k, p) in row.iter_mut().skip(rel.sk).take(KEY_RANK).enumerate() {
                    *p = at_poly(k, i);
                }
                rows.push(row);
            }
        }
        Shape::Key => {}
    }
    rows
}

fn matrix(rows: usize, cols: usize, dom: u32) -> Vec<Nt> {
    let mut out = Vec::with_capacity(rows * cols);
    for i in 0..rows {
        for j in 0..cols {
            let idx = u32::try_from(i * cols + j).unwrap_or(0);
            out.push(Nt::new(&upoly(Q, LOG2Q, &PP_SEED, dom2(dom, idx))));
        }
    }
    out
}

impl Store {
    pub(crate) fn new(rel: &Rel) -> Self {
        let n21 = rel.m2 - rel.kmsis;
        let fixed = fixed_rows(rel);
        let mut w = Writer::new();
        for row in &fixed {
            w.polys(row, LOG2Q);
        }
        let mut prefix = Shake128::default();
        prefix.update(&w.bytes());
        Self {
            a1: matrix(rel.kmsis, rel.m1, 0),
            a2: matrix(rel.kmsis, n21, 1),
            bp: matrix(rel.lext, n21, 2),
            ods_fix: ods_of(&fixed),
            prefix,
        }
    }
}
