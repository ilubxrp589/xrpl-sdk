//! Proving the five relations: every proof made here must verify in this
//! crate's verifier and, when `LATTICE_VERIFY_ORACLE` names the test-only
//! build of Lether's C (see `tests/verify.rs`), in the C's verifier too;
//! statements that cannot be proved must be refused before any proving.
//!
//! The cases follow the C oracle's generator: balances made of 0 to 23
//! fresh encryptions (`ConfidentialAdds`), with the edge values 0, 1,
//! 2³² − 1, a transfer of exactly the balance, 22 and 23 adds, and the
//! zero balance. The oracle run takes `LATTICE_PROVE_CASES` cases per
//! relation (default 50), from seed `LATTICE_PROVE_FROM` (default 0), on
//! `LATTICE_PROVE_THREADS` threads (default 1), of the relation numbered
//! `LATTICE_PROVE_RELATION` (1 send … 5 register; default all), and appends
//! each case's rounds and milliseconds to `LATTICE_PROVE_ROUNDS_OUT` if set.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use xrpl_lattice::keys::{encrypt, SecretKey};
use xrpl_lattice::params::{DEGREE, DELTA, HALF, MAX_ADDS, Q};
use xrpl_lattice::prove::{self, Error, Prover, Rounds};
use xrpl_lattice::verify::{self, Relation, Verifier};
use xrpl_lattice::wire::{self, amount_message, Ciphertext, Poly, PublicKey};

/// splitmix64.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn bytes32(state: &mut u64) -> [u8; 32] {
    let mut out = [0u8; 32];
    for chunk in out.chunks_mut(8) {
        chunk.copy_from_slice(&next(state).to_le_bytes());
    }
    out
}

fn key(state: &mut u64) -> SecretKey {
    SecretKey::from_seed(&bytes32(state))
}

/// The zero balance plus one fresh encryption to `pk` of each amount: a
/// balance after `amounts.len()` adds.
fn balance(pk: &PublicKey, amounts: &[u32], state: &mut u64) -> Ciphertext {
    let mut ct = wire::zero_balance();
    for &a in amounts {
        let enc = encrypt(&[pk], &amount_message(a), &bytes32(state)).unwrap();
        ct = wire::add(&ct, &wire::part_of(&enc, 0).unwrap());
    }
    ct
}

/// The shapes of the oracle's `pick_balance` and `pick_amount`: 0 random,
/// 1 amount 0, 2 amount 1, 3 a balance of 2³² − 1 sent whole, 4 22 or 23
/// adds, 5 the zero balance and amount 0.
fn pick(variant: u8, state: &mut u64) -> (Vec<u32>, u32) {
    let mut amounts: Vec<u32> = match variant {
        3 => {
            let mut v = vec![0u32; 1 + (next(state) % 3) as usize];
            v[0] = u32::MAX;
            v
        }
        4 => (0..22 + next(state) % 2)
            .map(|_| (next(state) % 0x0B00_0000) as u32)
            .collect(),
        5 => Vec::new(),
        _ => (0..next(state) % 24)
            .map(|_| (next(state) >> (32 + next(state) % 32)) as u32)
            .collect(),
    };
    let total = |a: &[u32]| a.iter().map(|&x| u64::from(x)).sum::<u64>();
    if total(&amounts) >= 1 << 32 {
        for a in &mut amounts {
            *a >>= 5;
        }
    }
    let value = total(&amounts);
    let amount = match variant {
        1 | 5 => 0,
        2 => u32::from(value >= 1),
        3 => value as u32,
        _ => {
            if value == 0 {
                0
            } else {
                (next(state) % (value + 1)) as u32
            }
        }
    };
    (amounts, amount)
}

/// A statement in the C oracle's layout (`tests/verify.rs`), and what the
/// Rust verifier says of it.
struct Case {
    relation: Relation,
    ctx: [u8; 32],
    polys: Vec<Poly>,
    proof: Vec<u8>,
    rounds: Rounds,
    rust: bool,
    /// Milliseconds of the prove call alone.
    ms: f64,
}

