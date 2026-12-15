//! The verifier of LaZer's `lnp-tbox` proof as Lether's C2 relations use
//! it: `_lnp_tbox_verify`, its Schwartz–Zippel accumulators, and
//! `lnp_quad_many_verify` / `lnp_quad_verify` (`src/lin-proofs.c`,
//! `src/lnp-quad-many.c`, `src/lnp-quad.c`).
//!
//! Every polynomial is kept modulo q, in [0, q). The C keeps some in other
//! representatives of the same class (its additions reduce lazily, its
//! remainders keep the sign), but every value it hashes, compares or
//! measures is first brought to the same representative this code uses:
//! centred for norms, [0, q) for the transcript. The results are the same.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use super::arith::{
    add, add_assign, add_scaled, centre, constant, from_i64, mulq, neg, rot32, rq, scale, sigma,
    sub, Acc, Nt, INV2, P, ZERO,
};
use super::codec::{Proof, S};
use super::rel::{Rel, BALANCE_RANGE, KEY_EXACT, LAMBDA, LOG2Q, NO_RANGE, NY, SF_BAL};
use super::store::Store;
use super::xof::{absorb, brandom, challenge, dom2, shake, upoly, urandom, Writer};
use crate::params::{DEGREE, Q};

/// 1/4 modulo q.
const INV4: u64 = 6_597_069_767_200;
/// d − 1.
const DM1: usize = DEGREE - 1;

/// One quadratic equation zᵀ R2 z + r1·z + r0 = 0 over the interleaved
/// vector z = (s0, σ(s0), s1, σ(s1), …): R2 upper-triangular and sparse,
/// r1 sparse.
#[derive(Clone)]
pub(crate) struct Eq {
    pub(crate) r2: BTreeMap<(usize, usize), P>,
    pub(crate) r1: BTreeMap<usize, P>,
    pub(crate) r0: P,
}

impl Eq {
    pub(crate) fn new() -> Self {
        Self {
            r2: BTreeMap::new(),
            r1: BTreeMap::new(),
            r0: ZERO,
        }
    }

    fn r2_add(&mut self, row: usize, col: usize, p: &P) {
        add_assign(self.r2.entry((row, col)).or_insert(ZERO), p);
    }

    fn r1_add(&mut self, i: usize, p: &P) {
        add_assign(self.r1.entry(i).or_insert(ZERO), p);
    }

    /// One coefficient of r1[i] += v.
    fn r1_coeff(&mut self, i: usize, k: usize, v: u64) {
        let p = self.r1.entry(i).or_insert(ZERO);
        if let Some(c) = p.get_mut(k) {
            *c = rq(i128::from(*c) + i128::from(v));
        }
    }

    /// self += k other (`___schwartz_zippel_accumulate`), k in [0, q).
    fn add_scaled(&mut self, k: u64, other: &Self) {
        for (&(r, c), p) in &other.r2 {
            add_scaled(self.r2.entry((r, c)).or_insert(ZERO), k, p);
        }
        for (&i, p) in &other.r1 {
            add_scaled(self.r1.entry(i).or_insert(ZERO), k, p);
        }
        add_scaled(&mut self.r0, k, &other.r0);
    }

    /// self += other (`___schwartz_zippel_accumulate_`).
    fn add(&mut self, other: &Self) {
        self.add_scaled(1, other);
    }

    /// U σ(self) U: σ on every entry, and the 2×2 blocks of (s, σ(s))
    /// swapped (`___shuffleauto2x2submatssparse`,
    /// `___shuffleautovecsparse`).
    fn shuffled(&self) -> Self {
        let mut out = Self::new();
        for (&(r, c), p) in &self.r2 {
            let (nr, nc) = match (r % 2, c % 2) {
                (0, 0) => (r + 1, c + 1),
                (1, 1) => (r - 1, c - 1),
                (1, _) => (r - 1, c + 1),
                // Even row, odd column: an entry of a diagonal block stays
                // (its image would fall below the diagonal).
                _ if r + 1 > c - 1 => (r, c),
                _ => (r + 1, c - 1),
            };
            out.r2_add(nr, nc, &sigma(p));
        }
        for (&i, p) in &self.r1 {
            out.r1_add(i ^ 1, &sigma(p));
        }
        out.r0 = sigma(&self.r0);
        out
    }

    /// x³² self.
    fn rot32(&self) -> Self {
        Self {
            r2: self.r2.iter().map(|(&k, p)| (k, rot32(p))).collect(),
            r1: self.r1.iter().map(|(&k, p)| (k, rot32(p))).collect(),
            r0: rot32(&self.r0),
        }
    }

    fn scale(&mut self, k: u64) {
        for p in self.r2.values_mut() {
            *p = scale(k, p);
        }
        for p in self.r1.values_mut() {
            *p = scale(k, p);
        }
        self.r0 = scale(k, &self.r0);
    }

