//! The prover's randomness: its byte streams, the discrete Gaussian of
//! LaZer's `grandom.c` and the rejection steps of `rejection.c`, in
//! integer fixed-point arithmetic instead of `double` and MPFR.
//!
//! **Constant time.** Nothing here branches, indexes or divides on a
//! secret. Comparisons are borrows of a subtraction, selections masks,
//! shifts by a secret amount a fixed barrel of masked shifts, and the one
//! division (by a public divisor) a fixed-length bit-serial division. Each
//! sampler and rejection step returns or loops on one bit, accept or
//! reject, and only that bit: the scheme publishes how many tries were
//! needed (the acceptance probability is the same whatever the secret, up
//! to the scheme's own negligible terms), never which values were tried.
//!
//! **Precision.** Values are fixed point with 120 fractional bits in a
//! `u128` (`Q120`). exp(−r) for r in [0, ln 2) is a Horner evaluation of
//! the Taylor series to degree 30, with coefficients ⌊2¹²⁰/n!⌋: the series'
//! tail is below 0.7³¹/31! < 2⁻¹²³, each of the 30 products truncates by
//! less than 2⁻¹²⁰, and each coefficient by less than 2⁻¹²⁰, so the result
//! is within 2⁻¹¹³ of exp(−r). A quotient by a public integer is exact to
//! 2⁻¹²⁰, ln 2 and 1/ln 2 are within 2⁻¹²⁰. Every accept/reject decision
//! compares two such values, each within 2⁻¹¹⁰ of the exact real, so it
//! agrees with the exact-real decision except when the uniform draw falls
//! in an interval of width below 2⁻¹⁰⁰: a change in the output
//! distribution far below anything the scheme's 2⁻¹²⁸-class terms (or the
//! C's MPFR at 128 bits, or its `double` Gaussian) resolve. Either verdict
//! gives a valid proof: rejection shapes what a proof reveals, not whether
//! it verifies.

use zeroize::Zeroize;

use crate::verify::xof::Rng;

use super::Error;

/// One in Q120.
pub(crate) const ONE: u128 = 1 << 120;
/// ⌊ln 2 · 2¹²⁰⌋.
const LN2: u128 = 0x00b1_7217_f7d1_cf79_abc9_e3b3_9803_f2f6;
/// ⌊2¹²⁰ / ln 2⌋.
const INV_LN2: u128 = 0x0171_5476_52b8_2fe1_777d_0ffd_a0d2_3a7d;
/// The Taylor degree of exp.
const DEG: usize = 30;
/// ⌊2¹²⁰ / n!⌋ for n = 0 ..= 30 (30! < 2¹⁰⁸).
const INV_FACT: [u128; DEG + 1] = inv_fact();

#[allow(clippy::indexing_slicing)]
const fn inv_fact() -> [u128; DEG + 1] {
    let mut out = [0u128; DEG + 1];
    let mut fact: u128 = 1;
    let mut n = 0;
    while n <= DEG {
        if n > 0 {
            fact *= n as u128;
        }
        out[n] = ONE / fact;
        n += 1;
    }
    out
}

/// The tail distribution of the half Gaussian of σ = 1.55 over the
/// non-negative integers, scaled by 2¹²⁸ (`CDF155`, `grandom.c:15-35`):
/// P(z > j) = CDF[j] / 2¹²⁸.
const CDF: [u128; 21] = [
    0x9731_fa96_ce33_beaa_95f2_8503_ccbd_a2bd,
    0x4214_fc88_358f_5c62_562d_6660_c3b9_627a,
    0x147e_977a_5722_be70_c3cb_0844_13c6_ee77,
    0x0464_0a00_62b0_29f1_f767_4972_e3a7_3e45,
    0x00a3_9452_8f41_0338_ff27_d653_80a1_4596,
    0x0010_001e_4da9_5f7f_3594_a26e_72c0_4c13,
    0x0001_0b80_b7d8_b376_c18e_52fe_afb7_88e6,
    0x0000_0b9d_275b_606f_c6c1_9755_53ef_ed8f,
    0x0000_0055_93dd_7d68_8ec1_eaed_32a0_5634,
    0x0000_0001_a14e_f431_1fbf_da53_c04c_c460,
    0x0000_0000_0541_1dc0_f7a2_8b70_dbd1_16df,
    0x0000_0000_000b_2fbf_a8f5_ea4d_dcbb_fb6d,
    0x0000_0000_0000_0fb8_fabc_64e1_00b3_9745,
    0x0000_0000_0000_000e_9561_792d_b7c6_525f,
    0x0000_0000_0000_0000_08ec_d772_5eb8_7a20,
    0x0000_0000_0000_0000_0003_9a7e_0798_ac30,
    0x0000_0000_0000_0000_0000_00f5_afb9_e664,
    0x0000_0000_0000_0000_0000_0000_2b29_083d,
    0x0000_0000_0000_0000_0000_0000_0005_0040,
    0x0000_0000_0000_0000_0000_0000_0000_0062,
    0,
];

