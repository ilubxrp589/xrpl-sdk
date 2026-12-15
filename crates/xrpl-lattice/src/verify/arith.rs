//! Arithmetic modulo q for the verifier.
//!
//! A polynomial is 64 coefficients in [0, q). Products go through LaZer's
//! two 50-bit NTT primes (p0 = 2⁵⁰ − 1791, p1 = 2⁵⁰ − 2687, both ≡ 1 mod
//! 128): each factor enters centred, the two residues are put back together
//! exactly (CRT in `u128`) and reduced modulo q. A product of two centred
//! polynomials has coefficients below 64 (q/2)² < 2⁹⁰ in absolute value,
//! and [`Acc`] folds a sum back to q every [`FOLD`] products, so a value
//! never comes near P/2 = p0 p1 / 2 ≈ 2⁹⁹: every result is the exact value
//! modulo q, whatever the inputs.
//!
//! The C keeps some sums longer before it reduces them (its CRT step is
//! exact while a value stays below about 0.49 P); in each of its sums the
//! terms are bounded so that it does (the bound with the least room: 78
//! products of values below q, |X| < 2⁹⁸·³ < 0.31 P). Both sides then
//! compute the same value modulo q.
//!
//! The prover multiplies secrets with the same code, so nothing here
//! branches, indexes or divides on a value: the Montgomery and CRT steps
//! use masks, and the CRT's product by p0⁻¹ is a Montgomery product.

use crate::params::{DEGREE, Q};
use crate::ring;

/// A polynomial, coefficients in [0, q).
pub(crate) type P = [u64; DEGREE];

/// The zero polynomial.
pub(crate) const ZERO: P = [0; DEGREE];

/// 1/2 modulo q.
pub(crate) const INV2: u64 = Q.div_ceil(2);

/// x modulo q, for any `i128`.
#[inline]
pub(crate) fn rq(x: i128) -> u64 {
    ring::reduce(x)
}

/// x in [0, q) as its centred value, in [−(q − 1)/2, (q − 1)/2].
#[inline]
pub(crate) fn centre(x: u64) -> i64 {
    ring::centre(x)
}

/// A signed value modulo q.
#[inline]
pub(crate) fn from_i64(x: i64) -> u64 {
    rq(i128::from(x))
}

/// a · b modulo q, for a, b in [0, q).
#[inline]
pub(crate) fn mulq(a: u64, b: u64) -> u64 {
    rq(i128::from(a) * i128::from(b))
}

/// a + b.
pub(crate) fn add(a: &P, b: &P) -> P {
    ring::add(a, b)
}

/// a += b.
pub(crate) fn add_assign(a: &mut P, b: &P) {
    for (x, &y) in a.iter_mut().zip(b) {
        *x = rq(i128::from(*x) + i128::from(y));
    }
}

/// a += k b, for k in [0, q).
pub(crate) fn add_scaled(a: &mut P, k: u64, b: &P) {
    for (x, &y) in a.iter_mut().zip(b) {
        *x = rq(i128::from(*x) + i128::from(k) * i128::from(y));
    }
}

/// a − b.
pub(crate) fn sub(a: &P, b: &P) -> P {
    ring::subtract(a, b)
}

/// −a.
pub(crate) fn neg(a: &P) -> P {
    sub(&ZERO, a)
}

/// k a, for k in [0, q).
pub(crate) fn scale(k: u64, a: &P) -> P {
    let mut out = ZERO;
    for (o, &x) in out.iter_mut().zip(a) {
        *o = mulq(k, x);
    }
    out
}

/// The constant polynomial c.
pub(crate) fn constant(c: u64) -> P {
    let mut out = ZERO;
    if let Some(first) = out.first_mut() {
        *first = c;
    }
    out
}

/// σ(a): a(x⁻¹) in Z_q[x]/(x⁶⁴ + 1), x⁻¹ = −x⁶³ (`intvec_auto`): coefficient
/// 0 stays, coefficient i ≥ 1 goes to 64 − i negated.
pub(crate) fn sigma(a: &P) -> P {
    let mut out = ZERO;
    let (first, rest) = a.split_at(1);
    let (out_first, out_rest) = out.split_at_mut(1);
    out_first.copy_from_slice(first);
    for (o, &x) in out_rest.iter_mut().zip(rest.iter().rev()) {
        *o = rq(-i128::from(x));
    }
    out
}

/// x³² a (`intvec_lrot` by d/2).
pub(crate) fn rot32(a: &P) -> P {
    let mut out = ZERO;
    let (low, high) = a.split_at(DEGREE / 2);
    let (out_low, out_high) = out.split_at_mut(DEGREE / 2);
    out_high.copy_from_slice(low);
    for (o, &x) in out_low.iter_mut().zip(high) {
        *o = rq(-i128::from(x));
    }
    out
}