fn id(relation: Relation) -> u8 {
    match relation {
        Relation::Send => 1,
        Relation::Refresh => 2,
        Relation::ConvertBack => 3,
        Relation::Clawback => 4,
        Relation::Register => 5,
    }
}

fn push_ct(polys: &mut Vec<Poly>, ct: &Ciphertext) {
    polys.extend_from_slice(&ct.u);
    polys.push(ct.v);
}

/// One honest case of `relation`: a random statement of `variant`, proved
/// and verified.
fn make(prover: &Prover, v: &Verifier, relation: Relation, variant: u8, state: &mut u64) -> Case {
    let ctx = bytes32(state);
    let me = key(state);
    let pk = me.public_key();
    let coins = bytes32(state);
    let mut polys: Vec<Poly> = pk.b.to_vec();
    let mut ms = 0.0;
    let mut timed = |t: std::time::Instant| ms = t.elapsed().as_secs_f64() * 1e3;
    let (proof, rounds, rust) = match relation {
        Relation::Send => {
            let (amounts, amount) = pick(variant, state);
            let (dest, issuer) = (key(state).public_key(), key(state).public_key());
            let spending = balance(&pk, &amounts, state);
            let t = std::time::Instant::now();
            let out = prover
                .send(&me, &spending, &dest, &issuer, amount, &ctx, &coins)
                .unwrap();
            timed(t);
            let rust = v.send(
                &out.proof,
                &ctx,
                &pk,
                &dest,
                &issuer,
                &spending,
                &out.encryption,
            );
            for k in [&pk, &dest, &issuer] {
                polys.extend_from_slice(&k.b);
            }
            polys.extend_from_slice(&out.encryption.c);
            polys.extend_from_slice(&out.encryption.parts);
            push_ct(&mut polys, &spending);
            (out.proof, out.rounds, rust)
        }
        Relation::Refresh => {
            let (amounts, _) = pick(variant, state);
            let issuer = key(state).public_key();
            let bal = balance(&pk, &amounts, state);
            let t = std::time::Instant::now();
            let out = prover.refresh(&me, &bal, &issuer, &ctx, &coins).unwrap();
            timed(t);
            let rust = v.refresh(&out.proof, &ctx, &pk, &issuer, &bal, &out.encryption);
            for k in [&pk, &issuer] {
                polys.extend_from_slice(&k.b);
            }
            polys.extend_from_slice(&out.encryption.c);
            polys.extend_from_slice(&out.encryption.parts);
            push_ct(&mut polys, &bal);
            (out.proof, out.rounds, rust)
        }
        Relation::ConvertBack => {
            let (amounts, amount) = pick(variant, state);
            let spending = balance(&pk, &amounts, state);
            let t = std::time::Instant::now();
            let out = prover
                .convert_back(&me, &spending, amount, &ctx, &coins)
                .unwrap();
            timed(t);
            let rust = v.convert_back(&out.proof, &ctx, &pk, &spending, amount);
            push_ct(&mut polys, &spending);
            polys.push(amount_message(amount));
            (out.proof, out.rounds, rust)
        }
        Relation::Clawback => {
            let (amounts, _) = pick(variant, state);
            let mirror = balance(&pk, &amounts, state);
            let t = std::time::Instant::now();
            let out = prover.clawback(&me, &mirror, &ctx, &coins).unwrap();
            timed(t);
            let rust = v.clawback(&out.proof, &ctx, &pk, &mirror, &out.message);
            // The transaction's ZKProof: the proof, then the message.
            let zk = out.zk_proof();
            assert_eq!(&zk[..out.proof.len()], &out.proof[..]);
            assert_eq!(
                wire::decode_message(&zk[out.proof.len()..]),
                Some(out.message)
            );
            push_ct(&mut polys, &mirror);
            polys.push(out.message);
            (out.proof, out.rounds, rust)
        }
        _ => {
            let t = std::time::Instant::now();
            let out = prover.register(&me, &ctx, &coins).unwrap();
            timed(t);
            let rust = v.register(&out.proof, &ctx, &pk);
            (out.proof, out.rounds, rust)
        }
    };
    Case {
        relation,
        ctx,
        polys,
        proof,
        rounds,
        rust,
        ms,
    }
}