/// 1 / (2 · 1.55²) = 200/961, in Q120.
const INV_2S2: u128 = (200u128 << 120) / 961;

/// The most tries the Gaussian sampler makes for one value. Each try
/// accepts with probability 0.795 (the same for every centre, to 2⁻⁶⁸), so
/// 128 failures in a row happen with probability 0.205¹²⁸ < 2⁻²⁹².
const GAUSS_TRIES: usize = 128;

/// All ones when a < b, else zero.
#[inline]
pub(crate) fn lt_mask(a: u128, b: u128) -> u128 {
    let (_, borrow) = a.overflowing_sub(b);
    0u128.wrapping_sub(u128::from(borrow))
}

/// x when the mask is all ones, y when it is zero.
#[inline]
fn select(mask: u128, x: u128, y: u128) -> u128 {
    (x & mask) | (y & !mask)
}

/// The 256-bit product of a and b, (high, low).
#[inline]
fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    const M: u128 = u64::MAX as u128;
    let (a1, a0) = (a >> 64, a & M);
    let (b1, b0) = (b >> 64, b & M);
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 64) + (p01 & M) + (p10 & M);
    let lo = (p00 & M) | (mid << 64);
    let hi = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    (hi, lo)
}

/// ⌊a b / 2¹²⁰⌋, for a b < 2²⁴⁸.
#[inline]
fn fmul(a: u128, b: u128) -> u128 {
    let (hi, lo) = mul_wide(a, b);
    (hi << 8) | (lo >> 120)
}

/// v >> s for a secret s in [0, 255]: s ≥ 127 gives v >> 127; a fixed
/// barrel of seven masked shifts.
#[inline]
fn shr_ct(v: u128, s: u128) -> u128 {
    let s = select(lt_mask(127, s), 127, s);
    let mut v = v;
    for j in 0..7u32 {
        let bit = (s >> j) & 1;
        v = select(0u128.wrapping_sub(bit), v >> (1u32 << j), v);
    }
    v
}

/// exp(−r) for r in [0, ln 2), Q120: Horner on the Taylor series.
#[inline]
fn exp_small(r: u128) -> u128 {
    let (last, rest) = INV_FACT.split_last().unwrap_or((&0, &[]));
    let mut acc = *last;
    for &c in rest.iter().rev() {
        // r · acc_{n+1} ≤ ln 2 · c_{n+1} < c_n: no underflow.
        acc = c.wrapping_sub(fmul(r, acc));
    }
    acc
}

/// exp(−x) for x in [0, 2¹²⁷) (that is, x < 128), Q120:
/// x = s ln 2 + r, exp(−x) = exp(−r) / 2^s.
#[inline]
pub(crate) fn exp_neg(x: u128) -> u128 {
    let (hi, _) = mul_wide(x, INV_LN2);
    // ⌊x / ln 2⌋ or one less (INV_LN2 is truncated): s < 185.
    let mut s = hi >> 112;
    // s ln 2 ≤ x: no underflow.
    let mut r = x.wrapping_sub(s * LN2);
    for _ in 0..2 {
        let ge = !lt_mask(r, LN2);
        r = r.wrapping_sub(LN2 & ge);
        s += 1 & ge;
    }
    shr_ct(exp_small(r), s)
}

/// ⌊n 2¹²⁰ / d⌋ for a secret n < 2⁷ d and a public d < 2¹²⁶: a fixed
/// bit-serial division over the 248 bits of n 2¹²⁰.
#[inline]
pub(crate) fn div_q120(n: u128, d: u128) -> u128 {
    let mut rem: u128 = 0;
    let mut quo: u128 = 0;
    for i in (0..248u32).rev() {
        let bit = if i >= 120 { (n >> (i - 120)) & 1 } else { 0 };
        rem = (rem << 1) | bit;
        let ge = !lt_mask(rem, d);
        rem = rem.wrapping_sub(d & ge);
        if i < 128 {
            quo |= (ge & 1) << i;
        }
    }
    quo
}