/// The 50-bit primes of LaZer's NTT for degree 64 (`moduli_d64`).
const P0: u64 = 1_125_899_906_840_833;
const P1: u64 = 1_125_899_906_839_937;
/// p0 p1, and p0 p1 / 2.
const PP: u128 = P0 as u128 * P1 as u128;
const PP_HALF: u128 = PP / 2;

/// a b mod p, for a, b < p < 2⁶⁴.
const fn mul_mod(a: u64, b: u64, p: u64) -> u64 {
    // Below p.
    #[allow(clippy::cast_possible_truncation)]
    let r = ((a as u128) * (b as u128) % (p as u128)) as u64;
    r
}

/// x^e mod p.
const fn pow_mod(x: u64, e: u64, p: u64) -> u64 {
    let mut base = x % p;
    let mut acc = 1;
    let mut e = e;
    while e > 0 {
        if e & 1 == 1 {
            acc = mul_mod(acc, base, p);
        }
        base = mul_mod(base, base, p);
        e >>= 1;
    }
    acc
}

/// One prime: Montgomery arithmetic with R = 2⁶⁴ and the twiddles of a
/// negacyclic NTT of length 64 (a primitive 128th root ψ, bit-reversed).
struct Prime {
    p: u64,
    /// −p⁻¹ mod 2⁶⁴.
    pinv: u64,
    /// ψ^brv6(k) R mod p.
    zetas: [u64; DEGREE],
    /// R² / 64 mod p: the inverse transform's last factor.
    f: u64,
}

impl Prime {
    /// The tables of p, computed at compile time.
    // A const loop: `get_mut` is not const.
    #[allow(clippy::indexing_slicing)]
    const fn new(p: u64) -> Self {
        // p⁻¹ mod 2⁶⁴ by Newton's iteration (p odd).
        let mut inv: u64 = p;
        let mut i = 0;
        while i < 6 {
            inv = inv.wrapping_mul(2u64.wrapping_sub(p.wrapping_mul(inv)));
            i += 1;
        }
        // 2⁶⁴ mod p.
        let r = mul_mod(1 << 32, 1 << 32, p);
        // A quadratic non-residue g gives ψ = g^((p − 1)/128), ψ⁶⁴ = −1.
        let mut g = 2;
        while pow_mod(g, (p - 1) / 2, p) != p - 1 {
            g += 1;
        }
        let psi = pow_mod(g, (p - 1) / 128, p);
        let mut zetas = [0u64; DEGREE];
        let mut k: u32 = 0;
        while k < 64 {
            let brv = (k.reverse_bits() >> 26) as u64;
            zetas[k as usize] = mul_mod(pow_mod(psi, brv, p), r, p);
            k += 1;
        }
        let n_inv = pow_mod(DEGREE as u64, p - 2, p);
        let f = mul_mod(mul_mod(r, r, p), n_inv, p);
        Self {
            p,
            pinv: inv.wrapping_neg(),
            zetas,
            f,
        }
    }

    /// t R⁻¹ mod p, for t < p 2⁶⁴.
    #[inline]
    fn redc(&self, t: u128) -> u64 {
        // The low 64 bits, on purpose.
        #[allow(clippy::cast_possible_truncation)]
        let m = (t as u64).wrapping_mul(self.pinv);
        // (t + m p) / 2⁶⁴ < 2p < 2⁶⁴.
        #[allow(clippy::cast_possible_truncation)]
        let u = ((t + u128::from(m) * u128::from(self.p)) >> 64) as u64;
        reduce_once(u, self.p)
    }

    #[inline]
    fn mul(&self, a: u64, b: u64) -> u64 {
        self.redc(u128::from(a) * u128::from(b))
    }

    #[inline]
    fn add(&self, a: u64, b: u64) -> u64 {
        reduce_once(a + b, self.p)
    }

    #[inline]
    fn sub(&self, a: u64, b: u64) -> u64 {
        // a, b < p < 2⁵⁰: the difference wraps (top bit set) exactly when
        // a < b.
        let d = a.wrapping_sub(b);
        d.wrapping_add(self.p & 0u64.wrapping_sub(d >> 63))
    }

    /// A centred value (|c| < p) in [0, p).
    #[inline]
    fn lift(&self, c: i64) -> u64 {
        // |c| < 2⁴² < p: the two's complement bits, plus p when negative.
        #[allow(clippy::cast_sign_loss)]
        let (bits, neg) = (c as u64, (c >> 63) as u64);
        bits.wrapping_add(self.p & neg)
    }