    /// (R2 x)_r = Σ_c R2[r, c] x_c for each row r of R2 that has an
    /// entry: R2 as stored (upper-triangular), as the quadratic form
    /// Σ R2[r, c] x_r x_c reads it. The entries and indices are public;
    /// x may be secret.
    pub(crate) fn r2_times(&self, x: &[Nt]) -> BTreeMap<usize, P> {
        let mut rows: BTreeMap<usize, Acc> = BTreeMap::new();
        for (&(r, c), p) in &self.r2 {
            if let Some(xc) = x.get(c) {
                rows.entry(r).or_insert_with(Acc::new).add(&Nt::new(p), xc);
            }
        }
        rows.into_iter().map(|(r, acc)| (r, acc.finish())).collect()
    }

    /// r1 · x.
    pub(crate) fn r1_dot(&self, x: &[Nt]) -> P {
        let mut acc = Acc::new();
        for (&k, p) in &self.r1 {
            if let Some(xk) = x.get(k) {
                acc.add(&Nt::new(p), xk);
            }
        }
        acc.finish()
    }

    /// The equation's value at x: Σ R2[r, c] x_r x_c + r1 · x + r0.
    pub(crate) fn eval(&self, x: &[Nt]) -> P {
        let mut acc = Acc::new();
        for (r, p) in self.r2_times(x) {
            if let Some(xr) = x.get(r) {
                acc.add(xr, &Nt::new(&p));
            }
        }
        add(&add(&acc.finish(), &self.r1_dot(x)), &self.r0)
    }

    /// self += μ other, μ a polynomial (`_schwartz_zippel_poly`'s sum).
    pub(crate) fn add_mul(&mut self, mu: &Nt, other: &Self) {
        let times = |p: &P| -> P {
            let mut acc = Acc::new();
            acc.add(mu, &Nt::new(p));
            acc.finish()
        };
        for (&k, p) in &other.r2 {
            add_assign(self.r2.entry(k).or_insert(ZERO), &times(p));
        }
        for (&k, p) in &other.r1 {
            add_assign(self.r1.entry(k).or_insert(ZERO), &times(p));
        }
        add_assign(&mut self.r0, &times(&other.r0));
    }
}

/// (e + U σ(e) U + x³² e' + x³² U σ(e') U) / 2 (`___schwartz_zippel_auto`):
/// an equation whose constant coefficient is the sum of the accumulated
/// ones'.
fn auto(e: &Eq, e2: &Eq) -> Eq {
    let mut out = e.clone();
    out.add(&e.shuffled());
    out.add(&e2.rot32());
    out.add(&e2.shuffled().rot32());
    out.scale(INV2);
    out
}

/// The accumulators: λ/2 first ones and λ/2 second ones (`R2prime_sz`,
/// `R2prime_sz2`).
struct Accs {
    one: [Eq; 2],
    two: [Eq; 2],
}

impl Accs {
    /// Equation k of a set of λ: the first accumulators take the even k, the
    /// second the odd.
    fn add_k(&mut self, k: usize, e: &Eq) {
        let acc = if k.is_multiple_of(2) {
            self.one.get_mut(k / 2)
        } else {
            self.two.get_mut(k / 2)
        };
        if let Some(acc) = acc {
            acc.add(e);
        }
    }

    /// `___schwartz_zippel_accumulate2` for one equation: V = two values
    /// from (seed, dom), drawn again (the same) for each of the λ/2 pairs.
    fn add2(&mut self, e: &Eq, seed: &[u8; 32], dom: u32) {
        let v = urandom(2, Q, LOG2Q, seed, u64::from(dom));
        let (v0, v1) = (
            v.first().copied().unwrap_or(0),
            v.get(1).copied().unwrap_or(0),
        );
        for acc in &mut self.one {
            acc.add_scaled(v0, e);
        }
        for acc in &mut self.two {
            acc.add_scaled(v1, e);
        }
    }
}

/// The C2 statement in the form the tbox verifier reads it.
pub(crate) struct Statement {
    /// Ds rows `nfixed..nprime`, every column.
    pub(crate) ds_var: Vec<Vec<P>>,
    /// u (nprime polynomials).
    pub(crate) u: Vec<P>,
    /// The decryption statement: barC (28), bar_ct, Δ_h, Δ_m, sf.
    pub(crate) bar_c: Vec<P>,
    pub(crate) bar_ct: P,
    pub(crate) delta_h: Vec<P>,
    pub(crate) delta_m: Vec<P>,
    pub(crate) sf: P,
    /// The public key of the key equations (Register).
    pub(crate) pk: Vec<P>,
}

/// The coefficients of a vector of polynomials, flat.
fn flat(polys: &[P]) -> impl Iterator<Item = u64> + '_ {
    polys.iter().flat_map(|p| p.iter().copied())
}