/// A secret i128 clamped to [0, cap], cap public and positive.
#[inline]
fn clamp(n: i128, cap: i128) -> u128 {
    let n = n & !(n >> 127);
    let over = (cap - n) >> 127;
    // In [0, cap].
    #[allow(clippy::cast_sign_loss)]
    let r = ((n & !over) | (cap & over)) as u128;
    r
}

/// |n| for a secret n, |n| < 2¹²⁷.
#[inline]
fn abs(n: i128) -> i128 {
    let m = n >> 127;
    (n ^ m) - m
}

/// A stream of the prover's random bytes: AES-256-CTR (LaZer's `rng.c`)
/// under a seed derived from the coins, one stream per purpose. The
/// buffered bytes are wiped on drop. (The `aes` crate's key schedule is
/// not: its `zeroize` feature would change the SDK's lock.)
pub(crate) struct Stream {
    rng: Rng,
    buf: [u8; 512],
    pos: usize,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.buf.zeroize();
    }
}

impl Stream {
    pub(crate) fn new(seed: &[u8; 32], dom: u64) -> Self {
        Self {
            rng: Rng::new(seed, dom),
            buf: [0; 512],
            pos: 512,
        }
    }

    fn fill(&mut self, out: &mut [u8]) {
        for o in out.iter_mut() {
            if self.pos >= self.buf.len() {
                self.rng.fill(&mut self.buf);
                self.pos = 0;
            }
            *o = self.buf.get(self.pos).copied().unwrap_or(0);
            self.pos += 1;
        }
    }

    pub(crate) fn u128(&mut self) -> u128 {
        let mut b = [0u8; 16];
        self.fill(&mut b);
        let v = u128::from_le_bytes(b);
        b.zeroize();
        v
    }

    pub(crate) fn u64(&mut self) -> u64 {
        let mut b = [0u8; 8];
        self.fill(&mut b);
        let v = u64::from_le_bytes(b);
        b.zeroize();
        v
    }

    pub(crate) fn byte(&mut self) -> u8 {
        let mut b = [0u8; 1];
        self.fill(&mut b);
        b[0]
    }

    /// A value in {−1, 0, 1}, ⌊3x / 2⁶⁴⌋ − 1 (bias below 2⁻⁶³).
    pub(crate) fn ternary(&mut self) -> i64 {
        let x = u128::from(self.u64());
        // (3x) >> 64 is 0, 1 or 2.
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let t = ((x * 3) >> 64) as i64;
        t - 1
    }

    /// A value in [0, q), ⌊x q / 2¹²⁸⌋ for a uniform 128-bit x (bias below
    /// 2⁻⁸⁴).
    pub(crate) fn mod_q(&mut self) -> u64 {
        let (hi, _) = mul_wide(self.u128(), u128::from(crate::params::Q));
        // Below q < 2⁴⁴.
        #[allow(clippy::cast_possible_truncation)]
        let v = hi as u64;
        v
    }

    /// A sign in {1, −1}, from a fresh bit.
    pub(crate) fn sign(&mut self) -> i64 {
        1 - 2 * i64::from(self.byte() & 1)
    }

    /// A uniform value in [0, 1), Q120.
    fn unit(&mut self) -> u128 {
        self.u128() >> 8
    }