    /// The forward transform (Cooley–Tukey), in place.
    fn forward(&self, a: &mut [u64; DEGREE]) {
        let mut zetas = self.zetas.iter().skip(1);
        let mut len = DEGREE / 2;
        while len >= 1 {
            for chunk in a.chunks_exact_mut(2 * len) {
                let zeta = zetas.next().copied().unwrap_or(0);
                let (lo, hi) = chunk.split_at_mut(len);
                for (x, y) in lo.iter_mut().zip(hi.iter_mut()) {
                    let t = self.mul(zeta, *y);
                    *y = self.sub(*x, t);
                    *x = self.add(*x, t);
                }
            }
            len >>= 1;
        }
    }

    /// The inverse transform (Gentleman–Sande) and the factor R / 64, in
    /// place: the inverse of `forward` after one Montgomery product.
    fn inverse(&self, a: &mut [u64; DEGREE]) {
        let mut zetas = self.zetas.iter().rev();
        let mut len = 1;
        while len < DEGREE {
            for chunk in a.chunks_exact_mut(2 * len) {
                let zeta = self.p - zetas.next().copied().unwrap_or(0);
                let (lo, hi) = chunk.split_at_mut(len);
                for (x, y) in lo.iter_mut().zip(hi.iter_mut()) {
                    let t = *x;
                    *x = self.add(t, *y);
                    *y = self.mul(zeta, self.sub(t, *y));
                }
            }
            len <<= 1;
        }
        for x in a.iter_mut() {
            *x = self.mul(*x, self.f);
        }
    }
}

/// x − p when x ≥ p, else x, for x < 2p, p < 2⁶³, without a branch.
#[inline]
fn reduce_once(x: u64, p: u64) -> u64 {
    let d = x.wrapping_sub(p);
    // d wraps (top bit set) exactly when x < p.
    d.wrapping_add(p & 0u64.wrapping_sub(d >> 63))
}

/// The tables of p0 and p1, built at compile time.
static T0: Prime = Prime::new(P0);
static T1: Prime = Prime::new(P1);
/// p0⁻¹ mod p1.
const P0_INV: u64 = pow_mod(P0 % P1, P1 - 2, P1);
/// p0⁻¹ 2⁶⁴ mod p1: a Montgomery product with it multiplies by p0⁻¹.
const P0_INV_MONT: u64 = mul_mod(P0_INV, mul_mod(1 << 32, 1 << 32, P1), P1);

/// A polynomial in NTT form: its residues modulo p0 and p1. The prover's
/// are secrets: wiped by its `Zeroizing` holders.
#[derive(Clone, zeroize::Zeroize)]
pub(crate) struct Nt {
    a: [u64; DEGREE],
    b: [u64; DEGREE],
}

impl Nt {
    /// The zero of the NTT domain.
    pub(crate) const ZERO: Self = Self {
        a: [0; DEGREE],
        b: [0; DEGREE],
    };

    /// The transform of a, each coefficient centred first.
    pub(crate) fn new(x: &P) -> Self {
        let mut a = [0u64; DEGREE];
        let mut b = [0u64; DEGREE];
        for ((ra, rb), &c) in a.iter_mut().zip(b.iter_mut()).zip(x) {
            let c = centre(c);
            *ra = T0.lift(c);
            *rb = T1.lift(c);
        }
        T0.forward(&mut a);
        T1.forward(&mut b);
        Self { a, b }
    }

    /// self += x y (pointwise, one Montgomery factor R⁻¹ that `poly` takes
    /// back).
    #[inline]
    pub(crate) fn mul_acc(&mut self, x: &Self, y: &Self) {
        for ((s, &u), &v) in self.a.iter_mut().zip(&x.a).zip(&y.a) {
            *s = T0.add(*s, T0.mul(u, v));
        }
        for ((s, &u), &v) in self.b.iter_mut().zip(&x.b).zip(&y.b) {
            *s = T1.add(*s, T1.mul(u, v));
        }
    }

    /// The polynomial modulo q of a sum of `mul_acc` products.
    pub(crate) fn poly(&self) -> P {
        let mut a = self.a;
        let mut b = self.b;
        T0.inverse(&mut a);
        T1.inverse(&mut b);
        let mut out = ZERO;
        for ((o, &x0), &x1) in out.iter_mut().zip(&a).zip(&b) {
            // X = x0 + p0 ((x1 − x0) p0⁻¹ mod p1), in [0, p0 p1); x0 < p0
            // < 2 p1.
            let d = T1.sub(x1, reduce_once(x0, P1));
            let h = T1.mul(d, P0_INV_MONT);
            let x = u128::from(x0) + u128::from(P0) * u128::from(h);
            // Centred: in (−P/2, P/2], |X| < 2⁹⁸ by the bounds above. X and
            // P are below 2¹⁰⁰, so the casts keep every bit.
            #[allow(clippy::cast_possible_wrap)]
            let (x, pp, half) = (x as i128, PP as i128, PP_HALF as i128);
            let signed = x - (pp & ((half - x) >> 127));
            *o = rq(signed);
        }
        out
    }
}