fn flat_s(polys: &[S]) -> impl Iterator<Item = i64> + '_ {
    polys.iter().flat_map(|p| p.iter().copied())
}

/// A polynomial from 64 values of a slice, from `at`.
fn poly_at(v: &[u64], at: usize) -> P {
    let mut out = ZERO;
    if let Some(src) = v.get(at..at + DEGREE) {
        out.copy_from_slice(src);
    }
    out
}

pub(crate) fn l2(polys: &[S]) -> u128 {
    flat_s(polys)
        .map(|z| u128::from(z.unsigned_abs()).pow(2))
        .sum()
}

/// V (λ × 256, from seed and dom) and V R for the 256 rows R_i of ±1/0 of
/// `brandom(ncols, seed, rdom + i)`: the challenge of an approximate range
/// proof, as `___schwartz_zippel_accumulate_z3/z4/z5` expand it.
fn v_and_vr(seed: &[u8; 32], dom: u32, ncols: usize, rdom: u64) -> (Vec<Vec<u64>>, Vec<Vec<u64>>) {
    let v: Vec<Vec<u64>> = (0..LAMBDA)
        .map(|k| {
            let idx = u32::try_from(k * 256).unwrap_or(0);
            urandom(256, Q, LOG2Q, seed, dom2(dom, idx))
        })
        .collect();
    // Each sum has 256 terms below 2⁴⁴: it fits an i64.
    let mut svr = vec![vec![0i64; ncols]; LAMBDA];
    for i in 0..256u64 {
        let r = brandom(ncols, seed, rdom + i);
        let i = usize::try_from(i).unwrap_or(0);
        for (row, vk) in svr.iter_mut().zip(&v) {
            // V[k][i] < q < 2⁴⁴.
            #[allow(clippy::cast_possible_wrap)]
            let chal = vk.get(i).copied().unwrap_or(0) as i64;
            for (acc, &rj) in row.iter_mut().zip(&r) {
                match rj {
                    1 => *acc += chal,
                    -1 => *acc -= chal,
                    _ => {}
                }
            }
        }
    }
    let vr = svr
        .into_iter()
        .map(|row| row.into_iter().map(from_i64).collect())
        .collect();
    (v, vr)
}

/// r0 of a range equation: −⟨z, V_k⟩.
fn minus_dot(z: &[S], vk: &[u64]) -> P {
    let mut acc: i128 = 0;
    for (zi, &v) in flat_s(z).zip(vk) {
        acc += i128::from(zi) * i128::from(v);
    }
    constant(rq(-acc))
}

/// The approximate range proof of z4 (or z5): `___schwartz_zippel_accumulate_z4`.
struct Arp<'a> {
    /// σ of the Ds rows of this proof, NTT form: (row, column, σ(Ds)).
    ods: &'a [(usize, usize, Nt)],
    /// The u rows.
    u: &'a [P],
    /// z4 or z5.
    z: &'a [S],
    /// The domain of the rows of R′: 256 (z4) or 512 (z5).
    rdom: u64,
    /// β and y in the interleaved vector.
    ibeta: usize,
    iy: usize,
}

fn sz_arp(rel: &Rel, accs: &mut Accs, seed: &[u8; 32], dom: u32, a: &Arp<'_>) {
    let nrows = a.u.len();
    let (v, vr) = v_and_vr(seed, dom, nrows * DEGREE, a.rdom);
    let u_flat: Vec<u64> = flat(a.u).collect();
    for (k, (vk, vrk)) in v.iter().zip(&vr).enumerate() {
        // V R u, exact (4,992 products below 2⁸⁸).
        let mut vru: i128 = 0;
        for (&x, &y) in vrk.iter().zip(&u_flat) {
            vru += i128::from(x) * i128::from(y);
        }
        let vru = rq(vru);
        // x³² V R / 2, by rows of Ds.
        let vr_pol: Vec<Nt> = (0..nrows)
            .map(|row| {
                let p = poly_at(vrk, row * DEGREE);
                Nt::new(&rot32(&scale(INV2, &p)))
            })
            .collect();
        // (x³² V R / 2) σ(Ds), column by column.
        let mut cols: Vec<Acc> = (0..rel.ncols()).map(|_| Acc::new()).collect();
        for (row, col, ods) in a.ods {
            if let (Some(acc), Some(x)) = (cols.get_mut(*col), vr_pol.get(*row)) {
                acc.add(x, ods);
            }
        }
        let mut e = Eq::new();
        for (col, acc) in cols.iter().enumerate() {
            let p = acc.finish();
            if p == ZERO {
                continue;
            }
            e.r2_add(1 + 2 * col, a.ibeta, &neg(&p));
            e.r2_add(1 + 2 * col, a.ibeta + 1, &p);
        }
        for i in 0..NY {
            e.r1_add(a.iy + 1 + 2 * i, &poly_at(vk, i * DEGREE));
        }
        let c = mulq(INV2, vru);
        e.r1_coeff(a.ibeta, DEGREE / 2, rq(-i128::from(c)));
        e.r1_coeff(a.ibeta + 1, DEGREE / 2, c);
        e.r0 = minus_dot(a.z, vk);
        accs.add_k(k, &e);
    }
}

