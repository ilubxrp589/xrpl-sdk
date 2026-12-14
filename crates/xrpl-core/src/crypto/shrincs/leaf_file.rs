//! [`LeafFile`]: a SHRINCS leaf counter kept in a file (the
//! `shrincs-leaf-file` feature).

use super::leaves::LeafCounter;
use super::{is_public_key, PUBLIC_KEY_LEN};
use crate::CoreError;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The first line of every leaf file.
const MAGIC: &str = "xrpl-shrincs-leaves v1";

/// A leaf file is about 200 bytes; anything much larger is not one.
const MAX_FILE_LEN: u64 = 1024;

/// What a leaf file says, read without taking its lock
/// ([`LeafFile::inspect`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LeafFileState {
    /// The 49-byte public key it counts for.
    pub public_key: Vec<u8>,
    /// The next counter value it will reserve: how many it has reserved.
    pub next: u64,
}

/// A [`LeafCounter`] kept in a file: the count of a SHRINCS key's stateful
/// leaves, on disk before each signature exists, and held by one signer at
/// a time.
///
/// The file is four lines of text, checked whole each time it is read:
///
/// ```text
/// xrpl-shrincs-leaves v1
/// public_key F7…(98 hex digits)
/// next 3
/// sha256 …(of the three lines above)
/// ```
///
/// What it guarantees, and how:
///
/// * **A reserved value is on disk before it is used.**
///   [`reserve`](LeafCounter::reserve) writes the new count to `<file>.tmp`,
///   flushes it to disk (`fsync`), renames it over the file, flushes the
///   directory (on Unix; on Windows the renamed file itself), reads it back,
///   and only then returns the value. A crash at any point leaves the old
///   count or the new one, both safe: the leaf in between is lost, never
///   reused.
/// * **One signer at a time.** Opening the file takes an exclusive lock on
///   `<file>.lock` (`flock` on Unix, `LockFileEx` on Windows), held until
///   the `LeafFile` is dropped or the process ends, a crash included. A
///   second open, in this process or another, is refused. The lock file is
///   never deleted; deleting it by hand while a signer runs would let a
///   second one in.
/// * **No guessing.** A missing file, an unreadable one, a single changed
///   byte, a file for another key, or a count on disk that is not the one
///   this signer last wrote, is an error, and nothing is signed. A failed
///   write poisons the `LeafFile`: every later reservation fails until the
///   file is opened again. A count is only ever started by
///   [`create`](Self::create), never on its own.
///
/// What it cannot guarantee, and must not be done:
///
/// * a copy of the file in use elsewhere, or a backup of it restored: the
///   old count would sign with leaves already used;
/// * the same seed signing statefully on two machines, each with its own
///   file;
/// * a file system whose locks or `fsync` do not hold (some network file
///   systems): keep the file on a local disk.
///
/// When in doubt about any of these, sign statelessly (the key's
/// [`Keypair`](crate::crypto::Keypair)), or start a new count past every
/// leaf the ledger shows the key has used
/// ([`stateful_counter`](super::stateful_counter), then
/// [`create_at`](Self::create_at)).
///
/// ```
/// use xrpl_core::crypto::shrincs::{LeafCounter, LeafFile, StatefulSigner};
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
///
/// let dir = std::env::temp_dir().join(format!("leaf-file-doc-{}", std::process::id()));
/// std::fs::create_dir_all(&dir).unwrap();
/// let path = dir.join("account.leaves");
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Shrincs))?;
/// let file = LeafFile::create(&path, keys.public_key())?;
/// // One signer at a time: a second open is refused while this one lives.
/// assert!(LeafFile::open(&path, keys.public_key()).is_err());
///
/// let signer = StatefulSigner::new(keys.clone(), file)?;
/// assert_eq!(signer.sign_message(b"signing data")?.len(), 548);
/// assert_eq!(signer.sign_message(b"signing data")?.len(), 564);
/// drop(signer);
///
/// // The count is on disk: opened again, it goes on from 2.
/// let file = LeafFile::open(&path, keys.public_key())?;
/// assert_eq!(file.next()?, 2);
/// # drop(file);
/// # std::fs::remove_dir_all(&dir).unwrap();
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug)]
pub struct LeafFile {
    path: PathBuf,
    public_key: Vec<u8>,
    state: Mutex<State>,
    /// `<file>.lock`, locked; closing it releases the lock.
    _lock: File,
}

#[derive(Debug)]
struct State {
    next: u64,
    /// Why this handle stopped reserving, after a failed write or check.
    poisoned: Option<String>,
}

fn failed(path: &Path, what: impl core::fmt::Display) -> CoreError {
    CoreError::SigningKeyFailed(format!("SHRINCS leaf file {}: {what}", path.display()).into())
}