const RELATIONS: [Relation; 5] = [
    Relation::Send,
    Relation::Refresh,
    Relation::ConvertBack,
    Relation::Clawback,
    Relation::Register,
];

#[test]
fn every_relation_proves_and_verifies() {
    let (prover, v) = (Prover::new(), Verifier::new());
    let mut state = 1;
    for relation in RELATIONS {
        let case = make(&prover, &v, relation, 0, &mut state);
        assert!(case.rust, "{relation:?}");
        assert!(xrpl_lattice::params::is_proof_length(case.proof.len()));
        assert!(case.rounds.tbox >= 1 && case.rounds.quad >= 1);
    }
}

#[test]
fn the_edge_values_prove() {
    let (prover, v) = (Prover::new(), Verifier::new());
    let mut state = 2;
    for variant in 1..=5 {
        for relation in [Relation::Send, Relation::ConvertBack] {
            let case = make(&prover, &v, relation, variant, &mut state);
            assert!(case.rust, "{relation:?} variant {variant}");
        }
    }
    for variant in [3, 4, 5] {
        for relation in [Relation::Refresh, Relation::Clawback] {
            let case = make(&prover, &v, relation, variant, &mut state);
            assert!(case.rust, "{relation:?} variant {variant}");
        }
    }
}

#[test]
fn the_free_functions_prove_too() {
    let mut state = 3;
    let me = key(&mut state);
    let pk = me.public_key();
    let ctx = bytes32(&mut state);
    let out = prove::register(&me, &ctx, &bytes32(&mut state)).unwrap();
    assert!(verify::register(&out.proof, &ctx, &pk));
    let spending = balance(&pk, &[500, 20], &mut state);
    let out = prove::convert_back(&me, &spending, 520, &ctx, &bytes32(&mut state)).unwrap();
    assert!(verify::convert_back(&out.proof, &ctx, &pk, &spending, 520));
}

#[test]
fn the_same_coins_give_the_same_proof_and_other_coins_another() {
    let prover = Prover::new();
    let mut state = 4;
    let me = key(&mut state);
    let ctx = bytes32(&mut state);
    let coins = bytes32(&mut state);
    let a = prover.register(&me, &ctx, &coins).unwrap();
    let b = prover.register(&me, &ctx, &coins).unwrap();
    assert_eq!(a, b);
    let c = prover.register(&me, &ctx, &bytes32(&mut state)).unwrap();
    assert_ne!(a.proof, c.proof);
    // Debug shows sizes, never values.
    assert_eq!(
        format!("{a:?}"),
        format!(
            "Proved {{ proof: {}, rounds: {:?} }}",
            a.proof.len(),
            a.rounds
        )
    );
}

#[test]
fn a_send_moves_the_amount() {
    let prover = Prover::new();
    let mut state = 5;
    let me = key(&mut state);
    let (dest, issuer) = (key(&mut state), key(&mut state));
    let ctx = bytes32(&mut state);
    let spending = balance(&me.public_key(), &[1_000, 234], &mut state);
    let out = prover
        .send(
            &me,
            &spending,
            &dest.public_key(),
            &issuer.public_key(),
            1_200,
            &ctx,
            &bytes32(&mut state),
        )
        .unwrap();
    // The sender's new balance is 34; the destination and the issuer read
    // 1,200.
    let after = wire::add(&spending, &out.sender().unwrap());
    assert_eq!(me.decrypt(&after).balance_value(), 34);
    assert_eq!(
        dest.decrypt(&out.destination().unwrap()).transfer_value(),
        1_200
    );
    assert_eq!(
        issuer.decrypt(&out.issuer().unwrap()).transfer_value(),
        1_200
    );
    // A refresh re-encrypts that balance.
    let refreshed = prover
        .refresh(
            &me,
            &after,
            &issuer.public_key(),
            &ctx,
            &bytes32(&mut state),
        )
        .unwrap();
    let mine = wire::part_of(&refreshed.encryption, 0).unwrap();
    assert_eq!(me.decrypt(&mine).balance_value(), 34);
}

