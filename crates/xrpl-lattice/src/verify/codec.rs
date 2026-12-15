//! The proof's byte form (`lnp_tbox_decproof`, `lnp_tbox_encproof`).
//!
//! In order: tB (lext polynomials, 44 bits a coefficient, each below q),
//! h (2, the same), tA1 (kmsis, 44 − D bits), the challenge c (64 values of
//! 5 bits, each below 17), the hint (kmsis polynomials, `ghint` codes), then
//! z1, z21, z3, z4 and z5 (`grandom` codes: a unary high part and a
//! two's-complement low part of log2 σ + 1 bits), and the end mark. Every
//! code has one form, so decoding and encoding again gives the same bytes.

use alloc::vec::Vec;
use core::fmt;

use super::arith::P;
use super::rel::{Rel, Relation, LOG2OMEGA, LOG2Q, NY, OMEGA};
use super::xof::{Reader, Writer};
use crate::params::{DEGREE, MAX_PROOF_BYTES, Q};

/// A polynomial of small signed values (z, the hint, the challenge).
pub(crate) type S = [i64; DEGREE];

/// A decoded proof of one relation.
///
/// Its `Debug` gives the relation and the sizes only.
#[derive(Clone, PartialEq, Eq)]
pub struct Proof {
    pub(crate) relation: Relation,
    pub(crate) t_b: Vec<P>,
    pub(crate) h: Vec<P>,
    pub(crate) t_a1: Vec<P>,
    /// In [−8, 8].
    pub(crate) c: S,
    pub(crate) hint: Vec<S>,
    pub(crate) z1: Vec<S>,
    pub(crate) z21: Vec<S>,
    pub(crate) z3: Vec<S>,
    pub(crate) z4: Vec<S>,
    pub(crate) z5: Vec<S>,
}

impl fmt::Debug for Proof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Proof")
            .field("relation", &self.relation)
            .field("t_b", &self.t_b.len())
            .field("z1", &self.z1.len())
            .field("z21", &self.z21.len())
            .finish_non_exhaustive()
    }
}

fn uniform(r: &mut Reader<'_>, n: usize, bits: usize, m: u64) -> Option<Vec<P>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut p = [0u64; DEGREE];
        for c in &mut p {
            *c = r.get(bits)?;
        }
        // `_udecode` refuses the polynomial when a value is not below m.
        if p.iter().any(|&c| c >= m) {
            return None;
        }
        out.push(p);
    }
    Some(out)
}

/// One `ghint` code: 00 → 0, 01 → 1, 10 → −1, 11 then j zeros and a one →
/// (j + 4)/2 for j even, −(j + 3)/2 for j odd.
fn ghint(r: &mut Reader<'_>) -> Option<i64> {
    let b0 = r.bit()?;
    let b1 = r.bit()?;
    Some(match (b0, b1) {
        (false, false) => 0,
        (false, true) => 1,
        (true, false) => -1,
        (true, true) => {
            let mut j: i64 = 0;
            while !r.bit()? {
                j += 1;
            }
            if j % 2 == 0 {
                (j + 4) / 2
            } else {
                -(j + 3) / 2
            }
        }
    })
}

fn put_ghint(w: &mut Writer, v: i64) {
    match v {
        0 => w.put(0b00, 2),
        1 => w.put(0b10, 2),
        -1 => w.put(0b01, 2),
        _ => {
            w.put(0b11, 2);
            // v ≥ 2: j = 2v − 4; v ≤ −2: j = −2v − 3.
            let j = if v > 0 { 2 * v - 4 } else { -2 * v - 3 };
            for _ in 0..j {
                w.bit(false);
            }
            w.bit(true);
        }
    }
}

/// One `grandom` code of log2 σ = `log2o`: a unary count of ones and a
/// zero (z1 = −n/2 for n even, (n + 1)/2 for n odd), then log2o + 1 bits of
/// z0 in two's complement; z = 2^(log2o + 1) z1 + z0.
fn grandom(r: &mut Reader<'_>, log2o: usize) -> Option<i64> {
    let bits = log2o + 1;
    let mut ones: i64 = 0;
    while r.bit()? {
        ones += 1;
    }
    let z1 = if ones % 2 == 0 {
        -ones / 2
    } else {
        (ones + 1) / 2
    };
    let raw = r.get(bits)?;
    // raw < 2^bits ≤ 2²⁴: sign-extend from `bits` bits.
    #[allow(clippy::cast_possible_wrap)]
    let raw = raw as i64;
    let z0 = if raw >> (bits - 1) & 1 == 1 {
        raw - (1 << bits)
    } else {
        raw
    };
    Some((z1 << bits) + z0)
}