/// The approximate range proof of z3 on the binary columns:
/// `___schwartz_zippel_accumulate_z3`.
fn sz_z3(rel: &Rel, accs: &mut Accs, seed: &[u8; 32], dom: u32, z3: &[S]) {
    let (v, vr) = v_and_vr(seed, dom, rel.nex * DEGREE, 0);
    let ibeta = rel.ibeta();
    let iy3 = 2 * rel.m1;
    for (k, (vk, vrk)) in v.iter().zip(&vr).enumerate() {
        let mut e = Eq::new();
        for j in 0..rel.nbin {
            let p = scale(INV2, &poly_at(vrk, j * DEGREE));
            let col = rel.ps + j;
            e.r2_add(1 + 2 * col, ibeta, &p);
            e.r2_add(1 + 2 * col, ibeta + 1, &p);
        }
        for i in 0..NY {
            e.r1_add(iy3 + 1 + 2 * i, &poly_at(vk, i * DEGREE));
        }
        e.r0 = minus_dot(z3, vk);
        accs.add_k(k, &e);
    }
}

/// β² = 1 by its coefficients 1..63 (`___schwartz_zippel_accumulate_beta3`):
/// (β + σ(β))/2 has a zero coefficient i.
fn sz_beta3(accs: &mut Accs, seed: &[u8; 32], ibeta: usize) {
    let v = urandom(DM1 * LAMBDA, Q, LOG2Q, seed, 0);
    for i in 1..DEGREE {
        for j in 0..LAMBDA / 2 {
            for (second, idx) in [(false, 2 * j), (true, 2 * j + 1)] {
                let x = v.get((i - 1) * LAMBDA + idx).copied().unwrap_or(0);
                let c = mulq(INV2, x);
                let mut e = Eq::new();
                e.r1_coeff(ibeta, i, c);
                e.r1_coeff(ibeta + 1, i, c);
                let acc = if second {
                    accs.two.get_mut(j)
                } else {
                    accs.one.get_mut(j)
                };
                if let Some(acc) = acc {
                    acc.add(&e);
                }
            }
        }
    }
}

/// The same for x³² (β − σ(β))/2 (`…_beta4`, `…_beta5`).
fn sz_beta4(accs: &mut Accs, seed: &[u8; 32], dom: u32, ibeta: usize) {
    let v = urandom(DM1 * LAMBDA, Q, LOG2Q, seed, u64::from(dom));
    for i in 1..DEGREE {
        let pos = if i < DEGREE / 2 {
            i + DEGREE / 2
        } else {
            i - DEGREE / 2
        };
        for j in 0..LAMBDA / 2 {
            for (second, idx) in [(false, 2 * j), (true, 2 * j + 1)] {
                let x = v.get((i - 1) * LAMBDA + idx).copied().unwrap_or(0);
                let c = mulq(INV2, x);
                let mc = rq(-i128::from(c));
                let (ca, cb) = if i < DEGREE / 2 { (mc, c) } else { (c, mc) };
                let mut e = Eq::new();
                e.r1_coeff(ibeta, pos, ca);
                e.r1_coeff(ibeta + 1, pos, cb);
                let acc = if second {
                    accs.two.get_mut(j)
                } else {
                    accs.one.get_mut(j)
                };
                if let Some(acc) = acc {
                    acc.add(&e);
                }
            }
        }
    }
}

/// The binary columns: ⟨s, s − 1⟩ = 0 (`…_bin`).
fn sz_bin(rel: &Rel, accs: &mut Accs, seed: &[u8; 32], dom: u32) {
    let minus_one = [Q - 1; DEGREE];
    let mut e = Eq::new();
    for k in rel.ps..rel.ps + rel.nbin {
        e.r2_add(2 * k, 2 * k + 1, &constant(1));
        e.r1_add(2 * k + 1, &minus_one);
    }
    accs.add2(&e, seed, dom);
}

/// The balance range: Σ 2^j bin_m and Σ 2^j bin_bal agree (`…_range`).
fn sz_range(rel: &Rel, accs: &mut Accs, seed: &[u8; 32], dom: u32) {
    let mut e = Eq::new();
    e.r0 = constant(from_i64(SF_BAL));
    for i in 0..rel.length_m {
        let w: u64 = if i + 1 < rel.length_m {
            1 << i
        } else {
            rel.beta_m
        };
        let mut p = ZERO;
        for (j, c) in p.iter_mut().take(BALANCE_RANGE).enumerate() {
            *c = mulq(1 << j, w);
        }
        e.r1_add(2 * rel.bin_m + 2 * i, &sigma(&p));
    }
    let mut p = ZERO;
    for (j, c) in p.iter_mut().take(BALANCE_RANGE).enumerate() {
        *c = rq(-(1i128 << j));
    }
    e.r1_add(2 * rel.bin_bal, &sigma(&p));
    accs.add2(&e, seed, dom);
}