/// How many products a sum keeps in the NTT domain before it folds back to
/// q: 128 products of centred polynomials stay below 2⁹⁷.
pub(crate) const FOLD: usize = 128;

/// A sum of products a·b modulo q.
pub(crate) struct Acc {
    nt: Nt,
    terms: usize,
    sum: P,
}

impl Acc {
    pub(crate) fn new() -> Self {
        Self {
            nt: Nt::ZERO,
            terms: 0,
            sum: ZERO,
        }
    }

    /// self += x y.
    pub(crate) fn add(&mut self, x: &Nt, y: &Nt) {
        if self.terms == FOLD {
            add_assign(&mut self.sum, &self.nt.poly());
            self.nt = Nt::ZERO;
            self.terms = 0;
        }
        self.nt.mul_acc(x, y);
        self.terms += 1;
    }

    /// The sum.
    pub(crate) fn finish(&self) -> P {
        if self.terms == 0 {
            self.sum
        } else {
            add(&self.sum, &self.nt.poly())
        }
    }
}

/// The prover sums secrets in an `Acc`: wiped on drop.
impl Drop for Acc {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.nt.zeroize();
        self.sum.zeroize();
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::cast_possible_truncation
    )]
    use super::*;

    /// a b modulo q.
    fn mul(a: &P, b: &P) -> P {
        let mut acc = Nt::ZERO;
        acc.mul_acc(&Nt::new(a), &Nt::new(b));
        acc.poly()
    }

    fn schoolbook(a: &P, b: &P) -> P {
        let mut acc = [0i128; DEGREE];
        let ac: [i64; DEGREE] = core::array::from_fn(|i| centre(a[i]));
        let bc: [i64; DEGREE] = core::array::from_fn(|i| centre(b[i]));
        ring::mul_acc(&mut acc, &ac, &bc);
        core::array::from_fn(|i| rq(acc[i]))
    }

    #[test]
    fn the_tables_hold() {
        for t in [&T0, &T1] {
            // ψ R is zetas[brv(1)] = zetas[32]; ψ⁶⁴ = −1
            let psi = mul_mod(
                t.zetas[32],
                pow_mod(mul_mod(1 << 32, 1 << 32, t.p), t.p - 2, t.p),
                t.p,
            );
            assert_eq!(pow_mod(psi, 64, t.p), t.p - 1);
            assert_eq!(t.p.wrapping_mul(t.pinv), u64::MAX);
        }
        assert_eq!(mul_mod(P0 % P1, P0_INV, P1), 1);
        assert_eq!(T1.mul(P0 % P1, P0_INV_MONT), 1);
        for t in [&T0, &T1] {
            for (a, b) in [(0, 0), (1, t.p - 1), (t.p - 1, t.p - 1), (5, 7)] {
                assert_eq!(t.add(a, b), ((a as u128 + b as u128) % t.p as u128) as u64);
                assert_eq!(
                    t.sub(a, b),
                    ((a as u128 + t.p as u128 - b as u128) % t.p as u128) as u64
                );
            }
            for c in [0i64, 1, -1, (1 << 42) - 1, -(1 << 42) + 1] {
                assert_eq!(t.lift(c), c.rem_euclid(t.p as i64) as u64);
            }
        }
    }

    #[test]
    fn ntt_products_are_schoolbook_products() {
        let mut s: u64 = 7;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 11) % Q
        };
        for round in 0..50 {
            let mut a: P = core::array::from_fn(|_| next());
            let b: P = core::array::from_fn(|_| next());
            if round == 0 {
                a = [Q - 1; DEGREE];
            }
            assert_eq!(mul(&a, &b), schoolbook(&a, &b));
            // a long sum of products folds back to q on the way
            let na = Nt::new(&a);
            let nb = Nt::new(&b);
            let mut acc = Acc::new();
            let mut want = ZERO;
            let one = schoolbook(&a, &b);
            for _ in 0..300 {
                acc.add(&na, &nb);
                add_assign(&mut want, &one);
            }
            assert_eq!(acc.finish(), want);
        }
    }

    #[test]
    fn sigma_and_rot() {
        let a: P = core::array::from_fn(|i| i as u64 + 1);
        let x: P = core::array::from_fn(|i| u64::from(i == 1));
        let xinv = sigma(&x);
        assert_eq!(mul(&x, &xinv), constant(1));
        assert_eq!(sigma(&sigma(&a)), a);
        let x32: P = core::array::from_fn(|i| u64::from(i == 32));
        assert_eq!(rot32(&a), mul(&x32, &a));
        assert_eq!(sigma(&mul(&a, &x32)), mul(&sigma(&a), &sigma(&x32)));
    }
}
