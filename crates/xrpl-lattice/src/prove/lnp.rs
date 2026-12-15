//! LaZer's `lnp-tbox` prover as Lether's relations use it: the commitment
//! (`abdlop_commit`), the approximate range proofs and the binary proof's
//! masks (`__lnp_tbox_compute_z345`), the garbage terms and h
//! (`_lnp_tbox_prove`), and the quadratic proof with its hint
//! (`lnp_quad_many_prove`, `lnp_quad_prove`): LE's `src/lin-proofs.c` and
//! `src/lnp-quad.c` at `e873392`.
//!
//! The transcript, the equations and the encodings are the verifier's own
//! (`verify::tbox`), so a proof made here is checked against the same code
//! that checks the C's. The randomness and the rejection steps are this
//! crate's (`sample`): one seed per proof, a fresh sign every round, nothing
//! kept between proofs, each loop bounded, and each rejection step as the
//! papers define it (`UPSTREAM.md`).

use alloc::vec;
use alloc::vec::Vec;

use sha3::digest::{ExtendableOutput, Update, XofReader};
use sha3::Shake256;
use zeroize::Zeroizing;

use crate::params::DEGREE;
use crate::verify::arith::{add, centre, from_i64, neg, rq, sigma, Acc, Nt, P, ZERO};
use crate::verify::codec::{Proof, S};
use crate::verify::rel::{Rel, Relation, LAMBDA, LOG2Q, NY};
use crate::verify::store::Store;
use crate::verify::tbox::{self, Eq, Statement};
use crate::verify::xof::{absorb, brandom, challenge, shake, Writer};
use crate::verify::{commitment_hash, statement_hash};

use super::sample::{dots, lt_mask, Rej, Stream};
use super::{Error, Rounds, Witness};

/// The most rounds each rejection loop makes before it gives up with
/// [`Error::Rounds`]. The slowest loop is ConvertBack's quadratic proof:
/// its rejection steps pass a round with probability 1/(M1 · 2 M2) =
/// 1/(3.86 · 2 · 2.67) = 1/20.6, and the norm check about 96% of those
/// (21.4 rounds on average over 2,000 proofs, at most 155); every other
/// loop and relation passes more often. With 1/24 as a floor, an honest
/// prove needs more than 4,096 rounds with probability below
/// (23/24)^4096 < 2⁻²⁵⁰.
pub(crate) const MAX_ROUNDS: u32 = 4096;

/// The domain of the prover's seed.
const SEED_DOMAIN: &[u8] = b"halcyon-xrpl-lattice prove v1";

/// The prover's streams, one per purpose (the high 32 bits of the AES-CTR
/// domain).
const DOM_S2: u64 = 1 << 32;
const DOM_Y345: u64 = 2 << 32;
const DOM_SIGN: u64 = 3 << 32;
const DOM_REJ345: u64 = 4 << 32;
const DOM_G: u64 = 5 << 32;
const DOM_Y12: u64 = 6 << 32;
const DOM_REJ12: u64 = 7 << 32;

/// The coefficients the binary and range proofs see: 256 = λ · d/... rows.
const ROWS: usize = 256;

/// scM1 … scM5 (round(M 2¹²⁸), three limbs) and σ1² … σ5² of a relation
/// (its `params.h`: `_paramsTP_scM*`, `_paramsTP_stdev*sq`).
struct RejParams {
    sc_m: [[u64; 3]; 5],
    sigma2: [u64; 5],
}