    /// One value of the discrete Gaussian of σ = 1.55 · 2^l over the
    /// integers (`_grandom_sample_i32` with `gaussian155`): x = k 2^l − u
    /// for u uniform in [0, 2^l) and k from the Gaussian of σ = 1.55
    /// centred at u / 2^l, drawn as the C draws it (a half Gaussian from
    /// CDF155, a bit b, k = b ? z + 1 : −z, kept with probability
    /// exp(−((k − c)² − z²) / (2 · 1.55²))), in integers. 1 ≤ l ≤ 23.
    pub(crate) fn gauss(&mut self, l: u32) -> Result<i64, Error> {
        // Below 2²³.
        #[allow(clippy::cast_possible_wrap)]
        let low = (self.u64() & ((1u64 << l) - 1)) as i64;
        for _ in 0..GAUSS_TRIES {
            let r = self.u128();
            // z = #{j : r < CDF[j]}, in [0, 20], over the whole table.
            let z = CDF.iter().fold(0i64, |a, &c| {
                // (lt_mask & 1) is 1 when r < c.
                #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                let lt = (lt_mask(r, c) & 1) as i64;
                a + lt
            });
            let b = i64::from(self.byte() & 1);
            let k = ((-b) & (2 * z)) - z + b;
            let a = (k << l) - low;
            let kb = (k - b) << l;
            // (k − c)² − (k − b)² ≥ 0, times 2^(2l): below 2⁵⁹.
            let n = i128::from(a) * i128::from(a) - i128::from(kb) * i128::from(kb);
            #[allow(clippy::cast_sign_loss)]
            let (hi, lo) = mul_wide(n as u128, INV_2S2);
            let sh = 2 * l;
            // x = n / (2 · 1.55² · 2^(2l)) < 93, Q120.
            let x = (lo >> sh) | (hi << (128 - sh));
            let p = exp_neg(x);
            let t = self.unit();
            if lt_mask(t, p) != 0 {
                return Ok(a);
            }
        }
        Err(Error::Rounds)
    }
}

/// The scaled repetition rate and variance of one rejection step.
#[derive(Clone, Copy)]
pub(crate) struct Rej {
    /// M e⁻⁵, Q120 (M = scM / 2¹²⁸ < 64).
    me: u128,
    /// 2σ².
    d2: u128,
}

impl Rej {
    /// From the C's scM (round(M 2¹²⁸), three limbs) and σ².
    pub(crate) fn new(sc_m: [u64; 3], sigma2: u64) -> Self {
        let [l0, l1, l2] = sc_m;
        let m = (u128::from(l2) << 120) | (u128::from(l1) << 56) | (u128::from(l0) >> 8);
        let e5 = exp_neg(5 * ONE);
        Self {
            me: fmul(m, e5),
            d2: 2 * u128::from(sigma2),
        }
    }

    /// The divisor as an i128 (below 2⁵⁰).
    fn d2i(&self) -> i128 {
        // 2σ² < 2⁵⁰.
        #[allow(clippy::cast_possible_wrap)]
        let d = self.d2 as i128;
        d
    }

    /// `rej_standard`: accept z = y + v when u M ≤ exp((‖v‖² − 2⟨z, v⟩) /
    /// 2σ²), as u M e⁻⁵ ≤ exp(−(5 − x)), the exponent clamped to
    /// [0, 120] (outside it the verdict is the same).
    pub(crate) fn standard(&self, s: &mut Stream, zv: i128, vv: i128) -> bool {
        let u = s.unit();
        let d = self.d2i();
        let n = clamp(5 * d + 2 * zv - vv, 120 * d);
        let rhs = exp_neg(div_q120(n, self.d2));
        let lhs = fmul(u, self.me);
        lt_mask(rhs, lhs) == 0
    }

    /// LNP22's Rej1: refuse when ⟨z, v⟩ < 0, else `standard`. The output
    /// reveals the sign of ⟨z, v⟩ and nothing else.
    pub(crate) fn one_sided(&self, s: &mut Stream, zv: i128, vv: i128) -> bool {
        let std = self.standard(s, zv, vv);
        let nonneg = (zv >> 127) == 0;
        std & nonneg
    }

    /// `rej_bimodal`: accept z = y + βv when
    /// u M exp(−‖v‖²/2σ²) cosh(⟨z, v⟩/σ²) ≤ 1, as
    /// u (M/2) e⁻⁵ (1 + exp(−2|t|)) ≤ exp(−(|t| − ‖v‖²/2σ² + 5)),
    /// t = ⟨z, v⟩/σ², the exponents clamped to [0, 120].
    pub(crate) fn bimodal(&self, s: &mut Stream, zv: i128, vv: i128) -> bool {
        let u = s.unit();
        let d = self.d2i();
        let a = abs(zv);
        let n = clamp(2 * a - vv + 5 * d, 120 * d);
        let rhs = exp_neg(div_q120(n, self.d2));
        let t2 = clamp(4 * a, 120 * d);
        let e2t = exp_neg(div_q120(t2, self.d2));
        let lhs = fmul(fmul(u, self.me), (ONE + e2t) >> 1);
        lt_mask(rhs, lhs) == 0
    }
}

