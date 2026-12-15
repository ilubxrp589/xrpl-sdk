//! LaZer's randomness and transcript: AES-256-CTR streams keyed by a seed
//! and a domain (`rng.c`, `urandom.c`, `brandom.c`), SHAKE128 (`shake128.c`)
//! and the LSB-first bit codec (`coder.c`).

use alloc::vec;
use alloc::vec::Vec;

use aes::Aes256;
use ctr::cipher::{KeyIvInit, StreamCipher};
use sha3::digest::{ExtendableOutput, Update, XofReader};
use sha3::Shake128;

use super::arith::P;
use crate::params::DEGREE;

/// LaZer's AES-256-CTR stream (`_rng_init`, `_aes256ctr_stream`): the seed
/// is the key, the counter block starts at dom (8 bytes, little-endian) and
/// eight zero bytes, and counts as one 128-bit big-endian number. The
/// stream runs on across reads.
pub(crate) struct Rng(ctr::Ctr128BE<Aes256>);

impl Rng {
    pub(crate) fn new(seed: &[u8; 32], dom: u64) -> Self {
        let mut iv = [0u8; 16];
        for (b, d) in iv.iter_mut().zip(dom.to_le_bytes()) {
            *b = d;
        }
        Self(ctr::Ctr128BE::<Aes256>::new(seed.into(), (&iv).into()))
    }

    /// The next `n` bytes of the stream.
    pub(crate) fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut out = vec![0u8; n];
        self.0.apply_keystream(&mut out);
        out
    }

    /// The next `out.len()` bytes of the stream, into `out`.
    pub(crate) fn fill(&mut self, out: &mut [u8]) {
        out.fill(0);
        self.0.apply_keystream(out);
    }
}

/// The domain of a vector's element i: dom in the high 32 bits, i in the
/// low (`union dom`).
pub(crate) fn dom2(dom: u32, i: u32) -> u64 {
    (u64::from(dom) << 32) | u64::from(i)
}

/// `bits` bits of `buf` from bit `at`, least significant first.
fn bits_at(buf: &[u8], at: usize, bits: usize) -> u64 {
    let mut v: u64 = 0;
    let mut got = 0;
    let mut pos = at;
    while got < bits {
        let byte = buf.get(pos / 8).copied().unwrap_or(0);
        let off = pos % 8;
        let take = (8 - off).min(bits - got);
        let chunk = (u64::from(byte) >> off) & ((1u64 << take) - 1);
        v |= chunk << got;
        got += take;
        pos += take;
    }
    v
}

/// n values uniform in [0, m), m < 2^bits ≤ 2⁶⁰ (`_urandom_i64`): each
/// round reads ⌈bits·left/8⌉ bytes and keeps the candidates below m.
pub(crate) fn urandom(n: usize, m: u64, bits: usize, seed: &[u8; 32], dom: u64) -> Vec<u64> {
    let mut rng = Rng::new(seed, dom);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let left = n - out.len();
        let buf = rng.bytes((bits * left).div_ceil(8));
        for i in 0..left {
            let v = bits_at(&buf, i * bits, bits);
            if v < m {
                out.push(v);
            }
        }
    }
    out
}

/// A polynomial uniform modulo m (`_poly_urandom`).
pub(crate) fn upoly(m: u64, bits: usize, seed: &[u8; 32], dom: u64) -> P {
    let mut out = [0u64; DEGREE];
    for (o, v) in out.iter_mut().zip(urandom(DEGREE, m, bits, seed, dom)) {
        *o = v;
    }
    out
}

/// n values in {−1, 0, 1} (`_brandom` with k = 1): bit i less bit n + i.
pub(crate) fn brandom(n: usize, seed: &[u8; 32], dom: u64) -> Vec<i8> {
    let buf = Rng::new(seed, dom).bytes((2 * n).div_ceil(8));
    let bit = |i: usize| -> i8 {
        let byte = buf.get(i / 8).copied().unwrap_or(0);
        i8::from((byte >> (i % 8)) & 1 == 1)
    };
    (0..n).map(|i| bit(i) - bit(n + i)).collect()
}

/// The challenge of a seed (`_intvec_urandom_autostable`, ω = 8, 5 bits):
/// 32 values in [−8, 8], then 0, then the first 31 again negated and
/// mirrored, so that σ(c) = c.
pub(crate) fn challenge(seed: &[u8; 32]) -> [i64; DEGREE] {
    let half = urandom(DEGREE / 2, 17, 5, seed, 0);
    let mut out = [0i64; DEGREE];
    let (low, high) = out.split_at_mut(DEGREE / 2);
    for (o, &v) in low.iter_mut().zip(&half) {
        // v < 17.
        #[allow(clippy::cast_possible_wrap)]
        let v = v as i64;
        *o = v - 8;
    }
    // out[32] = 0; out[32 + j] = −out[32 − j] for j = 1..31.
    for (o, &l) in high.iter_mut().skip(1).zip(low.iter().rev()) {
        *o = -l;
    }
    out
}