#[test]
fn impossible_statements_are_refused_before_proving() {
    let prover = Prover::new();
    let mut state = 6;
    let me = key(&mut state);
    let pk = me.public_key();
    let other = key(&mut state);
    let (dest, issuer) = (key(&mut state).public_key(), key(&mut state).public_key());
    let ctx = bytes32(&mut state);
    let coins = bytes32(&mut state);
    let spending = balance(&pk, &[100, 50], &mut state);

    // More than the balance.
    assert_eq!(
        prover
            .send(&me, &spending, &dest, &issuer, 151, &ctx, &coins)
            .err(),
        Some(Error::BalanceOutOfRange)
    );
    assert_eq!(
        prover.convert_back(&me, &spending, 151, &ctx, &coins).err(),
        Some(Error::BalanceOutOfRange)
    );
    assert_eq!(
        prover
            .send(&me, &wire::zero_balance(), &dest, &issuer, 1, &ctx, &coins)
            .err(),
        Some(Error::BalanceOutOfRange)
    );
    // Exactly the balance is fine.
    assert!(prover
        .convert_back(&me, &spending, 150, &ctx, &coins)
        .is_ok());

    // Another key's balance, or noise: it decrypts to a random message,
    // which the ranges refuse (for these seeds).
    let out_of_range =
        |e: Option<Error>| matches!(e, Some(Error::MessageOutOfRange | Error::BalanceOutOfRange));
    let theirs = balance(&other.public_key(), &[100], &mut state);
    assert!(out_of_range(
        prover.refresh(&me, &theirs, &issuer, &ctx, &coins).err()
    ));
    let noise = Ciphertext {
        u: core::array::from_fn(|_| core::array::from_fn(|_| next(&mut state) % Q)),
        v: core::array::from_fn(|_| next(&mut state) % Q),
    };
    assert!(out_of_range(
        prover
            .send(&me, &noise, &dest, &issuer, 0, &ctx, &coins)
            .err()
    ));
    assert!(out_of_range(
        prover.convert_back(&me, &noise, 0, &ctx, &coins).err()
    ));
    // Noise on a rounding boundary: v = 23 Δ − h.
    let mut edge = wire::zero_balance();
    edge.v[9] = DELTA * u64::from(MAX_ADDS) - HALF;
    assert_eq!(
        prover.clawback(&me, &edge, &ctx, &coins).err(),
        Some(Error::NotDecryptable)
    );

    // A message coefficient of 2t + 1 = 47 (24 adds of one bit).
    let mut m = [u64::from(MAX_ADDS); DEGREE];
    m[3] = 47;
    let mirror = wire::trivial(&m);
    assert_eq!(
        prover.clawback(&me, &mirror, &ctx, &coins).err(),
        Some(Error::MessageOutOfRange)
    );
    // A balance of 2³² or more cannot be refreshed.
    let big = balance(&pk, &[u32::MAX, 1], &mut state);
    assert_eq!(
        prover.refresh(&me, &big, &issuer, &ctx, &coins).err(),
        Some(Error::BalanceOutOfRange)
    );
    // A negative balance (a message below t) neither.
    let mut m = [u64::from(MAX_ADDS); DEGREE];
    m[31] = 22;
    assert_eq!(
        prover
            .refresh(&me, &wire::trivial(&m), &issuer, &ctx, &coins)
            .err(),
        Some(Error::BalanceOutOfRange)
    );
    // ... while the issuer can claw back whatever the mirror holds.
    assert!(prover
        .clawback(&me, &wire::trivial(&m), &ctx, &coins)
        .is_ok());
}