fn rej_params(relation: Relation) -> RejParams {
    const SEND_M2: [u64; 3] = [9_578_942_225_184_763_211, 17_083_641_274_772_167_011, 2];
    const SEND_M4: [u64; 3] = [8_598_998_983_838_851_424, 428_384_885_441_460_420, 1];
    const SEND_S2: [u64; 5] = [
        169_060_907_886_838,
        40_307_261,
        40_307_261,
        2_579_664_732,
        2_641_576_685_732,
    ];
    const DEC_M2: [u64; 3] = [14_122_598_965_936_230_364, 12_272_279_291_762_237_568, 2];
    const DEC_M4: [u64; 3] = [2_470_121_948_694_014_791, 500_194_514_575_477_558, 1];
    const M5_3: [u64; 3] = [18_162_140_612_673_335_596, 18_294_844_486_049_138_159, 2];
    const DEC_S2: [u64; 5] = [42_265_226_971_709, 40_307_261, 40_307_261, 10_076_815, 154];
    match relation {
        Relation::Send => RejParams {
            sc_m: [
                [12_536_509_410_876_128_666, 1_866_551_993_671_180_036, 2],
                SEND_M2,
                [1_537_096_702_194_598_488, 368_853_808_792_392_336, 1],
                SEND_M4,
                [5_962_711_684_941_905_544, 5_259_919_097_450_293_678, 2],
            ],
            sigma2: SEND_S2,
        },
        Relation::Refresh => RejParams {
            sc_m: [
                [14_462_892_892_925_547_763, 1_509_550_503_434_990_576, 2],
                SEND_M2,
                [14_881_344_459_187_252_118, 363_820_465_932_520_394, 1],
                SEND_M4,
                [9_749_793_350_110_395_902, 8_187_268_450_129_370_617, 1],
            ],
            sigma2: SEND_S2,
        },
        Relation::ConvertBack => RejParams {
            sc_m: [
                [5_011_431_828_853_206_091, 15_893_154_027_938_702_703, 3],
                DEC_M2,
                [14_881_344_459_187_252_118, 363_820_465_932_520_394, 1],
                DEC_M4,
                M5_3,
            ],
            sigma2: DEC_S2,
        },
        Relation::Clawback => RejParams {
            sc_m: [
                [8_324_522_859_585_046_683, 7_213_321_640_031_711_351, 3],
                DEC_M2,
                [5_201_223_204_265_401_522, 328_624_746_763_991_090, 1],
                DEC_M4,
                M5_3,
            ],
            sigma2: DEC_S2,
        },
        Relation::Register => RejParams {
            sc_m: [
                [12_870_886_740_518_430_495, 12_260_378_079_966_810_821, 2],
                [10_189_608_724_252_333_762, 8_592_086_691_763_836_887, 2],
                [13_320_901_412_007_294_323, 263_435_887_865_677_380, 1],
                [5_236_505_817_302_286_502, 428_657_373_468_700_799, 1],
                M5_3,
            ],
            sigma2: [
                42_265_226_971_709,
                40_307_261,
                40_307_261,
                2_579_664_732,
                154,
            ],
        },
    }
}

fn tag(relation: Relation) -> u8 {
    match relation {
        Relation::Send => 1,
        Relation::Refresh => 2,
        Relation::ConvertBack => 3,
        Relation::Clawback => 4,
        Relation::Register => 5,
    }
}

/// The prover's seed: SHAKE256 of the domain, the relation, the caller's
/// coins, the statement's transcript hash and the witness. Coins used twice
/// for one statement give the same proof; for two statements, unrelated
/// masks; and weak coins still leave the masks as secret as the witness.
fn seed(relation: Relation, coins: &[u8; 32], hash: &[u8; 32], w: &Witness) -> Zeroizing<[u8; 32]> {
    let mut xof = Shake256::default();
    xof.update(SEED_DOMAIN);
    xof.update(&[tag(relation)]);
    xof.update(coins);
    xof.update(hash);
    let mut bytes = Zeroizing::new([0u8; 8]);
    for &c in w.cols.iter().flatten() {
        *bytes = c.to_le_bytes();
        xof.update(bytes.as_ref());
    }
    let mut out = Zeroizing::new([0u8; 32]);
    xof.finalize_xof().read(out.as_mut());
    out
}

/// A small signed polynomial modulo q.
fn to_p(s: &S) -> P {
    let mut out = ZERO;
    for (o, &c) in out.iter_mut().zip(s) {
        *o = from_i64(c);
    }
    out
}

/// A polynomial modulo q, centred.
fn centred(p: &P) -> S {
    let mut out = [0i64; DEGREE];
    for (o, &c) in out.iter_mut().zip(p) {
        *o = centre(c);
    }
    out
}

/// x ⊙ y in NTT form, back to a polynomial: the product modulo q.
fn mul(x: &Nt, y: &Nt) -> P {
    let mut acc = Acc::new();
    acc.add(x, y);
    acc.finish()
}

/// Row `row` of a row-major matrix (NTT form, `ncols` columns) times x.
fn mat_row(m: &[Nt], row: usize, ncols: usize, x: &[Nt]) -> P {
    let mut acc = Acc::new();
    for (j, xj) in x.iter().enumerate() {
        if let Some(a) = m.get(row * ncols + j) {
            acc.add(a, xj);
        }
    }
    acc.finish()
}