/// `path` with `suffix` appended to its file name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The file's whole text for a key and a count.
fn render(public_key: &[u8], next: u64) -> String {
    let body = format!(
        "{MAGIC}\npublic_key {}\nnext {next}\n",
        hex::encode_upper(public_key)
    );
    let sum = hex::encode(Sha256::digest(body.as_bytes()));
    format!("{body}sha256 {sum}\n")
}

/// Read and check the file whole: it must be exactly what [`render`] writes
/// for the key and count it names.
fn read_state(path: &Path) -> Result<LeafFileState, CoreError> {
    let file = File::open(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => failed(
            path,
            "does not exist (a count is only started by LeafFile::create; never start one for a \
             key that has signed statefully before without knowing its highest counter)",
        ),
        _ => failed(path, format_args!("cannot be read: {e}")),
    })?;
    let mut text = String::new();
    file.take(MAX_FILE_LEN + 1)
        .read_to_string(&mut text)
        .map_err(|e| failed(path, format_args!("cannot be read: {e}")))?;
    let bad = |why: &str| failed(path, format_args!("is not a valid leaf file ({why})"));
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > MAX_FILE_LEN {
        return Err(bad("too long"));
    }
    let mut lines = text.split('\n');
    if lines.next() != Some(MAGIC) {
        return Err(bad("its first line is not the format's"));
    }
    let public_key = lines
        .next()
        .and_then(|l| l.strip_prefix("public_key "))
        .and_then(|h| hex::decode(h).ok())
        .filter(|k| is_public_key(k))
        .ok_or_else(|| bad("no SHRINCS public key on its second line"))?;
    let next = lines
        .next()
        .and_then(|l| l.strip_prefix("next "))
        .and_then(|n| n.parse::<u64>().ok())
        .ok_or_else(|| bad("no count on its third line"))?;
    // Byte for byte what this key and count give, checksum included: any
    // other text, however close, is refused.
    if text != render(&public_key, next) {
        return Err(bad("its checksum or its form does not match its contents"));
    }
    Ok(LeafFileState { public_key, next })
}

/// Write the count durably: a flushed temporary file, renamed over the file,
/// then the rename flushed.
fn write_state(path: &Path, public_key: &[u8], next: u64) -> Result<(), CoreError> {
    let io = |what: &str, e: std::io::Error| failed(path, format_args!("{what}: {e}"));
    let tmp = beside(path, ".tmp");
    {
        let mut file = private_options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
            .map_err(|e| io("cannot write its temporary file", e))?;
        file.write_all(render(public_key, next).as_bytes())
            .map_err(|e| io("cannot write its temporary file", e))?;
        file.sync_all()
            .map_err(|e| io("cannot flush its temporary file to disk", e))?;
    }
    fs::rename(&tmp, path).map_err(|e| io("cannot replace it", e))?;
    sync_rename(path).map_err(|e| io("cannot flush the replacement to disk", e))?;
    Ok(())
}

/// Make the rename itself durable: the directory's entry on Unix.
#[cfg(unix)]
fn sync_rename(path: &Path) -> std::io::Result<()> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    File::open(dir)?.sync_all()
}

/// Make the rename itself durable: on Windows, the renamed file flushed
/// (`FlushFileBuffers`, which needs write access).
#[cfg(windows)]
fn sync_rename(path: &Path) -> std::io::Result<()> {
    OpenOptions::new().write(true).open(path)?.sync_all()
}

/// Options for a file only its owner reads and writes (on Unix).
fn private_options() -> OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = OpenOptions::new();
        options.mode(0o600);
        options
    }
    #[cfg(not(unix))]
    OpenOptions::new()
}

/// Take `<file>.lock`'s exclusive lock without waiting.
fn take_lock(path: &Path) -> Result<File, CoreError> {
    let lock_path = beside(path, ".lock");
    let lock = private_options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| failed(path, format_args!("cannot open its lock file: {e}")))?;
    match fs4::FileExt::try_lock(&lock) {
        Ok(()) => Ok(lock),
        Err(fs4::TryLockError::WouldBlock) => Err(failed(
            path,
            "another signer holds it (its lock file is locked): one signer per key at a time",
        )),
        Err(fs4::TryLockError::Error(e)) => {
            Err(failed(path, format_args!("cannot lock its lock file: {e}")))
        }
    }
}

fn check_key(public_key: &[u8]) -> Result<(), CoreError> {
    if is_public_key(public_key) {
        Ok(())
    } else {
        Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        })
    }
}

