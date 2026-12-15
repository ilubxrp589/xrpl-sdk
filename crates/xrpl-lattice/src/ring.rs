//! Arithmetic in R_q = Z_q\[x\]/(x⁶⁴ + 1) without branches, table lookups
//! or divisions that depend on the values: every function here runs in time
//! that depends only on the sizes, so the code that touches secrets (a key's
//! s and e, an encryption's randomness, a decrypted message) can use them.
//!
//! The reduction uses q's special form: q = 2⁴³ + 725, so 2⁴³ ≡ −725 (mod q)
//! and x = 2⁴³ hi + lo ≡ lo − 725 hi. A fixed number of such folds brings any
//! `i128` into [−725, q), and one masked addition of q into [0, q).

use crate::params::{DEGREE, DELTA, MAX_ADDS, MESSAGE_MODULUS, Q};

/// q as an `i128`.
const Q_I128: i128 = Q as i128;

/// 2⁴³ − 1.
const LOW_MASK: i128 = (1 << 43) - 1;

/// x mod q, in [0, q), for any `x` with |x| < 2¹²⁶, in constant time.
///
/// Each fold maps |x| < 2^k to |x| < 2^(k − 33) + 2⁴³ (725 < 2¹⁰), so four
/// folds take 2¹²⁶ to below 2⁴³ + 2²⁷, and the fifth (kept for margin) to
/// [−725, 2⁴³ + 725) = [−725, q).
#[inline]
pub(crate) fn reduce(x: i128) -> u64 {
    let mut y = x;
    for _ in 0..5 {
        y = (y & LOW_MASK) - 725 * (y >> 43);
    }
    // y is in [−725, q): add q when it is negative (y >> 127 is all ones).
    y += Q_I128 & (y >> 127);
    // In [0, q) < 2⁴⁴: the cast keeps every bit.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let r = y as u64;
    r
}

/// x in [0, q) to its centred value in (−q/2, q/2], in constant time
/// (`lether_centre`).
#[inline]
pub(crate) fn centre(x: u64) -> i64 {
    // x < q < 2⁴⁴, so the casts keep every bit.
    #[allow(clippy::cast_possible_wrap)]
    let x = x as i64;
    #[allow(clippy::cast_possible_wrap)]
    const Q_I64: i64 = Q as i64;
    #[allow(clippy::cast_possible_wrap)]
    const HALF_Q: i64 = (Q / 2) as i64;
    // x > q/2 (as lether_centre's `x > q / 2`) ⟺ q/2 − x < 0.
    let above = (HALF_Q - x) >> 63;
    x - (Q_I64 & above)
}

/// acc += a · b in Z\[x\]/(x⁶⁴ + 1) (`mul_acc`, the schoolbook negacyclic
/// product of `xrpld/lether-common.c`). The loops and indices depend only on
/// the degree.
#[inline]
pub(crate) fn mul_acc(acc: &mut [i128; DEGREE], a: &[i64; DEGREE], b: &[i64; DEGREE]) {
    for (i, &ai) in a.iter().enumerate() {
        let ai = i128::from(ai);
        // x^i b: b_j lands on i + j, and b_j for i + j ≥ 64 wraps negated.
        let (b_low, b_high) = b.split_at(DEGREE - i);
        let (acc_low, acc_high) = acc.split_at_mut(i);
        for (x, &bj) in acc_high.iter_mut().zip(b_low) {
            *x += ai * i128::from(bj);
        }
        for (x, &bj) in acc_low.iter_mut().zip(b_high) {
            *x -= ai * i128::from(bj);
        }
    }
}

/// [a ≥ b] as 0 or 1, in constant time, for |a|, |b| < 2⁶².
#[inline]
fn at_least(a: i64, b: i64) -> i64 {
    1 + ((a - b) >> 63)
}

/// The message coefficient of a centred decryption value `raw`:
/// round(raw / Δ) (halves away from zero, as `roundDiv`) modulo 2t + 2, in
/// [0, 47], in constant time.
///
/// |raw| ≤ (q − 1)/2 < 48 Δ / 2, so round(raw / Δ) is in [−24, 24] and is
/// the number of k in 1..=24 with 2 raw ≥ (2k − 1) Δ, less the number with
/// −2 raw ≥ (2k − 1) Δ.
#[inline]
pub(crate) fn round_message(raw: i64) -> u8 {
    #[allow(clippy::cast_possible_wrap)]
    const D: i64 = DELTA as i64;
    let twice = 2 * raw;
    let mut m: i64 = 0;
    let mut k: i64 = 1;
    while k <= i64::from(MAX_ADDS) + 1 {
        let bound = (2 * k - 1) * D;
        m += at_least(twice, bound) - at_least(-twice, bound);
        k += 1;
    }
    m += i64::from(MESSAGE_MODULUS) & (m >> 63);
    // In [0, 47].
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = m as u8;
    byte
}