/// `n` polynomials from a flat list of coefficients.
fn polys_of(flat: &[i64], n: usize) -> Vec<S> {
    (0..n)
        .map(|k| {
            let mut p = [0i64; DEGREE];
            if let Some(src) = flat.get(k * DEGREE..(k + 1) * DEGREE) {
                p.copy_from_slice(src);
            }
            p
        })
        .collect()
}

fn l2(flat: &[i64]) -> u128 {
    flat.iter()
        .map(|&x| u128::from(x.unsigned_abs()).pow(2))
        .sum()
}

/// `n` values of the Gaussian of σ = 1.55 · 2^l.
fn gauss(s: &mut Stream, l: usize, n: usize) -> Result<Zeroizing<Vec<i64>>, Error> {
    let l = u32::try_from(l).map_err(|_| Error::Internal)?;
    let mut out = Zeroizing::new(Vec::with_capacity(n));
    for _ in 0..n {
        out.push(s.gauss(l)?);
    }
    Ok(out)
}

/// R x for the 256 rows R_i of ±1/0 of `brandom(x.len(), seed, rdom + i)`
/// (`__expand_R_i`, `__expand_Rprime_i`): R is public, x secret; a product
/// by a public −1, 0 or 1 in a fixed loop.
fn r_times(seed: &[u8; 32], rdom: u64, x: &[i64]) -> Zeroizing<Vec<i64>> {
    let mut out = Zeroizing::new(Vec::with_capacity(ROWS));
    for i in 0..ROWS as u64 {
        let row = brandom(x.len(), seed, rdom + i);
        let mut acc: i64 = 0;
        for (&r, &v) in row.iter().zip(x) {
            acc += i64::from(r) * v;
        }
        out.push(acc);
    }
    out
}

/// Barrett constants for one public divisor below 2³⁰ of values below 2⁴⁴.
struct Div {
    d: u64,
    mu: u128,
}

impl Div {
    fn new(d: u64) -> Self {
        Self {
            d,
            mu: (1u128 << 88) / u128::from(d),
        }
    }

    /// (⌊x / d⌋, x mod d) for x < 2⁴⁴, in constant time.
    fn divmod(&self, x: u64) -> (u64, u64) {
        // ⌊x mu / 2⁸⁸⌋ is ⌊x/d⌋ or one less; below 2²⁴.
        #[allow(clippy::cast_possible_truncation)]
        let mut q = ((u128::from(x) * self.mu) >> 88) as u64;
        let mut r = x - q * self.d;
        // r < 2d: one masked correction (the mask's low half).
        #[allow(clippy::cast_possible_truncation)]
        let ge = !(lt_mask(u128::from(r), u128::from(self.d)) as u64);
        r -= self.d & ge;
        q += 1 & ge;
        (q, r)
    }
}

/// `dcompress_decompose` of r in [0, q), in constant time: r = γ w1 + w0
/// with w0 in (−γ/2, γ/2], and w1 = 0, w0 − 1 at the top (r − w0 = q − 1),
/// as the C and the verifier's `use_hint` split it.
fn decompose(gamma: &Div, r: u64) -> (u64, i64) {
    let (_, r0) = gamma.divmod(r);
    let g = gamma.d;
    // r0 > γ/2 ⟺ γ/2 − r0 < 0.
    let above = 0u64.wrapping_sub(((g / 2).wrapping_sub(r0)) >> 63);
    // r0 and γ are below 2³⁰.
    #[allow(clippy::cast_possible_wrap)]
    let low = r0 as i64 - (g & above) as i64;
    // r − low is a multiple of γ in [0, q].
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let r1 = (i128::from(r) - i128::from(low)) as u64;
    let (high, _) = gamma.divmod(r1);
    let top = r1 ^ (crate::params::Q - 1);
    // all ones when r1 = q − 1.
    let is_top = 0u64.wrapping_sub(((top | top.wrapping_neg()) >> 63) ^ 1);
    #[allow(clippy::cast_possible_wrap)]
    let low = low - (1 & is_top) as i64;
    (high & !is_top, low)
}

