//! A test-only oracle for the UOV port (`halcyon-xrpl-uov`): pqov `fac2ec1`'s reference C
//! (OV-Ip, compressed public key), the code `xrpld` runs on a CPU without
//! AVX2, compiled by `build.rs`. Safe wrappers over the C entry points of
//! `csrc/oracle_shim.c`; every call holds one lock, because the shim hands
//! `ov_sign` its salt through a global.

use std::sync::Mutex;

/// Bytes of a compressed public key (`cpk_t`).
pub const PUBLIC_KEY_LEN: usize = 46_591;
/// Bytes of an expanded secret key (`sk_t`).
pub const SECRET_KEY_LEN: usize = 278_087;
/// Bytes of an expanded public key (`pk_t`).
pub const EXPANDED_PUBLIC_KEY_LEN: usize = 321_300;
/// Bytes of a signature.
pub const SIGNATURE_LEN: usize = 135;

mod ffi {
    extern "C" {
        pub fn oracle_cpk_bytes() -> i32;
        pub fn oracle_sk_bytes() -> i32;
        pub fn oracle_pk_bytes() -> i32;
        pub fn oracle_signature_bytes() -> i32;
        pub fn oracle_keypair(cpk: *mut u8, sk: *mut u8, seed: *const u8) -> i32;
        pub fn oracle_expand_sk(sk: *mut u8, seed: *const u8) -> i32;
        pub fn oracle_expand_pk(pk: *mut u8, cpk: *const u8) -> i32;
        pub fn oracle_sign(
            signature: *mut u8,
            sk: *const u8,
            message: *const u8,
            mlen: usize,
            salt: *const u8,
        ) -> i32;
        pub fn oracle_verify(
            message: *const u8,
            mlen: usize,
            signature: *const u8,
            cpk: *const u8,
        ) -> i32;
    }
}

static LOCK: Mutex<()> = Mutex::new(());

fn locked<R>(f: impl FnOnce() -> R) -> R {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    f()
}

/// The sizes pqov was compiled with: (cpk, sk, pk, signature).
pub fn sizes() -> (usize, usize, usize, usize) {
    // SAFETY: the functions take no arguments and return constants.
    let s = unsafe {
        (
            ffi::oracle_cpk_bytes(),
            ffi::oracle_sk_bytes(),
            ffi::oracle_pk_bytes(),
            ffi::oracle_signature_bytes(),
        )
    };
    let u = |v: i32| usize::try_from(v).expect("a size is positive");
    (u(s.0), u(s.1), u(s.2), u(s.3))
}

/// `generate_keypair_pkc`: the compressed public key and the expanded secret
/// key of a 32-byte seed.
pub fn keypair(seed: &[u8; 32]) -> (Vec<u8>, Vec<u8>) {
    let mut cpk = vec![0u8; PUBLIC_KEY_LEN];
    let mut sk = vec![0u8; SECRET_KEY_LEN];
    // SAFETY: the buffers have the sizes pqov writes (checked by `sizes` in
    // the tests); seed is 32 bytes (LEN_SKSEED).
    let r =
        locked(|| unsafe { ffi::oracle_keypair(cpk.as_mut_ptr(), sk.as_mut_ptr(), seed.as_ptr()) });
    assert_eq!(r, 0, "generate_keypair_pkc failed");
    (cpk, sk)
}

/// `expand_sk`: the expanded secret key of a 32-byte seed.
pub fn expand_sk(seed: &[u8; 32]) -> Vec<u8> {
    let mut sk = vec![0u8; SECRET_KEY_LEN];
    // SAFETY: as in `keypair`.
    let r = locked(|| unsafe { ffi::oracle_expand_sk(sk.as_mut_ptr(), seed.as_ptr()) });
    assert_eq!(r, 0, "expand_sk failed");
    sk
}

/// `expand_pk`: P1 ‖ P2 ‖ P3 of a compressed public key.
pub fn expand_pk(cpk: &[u8]) -> Vec<u8> {
    assert_eq!(cpk.len(), PUBLIC_KEY_LEN);
    let mut pk = vec![0u8; EXPANDED_PUBLIC_KEY_LEN];
    // SAFETY: cpk is a whole cpk_t; pk has pk_t's size.
    let r = locked(|| unsafe { ffi::oracle_expand_pk(pk.as_mut_ptr(), cpk.as_ptr()) });
    assert_eq!(r, 0, "expand_pk failed");
    pk
}

/// `ov_sign` with an expanded secret key, `randombytes` giving it `salt`;
/// `None` if pqov finds no solvable system.
pub fn sign(sk: &[u8], message: &[u8], salt: &[u8; 16]) -> Option<Vec<u8>> {
    assert_eq!(sk.len(), SECRET_KEY_LEN);
    let mut signature = vec![0u8; SIGNATURE_LEN];
    // SAFETY: sk is a whole sk_t; the message pointer and length agree;
    // salt is 16 bytes (_SALT_BYTE).
    let r = locked(|| unsafe {
        ffi::oracle_sign(
            signature.as_mut_ptr(),
            sk.as_ptr(),
            message.as_ptr(),
            message.len(),
            salt.as_ptr(),
        )
    });
    (r == 0).then_some(signature)
}

/// `ov_expand_and_verify`: whether `signature` (exactly 135 bytes, as
/// `xrpld` requires before it calls pqov) verifies.
pub fn verify(cpk: &[u8], message: &[u8], signature: &[u8]) -> bool {
    assert_eq!(cpk.len(), PUBLIC_KEY_LEN);
    if signature.len() != SIGNATURE_LEN {
        return false;
    }
    // SAFETY: cpk is a whole cpk_t, signature 135 bytes, the message pointer
    // and length agree.
    let r = locked(|| unsafe {
        ffi::oracle_verify(
            message.as_ptr(),
            message.len(),
            signature.as_ptr(),
            cpk.as_ptr(),
        )
    });
    r == 0
}