#[test]
fn proving_fits_a_small_stack() {
    // The statement is made here; the prove and the verify run on a thread
    // of 256 KiB, as a small worker would have.
    struct Inputs {
        me: SecretKey,
        dest: PublicKey,
        issuer: PublicKey,
        spending: Ciphertext,
        ctx: [u8; 32],
        coins: [u8; 32],
    }
    let mut state = 7;
    let me = key(&mut state);
    let spending = balance(&me.public_key(), &[70, 30], &mut state);
    let inputs = Box::new(Inputs {
        dest: key(&mut state).public_key(),
        issuer: key(&mut state).public_key(),
        spending,
        ctx: bytes32(&mut state),
        coins: bytes32(&mut state),
        me,
    });
    let (prover, v) = (Prover::new(), Verifier::new());
    // Build the tables on this thread.
    let _ = prover.register(&inputs.me, &inputs.ctx, &inputs.coins);
    let ok = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn_scoped(s, || {
                let i = &inputs;
                let out = prover
                    .send(&i.me, &i.spending, &i.dest, &i.issuer, 99, &i.ctx, &i.coins)
                    .unwrap();
                v.send(
                    &out.proof,
                    &i.ctx,
                    &i.me.public_key(),
                    &i.dest,
                    &i.issuer,
                    &i.spending,
                    &out.encryption,
                )
            })
            .unwrap()
            .join()
            .unwrap()
    });
    assert!(ok);
}

/// The C's verifier, over the oracle's stdin protocol: 'V' rel ctx
/// statement len proof → verdict; 'P' rel seed variant iters → ok, the
/// nanoseconds of `iters` C proves of the oracle's case.
struct Oracle {
    child: std::process::Child,
}