/// a + b modulo q, coefficient by coefficient.
pub(crate) fn add(a: &[u64; DEGREE], b: &[u64; DEGREE]) -> [u64; DEGREE] {
    let mut out = [0; DEGREE];
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        *o = reduce(i128::from(x) + i128::from(y));
    }
    out
}

/// a − b modulo q, coefficient by coefficient.
pub(crate) fn subtract(a: &[u64; DEGREE], b: &[u64; DEGREE]) -> [u64; DEGREE] {
    let mut out = [0; DEGREE];
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        *o = reduce(i128::from(x) - i128::from(y));
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::indexing_slicing, clippy::cast_possible_truncation)]

    use super::*;

    /// A small deterministic generator for the property checks (splitmix64).
    struct Mix(u64);

    impl Mix {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
    }

    #[test]
    fn reduce_is_rem_euclid_at_the_edges() {
        let q = Q_I128;
        let edges = [
            0,
            1,
            -1,
            724,
            725,
            -725,
            -726,
            q - 1,
            q,
            q + 1,
            -q,
            -q + 1,
            -q - 1,
            (1 << 43) - 1,
            1 << 43,
            -(1 << 43),
            (1 << 44) - 1,
            i128::from(i64::MAX),
            i128::from(i64::MIN),
            (1 << 125) - 1,
            -(1 << 125),
            q * q,
            -q * q,
            q * (1 << 60) + 12_345,
        ];
        for x in edges {
            assert_eq!(i128::from(reduce(x)), x.rem_euclid(q), "x = {x}");
        }
    }

    #[test]
    fn reduce_is_rem_euclid_at_random() {
        let mut g = Mix(42);
        for shift in [0u32, 20, 40, 60, 64, 80, 100, 120] {
            for _ in 0..2_000 {
                let hi = i128::from(g.next() as i64);
                let lo = i128::from(g.next());
                let x = ((hi << 64) | lo) >> (shift + 2);
                assert_eq!(i128::from(reduce(x)), x.rem_euclid(Q_I128), "x = {x}");
            }
        }
    }

    #[test]
    fn centre_is_lether_centre() {
        let q = Q as i64;
        for x in [0, 1, Q / 2 - 1, Q / 2, Q / 2 + 1, Q - 1] {
            let want = if x > Q / 2 { x as i64 - q } else { x as i64 };
            assert_eq!(centre(x), want, "x = {x}");
        }
        let mut g = Mix(7);
        for _ in 0..10_000 {
            let x = g.next() % Q;
            let want = if x > Q / 2 { x as i64 - q } else { x as i64 };
            assert_eq!(centre(x), want);
        }
    }

    /// X's `roundDiv` (halves away from zero) and `% 48` into [0, 47].
    fn reference_round(raw: i64) -> u8 {
        let d = DELTA as i64;
        let r = if raw >= 0 {
            (2 * raw + d) / (2 * d)
        } else {
            -((-2 * raw + d) / (2 * d))
        };
        r.rem_euclid(48) as u8
    }

    #[test]
    fn round_message_is_round_div_modulo_48() {
        let d = DELTA as i64;
        let half_q = (Q / 2) as i64;
        let mut cases = alloc::vec![0, 1, -1, half_q, -half_q, half_q - 1, -half_q + 1];
        for k in -24i64..=24 {
            for off in [-2, -1, 0, 1, 2] {
                let tie = (2 * k - 1) * d / 2 + off;
                if tie.abs() <= half_q {
                    cases.push(tie);
                }
                let centre_k = k * d + off;
                if centre_k.abs() <= half_q {
                    cases.push(centre_k);
                }
            }
        }
        let mut g = Mix(9);
        for _ in 0..20_000 {
            cases.push(centre(g.next() % Q));
        }
        for raw in cases {
            assert_eq!(round_message(raw), reference_round(raw), "raw = {raw}");
        }
    }

    #[test]
    fn mul_acc_is_negacyclic() {
        // x · x⁶³ = x⁶⁴ = −1.
        let mut a = [0i64; DEGREE];
        let mut b = [0i64; DEGREE];
        a[1] = 1;
        b[63] = 1;
        let mut acc = [0i128; DEGREE];
        mul_acc(&mut acc, &a, &b);
        let mut want = [0i128; DEGREE];
        want[0] = -1;
        assert_eq!(acc, want);
        // Against the textbook double loop, at random.
        let mut g = Mix(3);
        for _ in 0..20 {
            let a: [i64; DEGREE] = core::array::from_fn(|_| centre(g.next() % Q));
            let b: [i64; DEGREE] = core::array::from_fn(|_| (g.next() % 3) as i64 - 1);
            let mut acc = [0i128; DEGREE];
            mul_acc(&mut acc, &a, &b);
            let mut want = [0i128; DEGREE];
            for i in 0..DEGREE {
                for j in 0..DEGREE {
                    let p = i128::from(a[i]) * i128::from(b[j]);
                    if i + j < DEGREE {
                        want[i + j] += p;
                    } else {
                        want[i + j - DEGREE] -= p;
                    }
                }
            }
            assert_eq!(acc, want);
        }
    }
}