/// `dcompress_power2round` of r in [0, q): r = 2^D hi + lo, lo in
/// (−2^(D−1), 2^(D−1)], in constant time.
fn power2round(r: u64, d: usize) -> (u64, i64) {
    let mask = (1u64 << d) - 1;
    let lo = r & mask;
    let above = 0u64.wrapping_sub(((1u64 << (d - 1)).wrapping_sub(lo)) >> 63);
    // Below 2^d.
    #[allow(clippy::cast_possible_wrap)]
    let lo = lo as i64 - ((1i64 << d) & above as i64);
    // r − lo is in [0, q + 2^(D−1)).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let hi = ((i128::from(r) - i128::from(lo)) as u64) >> d;
    (hi, lo)
}

/// Everything the C's prover computes up to the quadratic proof, then the
/// quadratic proof: the proof of `w` for the statement `st` (whose
/// transcript starts with `ctx`), from the caller's coins.
pub(crate) fn prove(
    rel: &Rel,
    store: &Store,
    st: &Statement,
    ctx: &[u8; 32],
    w: &Witness,
    coins: &[u8; 32],
) -> Result<(Proof, Rounds), Error> {
    let m1 = rel.m1;
    let n21 = rel.m2 - rel.kmsis;
    let qm_l = rel.qm_l;
    let qe_l = rel.qe_l;
    let nprime4 = rel.nprime4();
    let params = rej_params(rel.relation);
    if w.cols.len() != m1 {
        return Err(Error::Internal);
    }
    let hash = statement_hash(rel, store, st, ctx);
    let seed = seed(rel.relation, coins, &hash, w);

    // s2, uniform in [−1, 1] (`polyvec_urandom_bnd`, ν = 1).
    let mut ss = Stream::new(&seed, DOM_S2);
    let s2: Zeroizing<Vec<S>> = Zeroizing::new(
        (0..rel.m2)
            .map(|_| core::array::from_fn(|_| ss.ternary()))
            .collect(),
    );
    let s1_nt: Zeroizing<Vec<Nt>> =
        Zeroizing::new(w.cols.iter().map(|c| Nt::new(&to_p(c))).collect());
    let s2_nt: Zeroizing<Vec<Nt>> = Zeroizing::new(s2.iter().map(|c| Nt::new(&to_p(c))).collect());
    let (s21_nt, _) = s2_nt.split_at(n21.min(s2_nt.len()));
    let (_, s22) = s2.split_at(n21.min(s2.len()));

    // The commitment tA = s22 + A1 s1 + A2′ s21, split by Power2Round.
    let mut t_a1: Vec<P> = Vec::with_capacity(rel.kmsis);
    let mut t_a2: Zeroizing<Vec<S>> = Zeroizing::new(Vec::with_capacity(rel.kmsis));
    for (r, s22r) in s22.iter().enumerate() {
        let a = add(
            &mat_row(&store.a1, r, m1, &s1_nt),
            &mat_row(&store.a2, r, n21, s21_nt),
        );
        let t = add(&a, &to_p(s22r));
        let mut hi = ZERO;
        let mut lo = [0i64; DEGREE];
        for ((h, l), &x) in hi.iter_mut().zip(lo.iter_mut()).zip(&t) {
            (*h, *l) = power2round(x, rel.d);
        }
        t_a1.push(hi);
        t_a2.push(lo);
    }
    let hash = commitment_hash(rel, &hash, &t_a1);

    // B′ s21 for every row of tB.
    let bs21: Zeroizing<Vec<P>> = Zeroizing::new(
        (0..rel.lext)
            .map(|row| mat_row(&store.bp, row, n21, s21_nt))
            .collect(),
    );
    let bs = |i: usize| bs21.get(i).copied().unwrap_or(ZERO);

    // s3: the binary columns; s4 = Ds s1 + u on the fixed rows; s5 on the
    // parts' rows: the short vectors of the range proofs.
    let s3: Zeroizing<Vec<i64>> = Zeroizing::new(
        w.cols
            .iter()
            .skip(rel.ps)
            .take(rel.nbin)
            .flatten()
            .copied()
            .collect(),
    );
    // Ds s1 = σ(σ(Ds) σ(s1)): the store keeps σ(Ds) of the fixed rows.
    let s1_sig_nt: Zeroizing<Vec<Nt>> =
        Zeroizing::new(w.cols.iter().map(|c| Nt::new(&sigma(&to_p(c)))).collect());
    let mut rows4: Vec<Acc> = (0..nprime4).map(|_| Acc::new()).collect();
    for (row, col, ods) in &store.ods_fix {
        if let (Some(acc), Some(x)) = (rows4.get_mut(*row), s1_sig_nt.get(*col)) {
            acc.add(ods, x);
        }
    }
    let mut s4: Zeroizing<Vec<i64>> = Zeroizing::new(Vec::with_capacity(nprime4 * DEGREE));
    for (row, acc) in rows4.iter().enumerate() {
        let u = st.u.get(row).copied().unwrap_or(ZERO);
        s4.extend(centred(&add(&u, &sigma(&acc.finish()))));
    }
    drop(rows4);
    let mut s5: Zeroizing<Vec<i64>> = Zeroizing::new(Vec::new());
    if rel.add_arp {
        for (i, row) in st.ds_var.iter().enumerate() {
            let mut acc = Acc::new();
            for (p, x) in row.iter().zip(s1_nt.iter()) {
                if *p != ZERO {
                    acc.add(&Nt::new(p), x);
                }
            }
            let u = st.u.get(nprime4 + i).copied().unwrap_or(ZERO);
            s5.extend(centred(&add(&u, &acc.finish())));
        }
    }

    // __lnp_tbox_compute_z345: masks y3, y4, y5, fresh signs β3, β4, β5
    // every round, z = y + β R s, bimodal rejection on each with v = R s.
    let rej3 = Rej::new(*params.sc_m.get(2).unwrap_or(&[0; 3]), params.sigma2[2]);
    let rej4 = Rej::new(*params.sc_m.get(3).unwrap_or(&[0; 3]), params.sigma2[3]);
    let rej5 = Rej::new(*params.sc_m.get(4).unwrap_or(&[0; 3]), params.sigma2[4]);
    let mut ys = Stream::new(&seed, DOM_Y345);
    let mut signs = Stream::new(&seed, DOM_SIGN);
    let mut rj = Stream::new(&seed, DOM_REJ345);
    let loff = rel.loff();
    let has4 = nprime4 > 0;
    let has5 = rel.add_arp;
    let zeros = || Zeroizing::new(vec![0i64; ROWS]);
    let mut rounds = Rounds::default();
    let (mut msg, mut t_b, z3, z4, z5, hash0) = loop {
        rounds.tbox += 1;
        if rounds.tbox > MAX_ROUNDS {
            return Err(Error::Rounds);
        }
        let y3 = gauss(&mut ys, rel.log2stdev3, ROWS)?;
        let y4 = if has4 {
            gauss(&mut ys, rel.log2stdev4, ROWS)?
        } else {
            zeros()
        };
        let y5 = if has5 {
            gauss(&mut ys, rel.log2stdev5, ROWS)?
        } else {
            zeros()
        };
        let b3 = signs.sign();
        let b4 = signs.sign();
        let b5 = signs.sign();
        // The message of tB: y3, y4, β, y5, β2, (g later).
        let mut m: Zeroizing<Vec<P>> = Zeroizing::new(vec![ZERO; qm_l]);
        let put = |m: &mut [P], at: usize, flat: &[i64]| {
            for (k, p) in polys_of(flat, NY).iter().enumerate() {
                if let Some(slot) = m.get_mut(at + k) {
                    *slot = to_p(p);
                }
            }
        };
        put(m.as_mut_slice(), 0, &y3);
        if has4 {
            put(m.as_mut_slice(), NY, &y4);
        }
        let mut beta = [0i64; DEGREE];
        if let Some(c) = beta.get_mut(DEGREE / 2) {
            *c = if has4 { b4 } else { 1 };
        }
        if let Some(c) = beta.first_mut() {
            *c = b3;
        }
        if let Some(slot) = m.get_mut(loff) {
            *slot = to_p(&beta);
        }
        if has5 {
            put(m.as_mut_slice(), loff + 1, &y5);
            let mut beta2 = [0i64; DEGREE];
            if let Some(c) = beta2.get_mut(DEGREE / 2) {
                *c = b5;
            }
            if let Some(c) = beta2.first_mut() {
                *c = b5;
            }
            if let Some(slot) = m.get_mut(loff + NY + 1) {
                *slot = to_p(&beta2);
            }
        }
        let t_rows: Vec<P> = (0..qe_l)
            .map(|j| add(&m.get(j).copied().unwrap_or(ZERO), &bs(j)))
            .collect();
        let hash0 = tbox::t_hash(rel, &t_rows, &hash);

        let v3 = r_times(&hash0, 0, &s3);
        let v4 = if has4 {
            r_times(&hash0, 256, &s4)
        } else {
            zeros()
        };
        let v5 = if has5 {
            r_times(&hash0, 512, &s5)
        } else {
            zeros()
        };
        let z_of = |y: &[i64], v: &[i64], b: i64| -> Zeroizing<Vec<i64>> {
            Zeroizing::new(y.iter().zip(v).map(|(&y, &v)| y + b * v).collect())
        };
        let z3 = z_of(&y3, &v3, b3);
        let z4 = z_of(&y4, &v4, b4);
        let z5 = z_of(&y5, &v5, b5);
        let (a3, c3) = dots(&z3, &v3);
        let ok3 = rej3.bimodal(&mut rj, a3, c3);
        let ok4 = if has4 {
            let (a, c) = dots(&z4, &v4);
            rej4.bimodal(&mut rj, a, c)
        } else {
            true
        };
        let ok5 = if has5 {
            let (a, c) = dots(&z5, &v5);
            rej5.bimodal(&mut rj, a, c)
        } else {
            true
        };
        if !(ok3 & ok4 & ok5) {
            continue;
        }
        let z3p = polys_of(&z3, NY);
        let z4p = if has4 {
            polys_of(&z4, NY)
        } else {
            vec![[0; DEGREE]; NY]
        };
        let z5p = if has5 {
            polys_of(&z5, NY)
        } else {
            vec![[0; DEGREE]; NY]
        };
        // The verifier's bounds, on what the proof publishes.
        if !tbox::z_norms_ok(rel, &z3p, &z4p, &z5p) {
            continue;
        }
        let mut t_b = t_rows;
        t_b.resize(rel.lext, ZERO);
        break (m, t_b, z3p, z4p, z5p, hash0);
    };

    // g: λ/2 garbage polynomials, coefficients 0 and d/2 zero; tg.
    let mut gs = Stream::new(&seed, DOM_G);
    for i in 0..LAMBDA / 2 {
        let mut g = ZERO;
        for (k, c) in g.iter_mut().enumerate() {
            let v = gs.mod_q();
            *c = if k == 0 || k == DEGREE / 2 { 0 } else { v };
        }
        if let Some(slot) = msg.get_mut(qe_l + i) {
            *slot = g;
        }
        if let Some(slot) = t_b.get_mut(qe_l + i) {
            *slot = add(&g, &bs(qe_l + i));
        }
    }
    let hash = tbox::g_hash(rel, &t_b, &hash0);

    // The witness vector of the equations: (s1, σ(s1)) then (m, σ(m)).
    let svec: Zeroizing<Vec<Nt>> = Zeroizing::new(
        w.cols
            .iter()
            .map(to_p)
            .chain(msg.iter().copied())
            .flat_map(|p| [Nt::new(&p), Nt::new(&sigma(&p))])
            .collect(),
    );

    // h_i = g_i + the Schwartz–Zippel equation i at the witness: zero at
    // coefficients 0 and d/2 exactly when the witness satisfies them.
    let mut eqs = tbox::sz_eqs(rel, store, st, &hash, &hash0, &z3, &z4, &z5);
    let mut h: Vec<P> = Vec::with_capacity(LAMBDA / 2);
    for (i, e) in eqs.iter().enumerate() {
        let g = msg.get(qe_l + i).copied().unwrap_or(ZERO);
        h.push(add(&g, &e.eval(&svec)));
    }
    if h.iter()
        .any(|p| p.first() != Some(&0) || p.get(DEGREE / 2) != Some(&0))
    {
        return Err(Error::Witness);
    }
    tbox::bind_h(rel, &mut eqs, &h);
    let others = tbox::other_eqs(rel, st);
    if others.iter().any(|e| e.eval(&svec) != ZERO) {
        return Err(Error::Witness);
    }
    eqs.extend(others);

    // lnp_quad_many_prove: one equation Σ μ_i e_i.
    let mut comb = Eq::new();
    for (i, e) in eqs.iter().enumerate() {
        comb.add_mul(&Nt::new(&tbox::mu(&hash, i)), e);
    }
    drop(eqs);
    let r2: Vec<(usize, usize, Nt)> = comb
        .r2
        .iter()
        .map(|(&(r, c), p)| (r, c, Nt::new(p)))
        .collect();
    let r1: Vec<(usize, Nt)> = comb.r1.iter().map(|(&k, p)| (k, Nt::new(p))).collect();
    let np = rel.np();
    // R2 s, row by row (secret).
    let rows_of = |x: &[Nt]| -> Zeroizing<Vec<Nt>> {
        let mut accs: Vec<Acc> = (0..np).map(|_| Acc::new()).collect();
        for (r, c, e) in &r2 {
            if let (Some(acc), Some(xc)) = (accs.get_mut(*r), x.get(*c)) {
                acc.add(e, xc);
            }
        }
        Zeroizing::new(accs.iter().map(|a| Nt::new(&a.finish())).collect())
    };
    let r2s = rows_of(&svec);

    // lnp_quad_prove.
    let rej1 = Rej::new(*params.sc_m.first().unwrap_or(&[0; 3]), params.sigma2[0]);
    let rej2 = Rej::new(*params.sc_m.get(1).unwrap_or(&[0; 3]), params.sigma2[1]);
    let gamma = Div::new(rel.gamma);
    let mut yq = Stream::new(&seed, DOM_Y12);
    let mut rq_s = Stream::new(&seed, DOM_REJ12);
    let t_a2_nt: Zeroizing<Vec<Nt>> =
        Zeroizing::new(t_a2.iter().map(|p| Nt::new(&to_p(p))).collect());
    let z1_bound: u128 =
        ((2 * (m1 as u128) * (DEGREE as u128) * 962) << (2 * rel.log2stdev1)) / 400;
    let bext = bs(qm_l);
    let (c, z1, z2, w1, y22p, t) = loop {
        rounds.quad += 1;
        if rounds.quad > MAX_ROUNDS {
            return Err(Error::Rounds);
        }
        let y1 = polys_of(&gauss(&mut yq, rel.log2stdev1, m1 * DEGREE)?, m1);
        let y1 = Zeroizing::new(y1);
        let y2 = Zeroizing::new(polys_of(
            &gauss(&mut yq, rel.log2stdev2, rel.m2 * DEGREE)?,
            rel.m2,
        ));
        let y1_nt: Zeroizing<Vec<Nt>> =
            Zeroizing::new(y1.iter().map(|p| Nt::new(&to_p(p))).collect());
        let y21_nt: Zeroizing<Vec<Nt>> =
            Zeroizing::new(y2.iter().take(n21).map(|p| Nt::new(&to_p(p))).collect());
        // w = y22 + A1 y1 + A2′ y21, and its high and low parts.
        let mut w1: Vec<P> = Vec::with_capacity(rel.kmsis);
        let mut w0: Zeroizing<Vec<S>> = Zeroizing::new(Vec::with_capacity(rel.kmsis));
        for (r, y22r) in y2.iter().skip(n21).enumerate() {
            let a = add(
                &mat_row(&store.a1, r, m1, &y1_nt),
                &mat_row(&store.a2, r, n21, &y21_nt),
            );
            let wr = add(&a, &to_p(y22r));
            let mut hi = ZERO;
            let mut lo = [0i64; DEGREE];
            for ((h, l), &x) in hi.iter_mut().zip(lo.iter_mut()).zip(&wr) {
                (*h, *l) = decompose(&gamma, x);
            }
            w1.push(hi);
            w0.push(lo);
        }
        // y = (y1, σ(y1)) then (−B′ y21, σ(−B′ y21)).
        let yvec: Zeroizing<Vec<Nt>> = Zeroizing::new(
            y1.iter()
                .map(to_p)
                .chain((0..qm_l).map(|j| neg(&mat_row(&store.bp, j, n21, &y21_nt))))
                .flat_map(|p| [Nt::new(&p), Nt::new(&sigma(&p))])
                .collect(),
        );
        let r2y = rows_of(&yvec);
        // g1 = r1·y + s·R2y + y·R2s; t = g1 + bext′ s21; v = y·R2y + bext′ y21.
        let mut g1 = Acc::new();
        for (k, e) in &r1 {
            if let Some(yk) = yvec.get(*k) {
                g1.add(e, yk);
            }
        }
        let mut vq = Acc::new();
        for ((sr, yr), (ry, rs)) in svec.iter().zip(yvec.iter()).zip(r2y.iter().zip(r2s.iter())) {
            g1.add(sr, ry);
            g1.add(yr, rs);
            vq.add(yr, ry);
        }
        let t = add(&g1.finish(), &bext);
        let v = add(&vq.finish(), &mat_row(&store.bp, qm_l, n21, &y21_nt));
        let mut wr = Writer::new();
        wr.polys(core::slice::from_ref(&t), LOG2Q);
        wr.polys(core::slice::from_ref(&v), LOG2Q);
        wr.polys(&w1, rel.log2m);
        let cseed = shake(absorb(&[&hash, &wr.end()]));
        let c = challenge(&cseed);
        let c_nt = Nt::new(&to_p(&c));
        // z = y + c s, exact (c s is far below q/2).
        let cs1: Zeroizing<Vec<i64>> =
            Zeroizing::new(s1_nt.iter().flat_map(|x| centred(&mul(&c_nt, x))).collect());
        let cs2: Zeroizing<Vec<i64>> =
            Zeroizing::new(s2_nt.iter().flat_map(|x| centred(&mul(&c_nt, x))).collect());
        let z1: Zeroizing<Vec<i64>> = Zeroizing::new(
            y1.iter()
                .flatten()
                .zip(cs1.iter())
                .map(|(&a, &b)| a + b)
                .collect(),
        );
        let z2: Zeroizing<Vec<i64>> = Zeroizing::new(
            y2.iter()
                .flatten()
                .zip(cs2.iter())
                .map(|(&a, &b)| a + b)
                .collect(),
        );
        let (a1, b1) = dots(&z1, &cs1);
        let ok1 = rej1.standard(&mut rq_s, a1, b1);
        let (a2, b2) = dots(&z2, &cs2);
        let ok2 = rej2.one_sided(&mut rq_s, a2, b2);
        if !(ok1 & ok2) {
            continue;
        }
        // y22′ = z22 − c tA2 − w0, and ‖(z21, y22′)‖² ≤ B².
        let mut y22p: Zeroizing<Vec<i64>> = Zeroizing::new(Vec::with_capacity(rel.kmsis * DEGREE));
        for (k, (ta, w0k)) in t_a2_nt.iter().zip(w0.iter()).enumerate() {
            let cta = centred(&mul(&c_nt, ta));
            for (j, (&ct, &w0j)) in cta.iter().zip(w0k).enumerate() {
                let z = z2.get((n21 + k) * DEGREE + j).copied().unwrap_or(0);
                y22p.push(z - ct - w0j);
            }
        }
        let z21 = z2.get(..n21 * DEGREE).unwrap_or(&[]);
        if l2(z21) + l2(&y22p) > rel.bsq || l2(&z1) > z1_bound {
            continue;
        }
        break (c, z1, z2, w1, y22p, t);
    };

    // The hint: h = w1 − HighBits(γ w1 − y22′) mod m, centred
    // (`dcompress_make_ghint`, m odd).
    let m_div = Div::new(rel.m);
    let half_m = rel.m / 2;
    let mut hint: Vec<S> = Vec::with_capacity(rel.kmsis);
    for (k, w1k) in w1.iter().enumerate() {
        let mut out = [0i64; DEGREE];
        for (j, (o, &w)) in out.iter_mut().zip(w1k).enumerate() {
            let y = y22p.get(k * DEGREE + j).copied().unwrap_or(0);
            let r = rq(i128::from(rel.gamma) * i128::from(w) - i128::from(y));
            let (high, _) = decompose(&gamma, r);
            // (w − high) mod m in [0, m), then centred.
            let (_, d) = m_div.divmod(w + rel.m - high);
            #[allow(clippy::cast_possible_wrap)]
            let d = d as i64;
            #[allow(clippy::cast_possible_wrap)]
            let over = 0i64.wrapping_sub(((half_m.wrapping_sub(d as u64)) >> 63) as i64);
            #[allow(clippy::cast_possible_wrap)]
            let mm = rel.m as i64;
            *o = d - (mm & over);
        }
        hint.push(out);
    }

    let proof = Proof {
        relation: rel.relation,
        t_b: {
            if let Some(slot) = t_b.get_mut(qm_l) {
                *slot = t;
            }
            t_b
        },
        h,
        t_a1,
        c,
        hint,
        z1: polys_of(&z1, m1),
        z21: polys_of(z2.get(..n21 * DEGREE).unwrap_or(&[]), n21),
        z3,
        z4,
        z5,
    };
    Ok((proof, rounds))
}