/// SHAKE128 over parts, 32 bytes out.
pub(crate) fn shake(h: Shake128) -> [u8; 32] {
    let mut out = [0u8; 32];
    h.finalize_xof().read(&mut out);
    out
}

/// A SHAKE128 state that has absorbed the parts.
pub(crate) fn absorb(parts: &[&[u8]]) -> Shake128 {
    let mut h = Shake128::default();
    for p in parts {
        h.update(p);
    }
    h
}

/// The bit writer of `coder.c`: values LSB first, then `end`, a one bit and
/// zeros to the byte.
#[derive(Default)]
pub(crate) struct Writer {
    pub(crate) buf: Vec<u8>,
    bit: usize,
}

impl Writer {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The low `bits` bits of v.
    pub(crate) fn put(&mut self, v: u64, bits: usize) {
        let mut left = bits;
        let mut v = v;
        while left > 0 {
            if self.bit == 0 {
                self.buf.push(0);
            }
            let take = (8 - self.bit).min(left);
            let chunk = v & ((1u64 << take) - 1);
            if let Some(last) = self.buf.last_mut() {
                // chunk < 2^take ≤ 2⁸ − its shift.
                #[allow(clippy::cast_possible_truncation)]
                let byte = (chunk << self.bit) as u8;
                *last |= byte;
            }
            self.bit = (self.bit + take) % 8;
            v >>= take;
            left -= take;
        }
    }

    /// One bit.
    pub(crate) fn bit(&mut self, b: bool) {
        self.put(u64::from(b), 1);
    }

    /// Polynomials with coefficients in [0, 2^bits) (`coder_enc_urandom3`).
    pub(crate) fn polys(&mut self, polys: &[P], bits: usize) {
        for p in polys {
            for &c in p {
                self.put(c, bits);
            }
        }
    }

    /// The end mark (`coder_enc_end`), and the bytes.
    pub(crate) fn end(mut self) -> Vec<u8> {
        self.bit(true);
        self.buf
    }

    /// The bytes so far (whole bytes: every prefix this crate hashes ends
    /// on a byte).
    pub(crate) fn bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// The bit reader of `coder.c` over a proof of `len` bytes. A read past the
/// end fails: the C reads on into its 0x55 padding, and any such read leaves
/// it at an offset past `len`, which its wrapper refuses.
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub(crate) fn bit(&mut self) -> Option<bool> {
        let byte = *self.buf.get(self.pos / 8)?;
        let b = (byte >> (self.pos % 8)) & 1 == 1;
        self.pos += 1;
        Some(b)
    }

    pub(crate) fn get(&mut self, bits: usize) -> Option<u64> {
        if self.pos + bits > self.buf.len() * 8 {
            return None;
        }
        let v = bits_at(self.buf, self.pos, bits);
        self.pos += bits;
        Some(v)
    }

    /// The end mark: a one, then zeros to the end of its byte
    /// (`coder_dec_end`); then the offset in bytes.
    pub(crate) fn end(mut self) -> Option<usize> {
        if !self.bit()? {
            return None;
        }
        while !self.pos.is_multiple_of(8) {
            if self.bit()? {
                return None;
            }
        }
        Some(self.pos / 8)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::indexing_slicing, clippy::unwrap_used)]
    use super::*;

    #[test]
    fn writer_and_reader_agree() {
        let mut w = Writer::new();
        w.put(0b101, 3);
        w.put(0x3FF_FFFF_FFFF, 44);
        w.put(5, 5);
        let bytes = w.end();
        let mut r = Reader::new(&bytes);
        assert_eq!(r.get(3), Some(0b101));
        assert_eq!(r.get(44), Some(0x3FF_FFFF_FFFF));
        assert_eq!(r.get(5), Some(5));
        assert_eq!(r.end(), Some(bytes.len()));
    }

    #[test]
    fn the_challenge_is_stable_under_sigma() {
        let c = challenge(&[3; 32]);
        assert_eq!(c[32], 0);
        for i in 1..64 {
            assert_eq!(c[i], -c[64 - i]);
        }
        assert!(c.iter().all(|&x| (-8..=8).contains(&x)));
    }
}