fn put_grandom(w: &mut Writer, z: i64, log2o: usize) {
    let bits = log2o + 1;
    let ao: i64 = 1 << bits;
    let mut z0 = z.rem_euclid(ao);
    if z0 >= ao / 2 {
        z0 -= ao;
    }
    let z1 = (z - z0) >> bits;
    let ones = if z1 <= 0 { -2 * z1 } else { 2 * z1 - 1 };
    for _ in 0..ones {
        w.bit(true);
    }
    w.bit(false);
    // z0 in [−ao/2, ao/2): its low `bits` bits.
    #[allow(clippy::cast_sign_loss)]
    let low = (z0 as u64) & ((1u64 << bits) - 1);
    w.put(low, bits);
}

fn smalls<F: FnMut(&mut Reader<'_>) -> Option<i64>>(
    r: &mut Reader<'_>,
    n: usize,
    mut code: F,
) -> Option<Vec<S>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut p = [0i64; DEGREE];
        for c in &mut p {
            *c = code(r)?;
        }
        out.push(p);
    }
    Some(out)
}

impl Proof {
    /// Decode the proof of `relation`, as the C does, and refuse any byte
    /// string that is not exactly one proof: a value out of its range, a
    /// code that runs past the end, a bad end mark, a length that is not the
    /// decoded length, an empty or oversized proof.
    #[must_use]
    pub fn decode(relation: Relation, bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_PROOF_BYTES {
            return None;
        }
        let rel = relation.rel();
        let mut r = Reader::new(bytes);
        let t_b = uniform(&mut r, rel.lext, LOG2Q, Q)?;
        let h = uniform(&mut r, 2, LOG2Q, Q)?;
        let t_a1 = uniform(&mut r, rel.kmsis, LOG2Q - rel.d, 1 << (LOG2Q - rel.d))?;
        let c_raw = uniform(&mut r, 1, LOG2OMEGA, 2 * OMEGA + 1)?;
        let mut c = [0i64; DEGREE];
        for (o, &v) in c.iter_mut().zip(c_raw.first()?) {
            // v < 17.
            #[allow(clippy::cast_possible_wrap)]
            let v = v as i64;
            // `intvec_redc` modulo 17: to [−8, 8].
            *o = if v > 8 { v - 17 } else { v };
        }
        let hint = smalls(&mut r, rel.kmsis, ghint)?;
        let z1 = smalls(&mut r, rel.m1, |r| grandom(r, rel.log2stdev1))?;
        let z21 = smalls(&mut r, rel.m2 - rel.kmsis, |r| grandom(r, rel.log2stdev2))?;
        let z3 = smalls(&mut r, NY, |r| grandom(r, rel.log2stdev3))?;
        let z4 = smalls(&mut r, NY, |r| grandom(r, rel.log2stdev4))?;
        let z5 = smalls(&mut r, NY, |r| grandom(r, rel.log2stdev5))?;
        if r.end()? != bytes.len() {
            return None;
        }
        Some(Self {
            relation,
            t_b,
            h,
            t_a1,
            c,
            hint,
            z1,
            z21,
            z3,
            z4,
            z5,
        })
    }

    /// The bytes of the proof (`lnp_tbox_encproof`).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let rel: &Rel = self.relation.rel();
        let mut w = Writer::new();
        w.polys(&self.t_b, LOG2Q);
        w.polys(&self.h, LOG2Q);
        w.polys(&self.t_a1, LOG2Q - rel.d);
        for &v in &self.c {
            // v in [−8, 8]: v mod 17.
            #[allow(clippy::cast_sign_loss)]
            let u = v.rem_euclid(17) as u64;
            w.put(u, LOG2OMEGA);
        }
        for p in &self.hint {
            for &v in p {
                put_ghint(&mut w, v);
            }
        }
        for (polys, log2o) in [
            (&self.z1, rel.log2stdev1),
            (&self.z21, rel.log2stdev2),
            (&self.z3, rel.log2stdev3),
            (&self.z4, rel.log2stdev4),
            (&self.z5, rel.log2stdev5),
        ] {
            for p in polys {
                for &z in p {
                    put_grandom(&mut w, z, log2o);
                }
            }
        }
        w.end()
    }

    /// The relation this proof is of.
    #[must_use]
    pub fn relation(&self) -> Relation {
        self.relation
    }
}