/// β² = 1 as one quadratic equation (`R2prime_sz[λ/2]`, `[λ/2 + 1]`).
fn beta_eqs(ibeta: usize) -> [Eq; 2] {
    let minus_inv4 = Q - INV4;
    let mut a = Eq::new();
    a.r2_add(ibeta, ibeta, &constant(INV4));
    a.r2_add(ibeta, ibeta + 1, &constant(INV2));
    a.r2_add(ibeta + 1, ibeta + 1, &constant(INV4));
    a.r0 = constant(Q - 1);
    let mut b = Eq::new();
    b.r2_add(ibeta, ibeta, &constant(minus_inv4));
    b.r2_add(ibeta, ibeta + 1, &constant(INV2));
    b.r2_add(ibeta + 1, ibeta + 1, &constant(minus_inv4));
    b.r0 = constant(Q - 1);
    [a, b]
}

pub(crate) fn enc_hash(hash: &[u8; 32], polys: &[&P]) -> [u8; 32] {
    let mut w = Writer::new();
    for p in polys {
        w.polys(core::slice::from_ref(*p), LOG2Q);
    }
    let bytes = w.end();
    shake(absorb(&[hash, &bytes]))
}

/// The transcript after tB's rows of the tbox (`hash0`): ty3, ty4, ty5,
/// tβ, tβ2, in that order, after the commitment's hash.
pub(crate) fn t_hash(rel: &Rel, t_b: &[P], hash: &[u8; 32]) -> [u8; 32] {
    let at = |i: usize| t_b.get(i).unwrap_or(&ZERO);
    let mut ts: Vec<&P> = Vec::new();
    let mut loff = 0;
    if rel.nex > 0 {
        ts.extend((0..NY).map(at));
        loff += NY;
    }
    if rel.nprime > 0 {
        ts.extend((loff..loff + NY).map(at));
        if rel.add_arp {
            ts.extend((loff + NY + 1..loff + 2 * NY + 1).map(at));
        }
        loff += NY;
    }
    ts.push(at(loff));
    if rel.add_arp {
        ts.push(at(loff + NY + 1));
    }
    enc_hash(hash, &ts)
}

/// The transcript after tg, tB's rows qe_l .. qe_l + λ/2.
pub(crate) fn g_hash(rel: &Rel, t_b: &[P], hash0: &[u8; 32]) -> [u8; 32] {
    let tg: Vec<&P> = (rel.qe_l..rel.qe_l + LAMBDA / 2)
        .map(|i| t_b.get(i).unwrap_or(&ZERO))
        .collect();
    enc_hash(hash0, &tg)
}

/// The norms of z3, z4, z5 within their bounds (`__lnp_tbox_check_z345`).
pub(crate) fn z_norms_ok(rel: &Rel, z3: &[S], z4: &[S], z5: &[S]) -> bool {
    !(rel.nex > 0 && l2(z3) > rel.bz3sqr
        || rel.nprime > 0 && l2(z4) > rel.bz4
        || rel.add_arp && l2(z5) > rel.bz5)
}

/// The λ/2 Schwartz–Zippel equations, before h and g enter them: the
/// accumulators of β, the binary columns, the balance range and the
/// approximate range proofs, merged (`___schwartz_zippel_auto`). `hash` is
/// the transcript after tg, `hash0` after tB's rows; z3, z4, z5 centred.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sz_eqs(
    rel: &Rel,
    store: &Store,
    st: &Statement,
    hash: &[u8; 32],
    hash0: &[u8; 32],
    z3: &[S],
    z4: &[S],
    z5: &[S],
) -> Vec<Eq> {
    let ibeta = rel.ibeta();
    let ibeta2 = rel.ibeta2();
    let mut accs = Accs {
        one: [Eq::new(), Eq::new()],
        two: [Eq::new(), Eq::new()],
    };
    let dm1 = u32::try_from(DM1).unwrap_or(0);
    let lam = u32::try_from(LAMBDA).unwrap_or(0);
    let nprime4 = rel.nprime4();
    if rel.nex > 0 {
        sz_beta3(&mut accs, hash, ibeta);
    }
    if nprime4 > 0 {
        sz_beta4(&mut accs, hash, lam * dm1, ibeta);
    }
    if nprime4 > 0 && rel.add_arp {
        sz_beta4(&mut accs, hash, lam * 2 * dm1, ibeta2);
    }
    if rel.nbin > 0 {
        sz_bin(rel, &mut accs, hash, lam * (3 * dm1 + 1));
    }
    if rel.flags & NO_RANGE == 0 {
        sz_range(rel, &mut accs, hash, lam * (3 * dm1 + 2));
    }
    let loff3 = if rel.nex > 0 { NY } else { 0 };
    if nprime4 > 0 {
        let arp = Arp {
            ods: &store.ods_fix,
            u: st.u.get(..nprime4).unwrap_or(&[]),
            z: z4,
            rdom: 256,
            ibeta,
            iy: (rel.m1 + loff3) * 2,
        };
        sz_arp(rel, &mut accs, hash0, lam * (3 * dm1 + 3), &arp);
    }
    if nprime4 > 0 && rel.add_arp {
        let ods2 = ods_of(&st.ds_var);
        let arp = Arp {
            ods: &ods2,
            u: st.u.get(nprime4..).unwrap_or(&[]),
            z: z5,
            rdom: 512,
            ibeta: ibeta2,
            iy: (rel.m1 + loff3 + NY + 1) * 2,
        };
        sz_arp(rel, &mut accs, hash0, lam * (3 * dm1 + 3 + 256), &arp);
    }
    if rel.nex > 0 {
        sz_z3(rel, &mut accs, hash0, lam * (3 * dm1 + 3 + 512), z3);
    }
    accs.one
        .iter()
        .zip(&accs.two)
        .map(|(one, two)| auto(one, two))
        .collect()
}

