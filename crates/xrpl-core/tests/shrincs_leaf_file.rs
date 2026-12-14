//! `shrincs::LeafFile`, the leaf counter in a file (the `shrincs-leaf-file`
//! feature): the count survives a reopen; a missing, changed or foreign file
//! is refused; one signer at a time, in this process and across processes;
//! a full tree writes nothing more; a count changed underneath, or a failed
//! write, stops the signer; and processes killed at random moments while
//! signing never use a leaf twice.

#![cfg(all(feature = "shrincs-leaf-file", any(unix, windows)))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use xrpl_core::crypto::shrincs::{
    self, stateful_counter, LeafCounter, LeafFile, LeafFileState, StatefulSigner,
};
use xrpl_core::crypto::{KeyType, Keypair, Seed};

const ACCOUNT_TREE: [u8; 2] = [0x00, 0x1F];

fn keys(seed: [u8; 16]) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes(seed, KeyType::Shrincs)).unwrap()
}

/// A new empty directory for one test.
fn dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "xrpl-leaf-file-{name}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run this test binary again as a child running only the ignored test
/// `name`, with `env` set.
fn child(name: &str, env: &[(&str, String)]) -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        name,
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd
}

#[test]
fn the_count_survives_a_reopen() {
    let dir = dir("reopen");
    let path = dir.join("a.leaves");
    let keys = keys([31; 16]);
    let file = LeafFile::create(&path, keys.public_key()).unwrap();
    assert_eq!(file.path(), path);
    assert_eq!(
        (
            file.reserve(32).unwrap(),
            file.reserve(32).unwrap(),
            file.reserve(32).unwrap()
        ),
        (Some(0), Some(1), Some(2))
    );
    drop(file);
    let state = LeafFile::inspect(&path).unwrap();
    assert_eq!(state.next, 3);
    assert_eq!(state.public_key, keys.public_key());
    let file = LeafFile::open(&path, keys.public_key()).unwrap();
    assert_eq!(file.next().unwrap(), 3);
    assert_eq!(file.reserve(32).unwrap(), Some(3));
    // The file is the four lines the format names, and nothing beside it
    // but its lock.
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], "xrpl-shrincs-leaves v1");
    assert_eq!(
        lines[1],
        format!("public_key {}", hex::encode_upper(keys.public_key()))
    );
    assert_eq!(lines[2], "next 4");
    assert!(lines[3].starts_with("sha256 ") && lines[3].len() == 7 + 64);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["a.leaves", "a.leaves.lock"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    drop(file);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_count_is_never_started_on_its_own() {
    let dir = dir("start");
    let path = dir.join("a.leaves");
    let keys = keys([32; 16]);
    // Opening a file that is not there creates nothing.
    let err = LeafFile::open(&path, keys.public_key()).unwrap_err();
    assert!(err.to_string().contains("does not exist"), "{err}");
    assert!(!path.exists());
    assert!(LeafFile::inspect(&path).is_err());
    // A count that exists is never started again.
    drop(LeafFile::create_at(&path, keys.public_key(), 5).unwrap());
    let err = LeafFile::create(&path, keys.public_key()).unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(LeafFile::inspect(&path).unwrap().next, 5);
    // Not a SHRINCS key.
    assert!(LeafFile::create(dir.join("b.leaves"), &[0xED; 33]).is_err());
    assert!(!dir.join("b.leaves").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every single changed byte, a byte more or less, an empty file: each is
/// refused, by `open` and by `inspect`.
#[test]
fn any_changed_byte_is_refused() {
    let dir = dir("bytes");
    let path = dir.join("a.leaves");
    let keys = keys([33; 16]);
    drop(LeafFile::create_at(&path, keys.public_key(), 17).unwrap());
    let good = std::fs::read(&path).unwrap();
    let refused = |bytes: &[u8], what: &str| {
        std::fs::write(&path, bytes).unwrap();
        assert!(LeafFile::inspect(&path).is_err(), "{what}");
        assert!(LeafFile::open(&path, keys.public_key()).is_err(), "{what}");
    };
    for at in 0..good.len() {
        for change in [0x01u8, 0x20, 0x80] {
            let mut bytes = good.clone();
            bytes[at] ^= change;
            refused(&bytes, &format!("byte {at} ^ {change:#04x}"));
        }
    }
    refused(&good[..good.len() - 1], "one byte short");
    refused(&[good.as_slice(), b"\n"].concat(), "one byte more");
    refused(b"", "empty");
    refused(&vec![b'a'; 4096], "too long");
    std::fs::write(&path, &good).unwrap();
    assert_eq!(LeafFile::inspect(&path).unwrap().next, 17);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_for_another_key_is_refused() {
    let dir = dir("other");
    let path = dir.join("a.leaves");
    let (a, b) = (keys([34; 16]), keys([35; 16]));
    drop(LeafFile::create(&path, a.public_key()).unwrap());
    let err = LeafFile::open(&path, b.public_key()).unwrap_err();
    assert!(err.to_string().contains("another public key"), "{err}");
    // And a signer for another key than its counter's is refused too.
    let file = LeafFile::open(&path, a.public_key()).unwrap();
    assert!(StatefulSigner::new(b.clone(), file).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn one_signer_at_a_time_in_one_process() {
    let dir = dir("one");
    let path = dir.join("a.leaves");
    let keys = keys([36; 16]);
    let first = LeafFile::create(&path, keys.public_key()).unwrap();
    for _ in 0..2 {
        let err = LeafFile::open(&path, keys.public_key()).unwrap_err();
        assert!(err.to_string().contains("another signer holds it"), "{err}");
    }
    // Not even to start it again.
    assert!(LeafFile::create(&path, keys.public_key()).is_err());
    drop(first);
    let second = LeafFile::open(&path, keys.public_key()).unwrap();
    assert_eq!(second.reserve(32).unwrap(), Some(0));
    drop(second);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The child of `one_signer_at_a_time_across_processes`: holds the file
/// until its standard input closes.
#[test]
#[ignore = "run by one_signer_at_a_time_across_processes"]
fn child_holds_the_file() {
    let (Ok(path), Ok(key)) = (std::env::var("LEAF_PATH"), std::env::var("LEAF_KEY")) else {
        return;
    };
    let file = LeafFile::open(&path, &hex::decode(key).unwrap()).unwrap();
    println!("HELD");
    std::io::stdout().flush().unwrap();
    let mut line = String::new();
    while std::io::stdin().read_line(&mut line).unwrap() > 0 {}
    drop(file);
}

#[test]
fn one_signer_at_a_time_across_processes() {
    let dir = dir("procs");
    let path = dir.join("a.leaves");
    let keys = keys([37; 16]);
    drop(LeafFile::create(&path, keys.public_key()).unwrap());
    let mut held = child(
        "child_holds_the_file",
        &[
            ("LEAF_PATH", path.display().to_string()),
            ("LEAF_KEY", hex::encode(keys.public_key())),
        ],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    let mut out = BufReader::new(held.stdout.take().unwrap());
    let mut line = String::new();
    while !line.contains("HELD") {
        line.clear();
        assert!(
            out.read_line(&mut line).unwrap() > 0,
            "the child ended first"
        );
    }
    let err = LeafFile::open(&path, keys.public_key()).unwrap_err();
    assert!(err.to_string().contains("another signer holds it"), "{err}");
    drop(held.stdin.take());
    assert!(held.wait().unwrap().success());
    let file = LeafFile::open(&path, keys.public_key()).unwrap();
    assert_eq!(file.next().unwrap(), 0);
    drop(file);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Once the count reaches the budget, a reservation is `None` and the file
/// is not written.
#[test]
fn a_spent_tree_writes_nothing() {
    let dir = dir("spent");
    let path = dir.join("a.leaves");
    let keys = keys([38; 16]);
    let file = LeafFile::create_at(&path, keys.public_key(), 31).unwrap();
    assert_eq!(file.reserve(32).unwrap(), Some(31));
    let before = (
        std::fs::read(&path).unwrap(),
        std::fs::metadata(&path).unwrap().modified().unwrap(),
    );
    std::thread::sleep(Duration::from_millis(20));
    for _ in 0..3 {
        assert_eq!(file.reserve(32).unwrap(), None);
    }
    assert_eq!(std::fs::read(&path).unwrap(), before.0);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        before.1
    );
    // The signer signs statelessly from here, and keeps the file as it is.
    let signer = StatefulSigner::new(keys.clone(), file).unwrap();
    let signature = signer.sign_message(b"m").unwrap();
    assert_eq!(signature, keys.sign_message(b"m").unwrap());
    assert_eq!(LeafFile::inspect(&path).unwrap().next, 32);
    drop(signer);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A count put back underneath a running signer (a backup restored, a copy
/// written over it) stops it; so does any other count than the one it
/// wrote; it stays stopped until opened again.
#[test]
fn a_count_changed_underneath_stops_the_signer() {
    let dir = dir("under");
    let path = dir.join("a.leaves");
    let keys = keys([39; 16]);
    let file = LeafFile::create(&path, keys.public_key()).unwrap();
    assert_eq!(file.reserve(32).unwrap(), Some(0));
    let backup = std::fs::read(&path).unwrap(); // next 1
    assert_eq!(file.reserve(32).unwrap(), Some(1));
    assert_eq!(file.reserve(32).unwrap(), Some(2));
    std::fs::write(&path, &backup).unwrap();
    let err = file.reserve(32).unwrap_err();
    assert!(
        err.to_string().contains("changed under this signer"),
        "{err}"
    );
    // Put right on disk, this handle still refuses: it stopped.
    let other = dir.join("b.leaves");
    drop(LeafFile::create_at(&other, keys.public_key(), 3).unwrap());
    std::fs::copy(&other, &path).unwrap();
    let err = file.reserve(32).unwrap_err();
    assert!(
        err.to_string().contains("stopped after an earlier failure"),
        "{err}"
    );
    assert!(file.next().is_err());
    drop(file);
    let file = LeafFile::open(&path, keys.public_key()).unwrap();
    assert_eq!(file.reserve(32).unwrap(), Some(3));
    // Removed underneath: stopped too.
    std::fs::remove_file(&path).unwrap();
    assert!(file.reserve(32).is_err());
    assert!(!path.exists());
    drop(file);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A write that fails stops the signer, signs nothing, and leaves the count
/// on disk as it was.
#[cfg(unix)]
#[test]
fn a_failed_write_stops_the_signer() {
    use std::os::unix::fs::PermissionsExt;
    let dir = dir("write");
    let path = dir.join("a.leaves");
    let keys = keys([40; 16]);
    let signer = StatefulSigner::new(
        keys.clone(),
        LeafFile::create(&path, keys.public_key()).unwrap(),
    )
    .unwrap();
    assert_eq!(signer.sign_message(b"m").unwrap().len(), 548);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    // A user the permissions do not stop (root) cannot run this check.
    if std::fs::write(dir.join("probe"), b"").is_ok() {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        eprintln!("skipped: this user writes to a read-only directory");
        return;
    }
    let err = signer.sign_message(b"m").unwrap_err();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(err.to_string().contains("temporary file"), "{err}");
    let err = signer.sign_message(b"m").unwrap_err();
    assert!(
        err.to_string().contains("stopped after an earlier failure"),
        "{err}"
    );
    assert_eq!(LeafFile::inspect(&path).unwrap().next, 1);
    drop(signer);
    let file = LeafFile::open(&path, keys.public_key()).unwrap();
    assert_eq!(file.reserve(32).unwrap(), Some(1));
    drop(file);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A stateful signer on a leaf file: the 32 leaves across three opens, then
/// stateless, and the file says 32.
#[test]
fn a_signer_on_a_leaf_file_uses_every_leaf_once() {
    let dir = dir("signer");
    let path = dir.join("a.leaves");
    let keys = keys([41; 16]);
    let mut seen = Vec::new();
    let mut open = |create: bool, n: usize| {
        let file = if create {
            LeafFile::create(&path, keys.public_key()).unwrap()
        } else {
            LeafFile::open(&path, keys.public_key()).unwrap()
        };
        let signer = StatefulSigner::new(keys.clone(), file).unwrap();
        for _ in 0..n {
            let signature = signer.sign_message(b"m").unwrap();
            assert!(shrincs::verify(keys.public_key(), b"m", &signature).unwrap());
            seen.push(stateful_counter(ACCOUNT_TREE, &signature));
        }
    };
    open(true, 10);
    open(false, 10);
    open(false, 14);
    let expected: Vec<Option<u64>> = (0..32).map(Some).chain([None, None]).collect();
    assert_eq!(seen, expected);
    let state: LeafFileState = LeafFile::inspect(&path).unwrap();
    assert_eq!(
        (state.public_key.as_slice(), state.next),
        (keys.public_key(), 32)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The child of `killed_signers_never_use_a_leaf_twice`: signs with the key
/// of `LEAF_SEED` on the file at `LEAF_PATH` until it is killed, printing
/// each counter once its signature exists.
#[cfg(unix)]
#[test]
#[ignore = "run by killed_signers_never_use_a_leaf_twice"]
fn child_signs_until_killed() {
    let (Ok(path), Ok(seed)) = (std::env::var("LEAF_PATH"), std::env::var("LEAF_SEED")) else {
        return;
    };
    let seed: [u8; 16] = hex::decode(seed).unwrap().try_into().unwrap();
    let keys = keys(seed);
    let signer = StatefulSigner::new(
        keys.clone(),
        LeafFile::open(&path, keys.public_key()).unwrap(),
    )
    .unwrap();
    let mut out = std::io::stdout().lock();
    // libtest has written "test child_signs_until_killed ... " with no
    // newline: end that line first.
    writeln!(out, "\nOPENED").unwrap();
    out.flush().unwrap();
    for i in 0u64.. {
        let signature = signer.sign_message(&i.to_be_bytes()).unwrap();
        match stateful_counter(ACCOUNT_TREE, &signature) {
            Some(counter) => writeln!(out, "LEAF {counter}").unwrap(),
            None => {
                writeln!(out, "STATELESS").unwrap();
                out.flush().unwrap();
                return;
            }
        }
        out.flush().unwrap();
    }
}

/// A small fixed-seed generator for kill times (xorshift64*).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n.max(1)
    }
}

/// Signing processes killed (SIGKILL) at random moments, over and over:
/// each process's leaves are inside the range the file moved through while
/// it lived, those ranges never overlap, so no leaf is ever reserved, let
/// alone used, twice; a leaf is only lost. Rounds: `SHRINCS_CRASH_ROUNDS`
/// (default 150).
#[cfg(unix)]
#[test]
fn killed_signers_never_use_a_leaf_twice() {
    let rounds: u64 = std::env::var("SHRINCS_CRASH_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(150);
    let dir = dir("crash");
    let run = |path: &Path, seed: [u8; 16], kill_after: Option<Duration>| {
        let mut proc = child(
            "child_signs_until_killed",
            &[
                ("LEAF_PATH", path.display().to_string()),
                ("LEAF_SEED", hex::encode(seed)),
            ],
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
        let started = Instant::now();
        if let Some(after) = kill_after {
            std::thread::sleep(after);
            // SIGKILL: no unwinding, no destructors, no flush.
            let _ = proc.kill();
        }
        let output = proc.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let leaves: Vec<u64> = text
            .lines()
            .filter_map(|l| l.strip_prefix("LEAF ").and_then(|n| n.parse().ok()))
            .collect();
        (
            leaves,
            text.lines().any(|l| l == "STATELESS"),
            started.elapsed(),
        )
    };

    // When a process starts signing, and how long it takes to sign through
    // a whole tree: the kill times are spread over that window (a kill
    // before it, while the key is derived, tests nothing).
    let calibrate = dir.join("calibrate.leaves");
    let k = keys([42; 16]);
    drop(LeafFile::create(&calibrate, k.public_key()).unwrap());
    let mut proc = child(
        "child_signs_until_killed",
        &[
            ("LEAF_PATH", calibrate.display().to_string()),
            ("LEAF_SEED", hex::encode([42u8; 16])),
        ],
    )
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
    .unwrap();
    let started = Instant::now();
    let (mut opened, mut spent, mut leaves) = (None, None, Vec::new());
    // Read to the end: a closed pipe would fail the child's last writes.
    for line in BufReader::new(proc.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        if line == "OPENED" {
            opened = Some(started.elapsed());
        } else if let Some(n) = line.strip_prefix("LEAF ") {
            leaves.push(n.parse::<u64>().unwrap());
        } else if line == "STATELESS" {
            spent = Some(started.elapsed());
        }
    }
    let took = spent.unwrap();
    assert!(proc.wait().unwrap().success());
    assert_eq!(leaves, (0..32).collect::<Vec<_>>());
    let opened = u64::try_from(opened.unwrap().as_micros()).unwrap() * 95 / 100;
    let span = (u64::try_from(took.as_micros()).unwrap() - opened) * 11 / 10;

    let seed_rng = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let mut rng = Rng(u64::try_from(seed_rng % u128::from(u64::MAX)).unwrap() | 1);
    let (mut key_no, mut signed, mut lost, mut killed_mid) = (0u64, 0u64, 0u64, 0u64);
    let mut path = PathBuf::new();
    let mut seed = [0u8; 16];
    let mut used: Vec<u64> = Vec::new();
    let mut next_before = 0;
    for round in 0..rounds {
        if round == 0 || next_before >= 32 {
            // A fresh key once the last one is spent.
            // A seed per key (never the calibration key's), for any number
            // of rounds.
            key_no += 1;
            seed = [0xC5; 16];
            seed[..8].copy_from_slice(&key_no.to_le_bytes());
            path = dir.join(format!("key-{key_no}.leaves"));
            let k = keys(seed);
            drop(LeafFile::create(&path, k.public_key()).unwrap());
            used.clear();
            next_before = 0;
        }
        let kill = Duration::from_micros(opened + rng.below(span));
        let (leaves, done, _) = run(&path, seed, Some(kill));
        let next_after = LeafFile::inspect(&path).unwrap().next;
        assert!(
            next_after >= next_before,
            "round {round}: the count went back"
        );
        for leaf in &leaves {
            assert!(
                (next_before..next_after).contains(leaf),
                "round {round}: leaf {leaf} outside the range {next_before}..{next_after} \
                 the file moved through (rng {:#x})",
                rng.0
            );
            assert!(
                !used.contains(leaf),
                "round {round}: leaf {leaf} used twice"
            );
            used.push(*leaf);
        }
        let n = u64::try_from(leaves.len()).unwrap();
        signed += n;
        lost += next_after - next_before - n;
        killed_mid += u64::from(!done && next_after < 32);
        next_before = next_after;
    }
    eprintln!(
        "crash test: {rounds} rounds, {key_no} keys, {signed} stateful signatures, {lost} leaves \
         lost to a kill, {killed_mid} processes killed before their tree was spent, 0 leaves \
         used twice; a process took {:?} to start signing and {took:?} to sign through a tree",
        Duration::from_micros(opened)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