/// ⟨z, v⟩ and ‖v‖², exact, in fixed loops.
pub(crate) fn dots(z: &[i64], v: &[i64]) -> (i128, i128) {
    let mut zv: i128 = 0;
    let mut vv: i128 = 0;
    for (&a, &b) in z.iter().zip(v) {
        zv += i128::from(a) * i128::from(b);
        vv += i128::from(b) * i128::from(b);
    }
    (zv, vv)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    use super::*;

    fn to_f(x: u128) -> f64 {
        x as f64 / ONE as f64
    }

    #[test]
    fn exp_is_exp() {
        for i in 0..2000u32 {
            let x = f64::from(i) * 0.05;
            let q = (x * ONE as f64) as u128;
            let got = to_f(exp_neg(q));
            let want = (-to_f(q)).exp();
            assert!(
                (got - want).abs() <= want * 1e-14 + 1e-30,
                "{x}: {got} {want}"
            );
        }
        assert_eq!(exp_neg(0), ONE);
        // exactly at multiples of ln 2
        for s in 0..120u128 {
            let got = exp_neg(s * LN2);
            let want = ONE >> s;
            assert!(got.abs_diff(want) <= 64, "{s}");
        }
    }

    #[test]
    fn division_is_exact() {
        for (n, d) in [
            (0u128, 7u128),
            (1, 1),
            (5, 3),
            (120 * 81_000, 81_000),
            (12345, 678_910_111),
        ] {
            let want = (n << 64) / d; // compare the top bits
            let got = div_q120(n, d) >> 56;
            assert!(want.abs_diff(got) <= 1, "{n}/{d}");
        }
        let d: u128 = 2 * 169_060_907_886_838;
        let n = 120 * d;
        assert_eq!(div_q120(n, d), 120 * ONE);
    }

    #[test]
    fn shifts_and_masks() {
        for s in [0u128, 1, 5, 64, 100, 126, 127, 128, 200, 255] {
            let v = 0x0123_4567_89ab_cdef_0123_4567_89ab_cdefu128;
            assert_eq!(shr_ct(v, s), v >> s.min(127));
        }
        assert_eq!(clamp(-5, 10), 0);
        assert_eq!(clamp(15, 10), 10);
        assert_eq!(clamp(7, 10), 7);
        assert_eq!(abs(-9), 9);
        assert_eq!(lt_mask(1, 2), u128::MAX);
        assert_eq!(lt_mask(2, 2), 0);
    }

    #[test]
    fn the_gaussian_has_its_variance() {
        for l in [3u32, 12, 15] {
            let mut s = Stream::new(&[l as u8; 32], 9);
            let n = 40_000;
            let mut sum = 0f64;
            let mut sq = 0f64;
            for _ in 0..n {
                let x = s.gauss(l).unwrap() as f64;
                sum += x;
                sq += x * x;
            }
            let sigma = 1.55 * f64::from(1u32 << l);
            let mean = sum / f64::from(n);
            let var = sq / f64::from(n) - mean * mean;
            assert!(mean.abs() < 0.03 * sigma, "{l}: mean {mean}");
            assert!((var / (sigma * sigma) - 1.0).abs() < 0.03, "{l}: var {var}");
        }
    }

    #[test]
    fn rejection_accepts_about_one_in_m() {
        // v = 0: accept with probability 1/M for standard and bimodal.
        let sc_m = [9_578_942_225_184_763_211u64, 17_083_641_274_772_167_011, 2]; // M ≈ 2.926
        let rej = Rej::new(sc_m, 40_307_261);
        let mut s = Stream::new(&[3; 32], 1);
        let n = 20_000;
        let a = (0..n).filter(|_| rej.standard(&mut s, 0, 0)).count();
        let b = (0..n).filter(|_| rej.bimodal(&mut s, 0, 0)).count();
        for got in [a, b] {
            let rate = got as f64 / f64::from(n);
            assert!((rate - 1.0 / 2.926_106).abs() < 0.015, "{rate}");
        }
        // a large ⟨z, v⟩ makes the bimodal step refuse; a negative one the
        // one-sided step.
        assert!((0..100).all(|_| !rej.bimodal(&mut s, 1 << 40, 1 << 20)));
        assert!((0..100).all(|_| !rej.one_sided(&mut s, -1, 0)));
    }
}