/// h into the Schwartz–Zippel equations: r0_i −= h_i, and g_i (tB's row
/// qe_l + i) enters with coefficient 1.
pub(crate) fn bind_h(rel: &Rel, eqs: &mut [Eq], h: &[P]) {
    for (i, e) in eqs.iter_mut().enumerate() {
        if let Some(hi) = h.get(i) {
            e.r0 = sub(&e.r0, hi);
        }
        e.r1.insert(2 * (rel.m1 + rel.qe_l + i), constant(1));
    }
}

/// The other equations: β² = 1 (and β2² = 1), the verifiable decryption,
/// the key equations.
pub(crate) fn other_eqs(rel: &Rel, st: &Statement) -> Vec<Eq> {
    let mut eqs: Vec<Eq> = Vec::new();
    eqs.extend(beta_eqs(rel.ibeta()));
    if rel.add_arp {
        eqs.extend(beta_eqs(rel.ibeta2()));
    }
    if rel.has_dec() {
        let mut e = Eq::new();
        for (k, p) in st.bar_c.iter().enumerate() {
            e.r1_add(2 * (rel.sk + k), p);
        }
        for (j, p) in st.delta_h.iter().take(rel.length_h).enumerate() {
            e.r1_add(2 * (rel.bin_h + j), p);
        }
        for (j, p) in st.delta_m.iter().take(rel.length_m).enumerate() {
            e.r1_add(2 * (rel.bin_m + j), p);
        }
        e.r0 = add(&st.sf, &st.bar_ct);
        eqs.push(e);
    }
    if rel.flags & KEY_EXACT != 0 {
        for (i, pk) in st.pk.iter().enumerate() {
            let mut e = Eq::new();
            for k in 0..crate::params::KEY_RANK {
                e.r1_add(2 * (rel.sk + k), &super::store::at_poly(k, i));
            }
            e.r1_add(2 * (rel.sk + crate::params::KEY_RANK + i), &constant(1));
            e.r0 = neg(pk);
            eqs.push(e);
        }
    }
    eqs
}

/// μ_i of equation i of the quadratic proof (`_schwartz_zippel_poly`).
pub(crate) fn mu(hash: &[u8; 32], i: usize) -> P {
    let idx = u32::try_from(i + 1).unwrap_or(0);
    upoly(Q, LOG2Q, hash, dom2(0, idx))
}

/// `_lnp_tbox_verify` from the hash of the statement and the commitment.
pub(crate) fn verify(
    rel: &Rel,
    store: &Store,
    st: &Statement,
    pr: &Proof,
    hash: [u8; 32],
    z: &Reduced,
) -> bool {
    // __lnp_tbox_check_z345
    if rel.nprime == 0 && pr.z4.iter().any(|p| p.iter().any(|&x| x != 0)) {
        return false;
    }
    if !rel.add_arp && pr.z5.iter().any(|p| p.iter().any(|&x| x != 0)) {
        return false;
    }
    if !z_norms_ok(rel, &z.z3, &z.z4, &z.z5) {
        return false;
    }
    let hash0 = t_hash(rel, &pr.t_b, &hash);

    // h: coefficients 0 and d/2 are zero.
    for h in &pr.h {
        if h.first() != Some(&0) || h.get(DEGREE / 2) != Some(&0) {
            return false;
        }
    }
    let hash = g_hash(rel, &pr.t_b, &hash0);
    let mut eqs = sz_eqs(rel, store, st, &hash, &hash0, &z.z3, &z.z4, &z.z5);
    bind_h(rel, &mut eqs, &z.h);
    eqs.extend(other_eqs(rel, st));
    quad_verify(rel, store, pr, z, &hash, &eqs)
}