impl LeafFile {
    /// Start the count of a key that has never signed statefully, with this
    /// SDK or any other tool: a new file at `path`, count 0, locked by the
    /// `LeafFile` returned. (xrpl.js's `Wallet` signs a SHRINCS key's first
    /// transaction at counter 0: a seed that has signed there has used leaf
    /// 0 at least; start past it with [`create_at`](Self::create_at).)
    ///
    /// # Errors
    ///
    /// If `public_key` is not a SHRINCS public key, if the file already
    /// exists (open it instead: starting over would reuse leaves), if
    /// another signer holds its lock, or if it cannot be written durably.
    pub fn create(path: impl AsRef<Path>, public_key: &[u8]) -> Result<Self, CoreError> {
        Self::create_at(path, public_key, 0)
    }

    /// Start a count at `next`: for a key whose earlier counters are known
    /// to be used (from the ledger, with
    /// [`stateful_counter`](super::stateful_counter)), with nothing else
    /// counting for it. Otherwise as [`create`](Self::create).
    ///
    /// # Errors
    ///
    /// As [`create`](Self::create).
    pub fn create_at(
        path: impl AsRef<Path>,
        public_key: &[u8],
        next: u64,
    ) -> Result<Self, CoreError> {
        let path = path.as_ref();
        check_key(public_key)?;
        let lock = take_lock(path)?;
        match fs::symlink_metadata(path) {
            Ok(_) => {
                return Err(failed(
                    path,
                    "already exists: open it; starting its count again would reuse leaves",
                ))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(failed(path, format_args!("cannot be checked: {e}"))),
        }
        write_state(path, public_key, next)?;
        let back = read_state(path)?;
        if back.public_key != public_key || back.next != next {
            return Err(failed(path, "reads back other than it was written"));
        }
        Ok(Self {
            path: path.to_path_buf(),
            public_key: public_key.to_vec(),
            state: Mutex::new(State {
                next,
                poisoned: None,
            }),
            _lock: lock,
        })
    }

    /// Open the count of `public_key` at `path` and hold it: no other
    /// signer can open it until this `LeafFile` is dropped.
    ///
    /// # Errors
    ///
    /// If another signer holds it, if it does not exist, or if it is not a
    /// valid leaf file for `public_key`.
    pub fn open(path: impl AsRef<Path>, public_key: &[u8]) -> Result<Self, CoreError> {
        let path = path.as_ref();
        check_key(public_key)?;
        let lock = take_lock(path)?;
        let state = read_state(path)?;
        if state.public_key != public_key {
            return Err(failed(
                path,
                "counts for another public key than the one given",
            ));
        }
        Ok(Self {
            path: path.to_path_buf(),
            public_key: public_key.to_vec(),
            state: Mutex::new(State {
                next: state.next,
                poisoned: None,
            }),
            _lock: lock,
        })
    }

    /// What the file at `path` says, read and checked without taking its
    /// lock (a signer may hold it and move it on at any moment): for
    /// display, or to learn whose count it is before [`open`](Self::open).
    ///
    /// # Errors
    ///
    /// If it does not exist or is not a valid leaf file.
    pub fn inspect(path: impl AsRef<Path>) -> Result<LeafFileState, CoreError> {
        read_state(path.as_ref())
    }

    /// The file's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn state(&self) -> Result<std::sync::MutexGuard<'_, State>, CoreError> {
        let state = self
            .state
            .lock()
            .map_err(|_| failed(&self.path, "a signature panicked while holding its count"))?;
        if let Some(why) = &state.poisoned {
            return Err(failed(
                &self.path,
                format_args!("stopped after an earlier failure ({why}); open it again"),
            ));
        }
        Ok(state)
    }
}

impl LeafCounter for LeafFile {
    fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    fn reserve(&self, budget: u64) -> Result<Option<u64>, CoreError> {
        let mut state = self.state()?;
        // The disk must still say what this signer last wrote.
        let poison = |state: &mut State, e: CoreError| {
            state.poisoned = Some(e.to_string());
            e
        };
        match read_state(&self.path) {
            Ok(disk) if disk.public_key == self.public_key && disk.next == state.next => {}
            Ok(disk) => {
                let e = failed(
                    &self.path,
                    format_args!(
                        "changed under this signer: it says {} where this signer wrote {}",
                        disk.next, state.next
                    ),
                );
                return Err(poison(&mut state, e));
            }
            Err(e) => return Err(poison(&mut state, e)),
        }
        if state.next >= budget {
            return Ok(None);
        }
        let used = state.next;
        // `used` < `budget` ≤ u64::MAX, so this cannot overflow.
        let next = used + 1;
        let written = write_state(&self.path, &self.public_key, next).and_then(|()| {
            let back = read_state(&self.path)?;
            if back.public_key == self.public_key && back.next == next {
                Ok(())
            } else {
                Err(failed(&self.path, "reads back other than it was written"))
            }
        });
        if let Err(e) = written {
            return Err(poison(&mut state, e));
        }
        state.next = next;
        Ok(Some(used))
    }

    fn next(&self) -> Result<u64, CoreError> {
        Ok(self.state()?.next)
    }
}