impl Oracle {
    fn start() -> Option<Self> {
        let path = std::env::var_os("LATTICE_VERIFY_ORACLE")?;
        let child = std::process::Command::new(path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("start the oracle");
        Some(Self { child })
    }
    fn write(&mut self, bytes: &[u8]) {
        use std::io::Write;
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(bytes).unwrap();
        stdin.flush().unwrap();
    }
    fn read(&mut self, n: usize) -> Vec<u8> {
        use std::io::Read;
        let mut out = vec![0u8; n];
        self.child
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut out)
            .unwrap();
        out
    }
    fn verify(&mut self, case: &Case) -> bool {
        let mut msg = vec![b'V', id(case.relation)];
        msg.extend_from_slice(&case.ctx);
        for p in &case.polys {
            for c in p {
                msg.extend_from_slice(&c.to_le_bytes());
            }
        }
        msg.extend_from_slice(&u32::try_from(case.proof.len()).unwrap().to_le_bytes());
        msg.extend_from_slice(&case.proof);
        self.write(&msg);
        self.read(1)[0] == 1
    }
    /// Milliseconds per C prove of the oracle's case `seed`, `variant`.
    fn prove_ms(&mut self, relation: Relation, seed: u64, iters: u32) -> Option<f64> {
        let mut msg = vec![b'P', id(relation)];
        msg.extend_from_slice(&seed.to_le_bytes());
        msg.push(0);
        msg.extend_from_slice(&iters.to_le_bytes());
        self.write(&msg);
        let ok = self.read(1)[0] == 1;
        let ns = u64::from_le_bytes(self.read(8).try_into().unwrap());
        ok.then(|| ns as f64 / 1e6 / f64::from(iters))
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        use std::io::Write;
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = stdin.write_all(b"Q");
            let _ = stdin.flush();
        }
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

fn env_or<T: core::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

/// Every proof made here verifies in Rust and in the C, over random and
/// edge statements; the rounds of each loop, per relation.
#[test]
fn the_c_accepts_our_proofs() {
    let Some(mut oracle) = Oracle::start() else {
        eprintln!("LATTICE_VERIFY_ORACLE is not set: skipped");
        return;
    };
    let n: usize = env_or("LATTICE_PROVE_CASES", 50);
    let from: u64 = env_or("LATTICE_PROVE_FROM", 0);
    let only: u8 = env_or("LATTICE_PROVE_RELATION", 0);
    let threads = env_or("LATTICE_PROVE_THREADS", 1usize).max(1);
    let rounds_out = std::env::var_os("LATTICE_PROVE_ROUNDS_OUT");
    let (prover, v) = (Prover::new(), Verifier::new());
    for relation in RELATIONS {
        if only != 0 && only != id(relation) {
            continue;
        }
        let start = std::time::Instant::now();
        // Made in parallel, checked by the C one by one.
        let cases: Vec<Case> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|t| {
                    let (prover, v) = (&prover, &v);
                    s.spawn(move || {
                        let mut out = Vec::new();
                        for k in (t..n).step_by(threads) {
                            // Case k: its own seed; the variants in turn
                            // (random, then the five edges).
                            let mut state = (from + k as u64) << 8 | u64::from(id(relation));
                            let variant = if matches!(relation, Relation::Register) {
                                0
                            } else {
                                (k % 6) as u8
                            };
                            out.push(make(prover, v, relation, variant, &mut state));
                        }
                        out
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        let made = start.elapsed();
        let rust = cases.iter().filter(|c| c.rust).count();
        let c_ok = cases.iter().filter(|c| oracle.verify(c)).count();
        let tb: Vec<u32> = cases.iter().map(|c| c.rounds.tbox).collect();
        let qd: Vec<u32> = cases.iter().map(|c| c.rounds.quad).collect();
        let mean = |v: &[u32]| f64::from(v.iter().sum::<u32>()) / v.len() as f64;
        eprintln!(
            "{relation:?}: made {} ({:.1} s, {} threads), Rust {rust}, C {c_ok}; \
             rounds tbox mean {:.2} max {}, quad mean {:.2} max {}",
            cases.len(),
            made.as_secs_f64(),
            threads,
            mean(&tb),
            tb.iter().max().unwrap(),
            mean(&qd),
            qd.iter().max().unwrap(),
        );
        if let Some(path) = &rounds_out {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            for c in &cases {
                writeln!(
                    f,
                    "{} {} {} {:.2}",
                    id(relation),
                    c.rounds.tbox,
                    c.rounds.quad,
                    c.ms
                )
                .unwrap();
            }
        }
        assert_eq!(rust, cases.len(), "{relation:?}: the Rust verifier");
        assert_eq!(c_ok, cases.len(), "{relation:?}: the C verifier");
    }
}

/// Prover time, Rust against the C, one thread each, release only: the
/// median of `iters` proves of random statements (the prove call alone),
/// and the C's mean over the same number of proves of one oracle case.
#[test]
#[ignore = "timing: run in release with --ignored and the oracle"]
fn timing() {
    let mut oracle = Oracle::start();
    let (prover, v) = (Prover::new(), Verifier::new());
    let iters = 40u32;
    for relation in RELATIONS {
        let mut state = 0x71AE + u64::from(id(relation));
        // Warm the tables.
        let _ = make(&prover, &v, relation, 0, &mut state);
        let mut ms: Vec<f64> = (0..iters)
            .map(|_| make(&prover, &v, relation, 0, &mut state).ms)
            .collect();
        ms.sort_by(f64::total_cmp);
        let mean = ms.iter().sum::<f64>() / ms.len() as f64;
        let c = oracle.as_mut().and_then(|o| o.prove_ms(relation, 1, iters));
        eprintln!(
            "{relation:?}: Rust prove median {:.1} ms mean {:.1} ms; C prove mean {} ms",
            ms[ms.len() / 2],
            mean,
            c.map_or("-".into(), |c| format!("{c:.1}"))
        );
    }
}