/// σ(Ds) of some rows, NTT form, nonzero entries.
pub(crate) fn ods_of(rows: &[Vec<P>]) -> Vec<(usize, usize, Nt)> {
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, p) in row.iter().enumerate() {
            if *p != ZERO {
                out.push((r, c, Nt::new(&sigma(p))));
            }
        }
    }
    out
}

/// The proof's values modulo q that the checks read.
pub(crate) struct Reduced {
    pub(crate) h: Vec<P>,
    pub(crate) c: P,
    pub(crate) z1: Vec<P>,
    /// z1 centred (the C measures the reduced values).
    pub(crate) z1s: Vec<S>,
    pub(crate) z21: Vec<P>,
    /// z3, z4, z5 reduced and centred.
    pub(crate) z3: Vec<S>,
    pub(crate) z4: Vec<S>,
    pub(crate) z5: Vec<S>,
}

impl Reduced {
    pub(crate) fn new(pr: &Proof) -> Self {
        let modq = |v: &Vec<S>| -> Vec<P> {
            v.iter()
                .map(|p| {
                    let mut o = ZERO;
                    for (x, &y) in o.iter_mut().zip(p) {
                        *x = from_i64(y);
                    }
                    o
                })
                .collect()
        };
        let centred = |v: &Vec<S>| -> Vec<S> {
            v.iter()
                .map(|p| {
                    let mut o = [0i64; DEGREE];
                    for (x, &y) in o.iter_mut().zip(p) {
                        *x = centre(from_i64(y));
                    }
                    o
                })
                .collect()
        };
        let mut c = ZERO;
        for (x, &y) in c.iter_mut().zip(&pr.c) {
            *x = from_i64(y);
        }
        Self {
            h: pr.h.clone(),
            c,
            z1: modq(&pr.z1),
            z1s: centred(&pr.z1),
            z21: modq(&pr.z21),
            z3: centred(&pr.z3),
            z4: centred(&pr.z4),
            z5: centred(&pr.z5),
        }
    }
}

/// w1 = UseHint(hint, r) (`dcompress_use_ghint`).
pub(crate) fn use_hint(rel: &Rel, r: u64, y: i64) -> u64 {
    // r in [0, q): r0 = r mod γ in (−γ/2, γ/2], r1 = (r − r0)/γ, or 0 at
    // q − 1.
    let gamma = rel.gamma;
    let mut r0 = r % gamma;
    let mut neg_r0 = false;
    if r0 > gamma / 2 {
        r0 = gamma - r0;
        neg_r0 = true;
    }
    let r1 = if neg_r0 { r + r0 } else { r - r0 };
    let high = if r1 == Q - 1 { 0 } else { r1 / gamma };
    // (high + y) mod m, to [0, m).
    let m = i128::from(rel.m);
    let s = (i128::from(high) + i128::from(y)).rem_euclid(m);
    // In [0, m) < 2²².
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = s as u64;
    s
}

/// `lnp_quad_many_verify` and `lnp_quad_verify`.
fn quad_verify(
    rel: &Rel,
    store: &Store,
    pr: &Proof,
    z: &Reduced,
    hash: &[u8; 32],
    eqs: &[Eq],
) -> bool {
    let l = rel.qm_l;
    let n21 = rel.m2 - rel.kmsis;
    let c = z.c;
    let c_nt = Nt::new(&c);
    let z1_nt: Vec<Nt> = z.z1.iter().map(Nt::new).collect();
    let z21_nt: Vec<Nt> = z.z21.iter().map(Nt::new).collect();

    // tmp1 = A1 z1 + A2′ z21 − c 2^D tA1, and w1.
    let c_d = scale(1 << rel.d, &c);
    let c_d_nt = Nt::new(&c_d);
    let mut tmp1: Vec<P> = Vec::with_capacity(rel.kmsis);
    for (r, ta1) in pr.t_a1.iter().enumerate() {
        let mut acc = Acc::new();
        for (j, zj) in z1_nt.iter().enumerate() {
            if let Some(a) = store.a1.get(r * rel.m1 + j) {
                acc.add(a, zj);
            }
        }
        for (j, zj) in z21_nt.iter().enumerate() {
            if let Some(a) = store.a2.get(r * n21 + j) {
                acc.add(a, zj);
            }
        }
        let mut sub_acc = Acc::new();
        sub_acc.add(&c_d_nt, &Nt::new(ta1));
        tmp1.push(sub(&acc.finish(), &sub_acc.finish()));
    }
    let mut w1: Vec<P> = Vec::with_capacity(rel.kmsis);
    for (t, hint) in tmp1.iter().zip(&pr.hint) {
        let mut w = ZERO;
        for ((o, &r), &y) in w.iter_mut().zip(t).zip(hint) {
            *o = use_hint(rel, r, y);
        }
        w1.push(w);
    }

    // f = c t − bext′ z21, with t = tB[l].
    let t = pr.t_b.get(l).copied().unwrap_or(ZERO);
    let bz = |row: usize| -> P {
        let mut acc = Acc::new();
        for (j, zj) in z21_nt.iter().enumerate() {
            if let Some(b) = store.bp.get(row * n21 + j) {
                acc.add(b, zj);
            }
        }
        acc.finish()
    };
    let mut ct = Acc::new();
    ct.add(&c_nt, &Nt::new(&t));
    let f = sub(&ct.finish(), &bz(l));

    // z = (z1, σ(z1)) interleaved, then (c tB_i − B′_i z21, σ(…)).
    let mut zv: Vec<P> = Vec::with_capacity(rel.np());
    for p in &z.z1 {
        zv.push(*p);
        zv.push(sigma(p));
    }
    for i in 0..l {
        let mut acc = Acc::new();
        acc.add(&c_nt, &Nt::new(pr.t_b.get(i).unwrap_or(&ZERO)));
        let p = sub(&acc.finish(), &bz(i));
        zv.push(p);
        zv.push(sigma(&p));
    }
    let z_nt: Vec<Nt> = zv.iter().map(Nt::new).collect();

    // μ_i, and per equation zᵀR2z, r1·z, r0: v = c (c r0 + r1 z) − f + zᵀR2z
    // with R2 = Σ μ_i R2_i and so on (all linear in the equations).
    let mut lin = ZERO; // Σ μ_i (c r0_i + r1_i z)
    let mut quad = ZERO; // Σ μ_i zᵀ R2_i z
    for (i, e) in eqs.iter().enumerate() {
        let mu_nt = Nt::new(&mu(hash, i));
        // c r0 + r1 z
        let mut acc = Acc::new();
        acc.add(&c_nt, &Nt::new(&e.r0));
        for (&k, p) in &e.r1 {
            if let Some(zk) = z_nt.get(k) {
                acc.add(&Nt::new(p), zk);
            }
        }
        let li = acc.finish();
        // zᵀ R2 z: row by row
        let mut q_acc = Acc::new();
        let mut row_acc: Option<(usize, Acc)> = None;
        let flush = |row_acc: &mut Option<(usize, Acc)>, q_acc: &mut Acc| {
            if let Some((row, acc)) = row_acc.take() {
                if let Some(zr) = z_nt.get(row) {
                    q_acc.add(&Nt::new(&acc.finish()), zr);
                }
            }
        };
        for (&(row, col), p) in &e.r2 {
            if row_acc.as_ref().map(|(r, _)| *r) != Some(row) {
                flush(&mut row_acc, &mut q_acc);
                row_acc = Some((row, Acc::new()));
            }
            if let (Some((_, acc)), Some(zc)) = (row_acc.as_mut(), z_nt.get(col)) {
                acc.add(&Nt::new(p), zc);
            }
        }
        flush(&mut row_acc, &mut q_acc);
        let qi = q_acc.finish();
        let mut m_acc = Acc::new();
        m_acc.add(&mu_nt, &Nt::new(&li));
        lin = add(&lin, &m_acc.finish());
        let mut m_acc = Acc::new();
        m_acc.add(&mu_nt, &Nt::new(&qi));
        quad = add(&quad, &m_acc.finish());
    }
    let mut cv = Acc::new();
    cv.add(&c_nt, &Nt::new(&lin));
    let v = add(&sub(&cv.finish(), &f), &quad);

    // The challenge from t, v and w1.
    let mut w = Writer::new();
    w.polys(core::slice::from_ref(&t), LOG2Q);
    w.polys(core::slice::from_ref(&v), LOG2Q);
    w.polys(&w1, rel.log2m);
    let bytes = w.end();
    let cseed = shake(absorb(&[hash, &bytes]));
    if challenge(&cseed) != pr.c {
        return false;
    }

    // ‖z1‖² ≤ 2 m1 d 962 2^(2 log2 σ1) / 400.
    let bound: u128 =
        ((2 * (rel.m1 as u128) * (DEGREE as u128) * 962) << (2 * rel.log2stdev1)) / 400;
    if l2(&z.z1s) > bound {
        return false;
    }
    // ‖tmp1 − γ w1‖² ≤ Bsq, centred.
    let mut n2: u128 = 0;
    for (tp, wp) in tmp1.iter().zip(&w1) {
        for (&x, &y) in tp.iter().zip(wp) {
            let d = centre(rq(i128::from(x) - i128::from(rel.gamma) * i128::from(y)));
            n2 += u128::from(d.unsigned_abs()).pow(2);
        }
    }
    if n2 > rel.bsq {
        return false;
    }
    // ‖hint‖∞ ≤ m.
    flat_s(&pr.hint).all(|y| y.unsigned_abs() <= rel.m)
}
