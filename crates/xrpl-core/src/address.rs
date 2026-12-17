//! Classic addresses (`r…`), X-addresses (XLS-5d: an address with its
//! destination tag) and seeds (`s…`): base58check with the XRP Ledger's
//! alphabet, as `rippled` encodes them.

use crate::types::AccountId;
use crate::CoreError;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[cfg(not(feature = "std"))]
use alloc::{
    string::{String, ToString},
    vec::Vec,
};

/// XRPL-specific Base58 alphabet (NOT Bitcoin's alphabet).
const XRPL_ALPHABET: &[u8; 58] = b"rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz";

/// Reverse lookup table: ASCII byte -> base58 digit value (255 = invalid).
/// SAFETY: All bytes in XRPL_ALPHABET are ASCII (< 128), so indexing into a [u8; 128] is safe.
/// The index `i` ranges 0..58, so XRPL_ALPHABET[i] is always in bounds.
/// This runs in a const context where `.get()` is not available.
#[allow(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "const context: i < 58 and every alphabet byte < 128"
)]
const DECODE_TABLE: [u8; 128] = {
    let mut table = [255u8; 128];
    let mut i = 0;
    while i < 58 {
        table[XRPL_ALPHABET[i] as usize] = i as u8;
        i += 1;
    }
    table
};

/// Double-SHA256 checksum: first 4 bytes of SHA256(SHA256(data)).
fn checksum(data: &[u8]) -> [u8; 4] {
    let first = Sha256::digest(data);
    let second: [u8; 32] = Sha256::digest(first).into();
    // SHA256 always produces 32 bytes, so [0..4] is always valid.
    [second[0], second[1], second[2], second[3]]
}

/// Base58-encode raw bytes (no checksum, no prefix).
fn base58_encode(data: &[u8]) -> String {
    base58_encode_with(data, &mut Vec::new())
}

/// [`base58_encode`] with the caller's buffer for the base58 digits (a
/// buffer wiped on drop, with room for every digit, when `data` is secret).
fn base58_encode_with(data: &[u8], digits: &mut Vec<u8>) -> String {
    if data.is_empty() {
        return String::new();
    }

    // Count leading zeros
    let leading_zeros = data.iter().take_while(|&&b| b == 0).count();

    // Convert bytes to base58 using big-number division
    for &byte in data {
        let mut carry = byte as u32;
        for digit in digits.iter_mut() {
            carry += (*digit as u32) * 256;
            *digit = (carry % 58) as u8;
            carry /= 58;
        }
        while carry > 0 {
            digits.push((carry % 58) as u8);
            carry /= 58;
        }
    }

    // Reverse and convert to characters
    // SAFETY: XRPL_ALPHABET has 58 entries; index 0 always exists.
    let zero_char = *XRPL_ALPHABET.first().unwrap_or(&b'r');
    let mut result = String::with_capacity(leading_zeros + digits.len());
    for _ in 0..leading_zeros {
        result.push(zero_char as char);
    }
    for &d in digits.iter().rev() {
        // d is always < 58 (result of % 58 arithmetic), so .get() always succeeds
        let ch = XRPL_ALPHABET.get(d as usize).copied().unwrap_or(b'?');
        result.push(ch as char);
    }

    result
}

/// Base58-decode string to raw bytes.
/// The longest base58 string decoded (every XRPL base58 value — address,
/// X-address, seed, public key — is far shorter). Decoding takes time
/// quadratic in the length, so a server cannot make an "address" in a
/// response cost minutes of CPU.
const MAX_BASE58_LEN: usize = 128;

fn base58_decode(s: &str) -> Result<Vec<u8>, CoreError> {
    base58_decode_with(s, MAX_BASE58_LEN, &mut Vec::with_capacity(s.len()))
}

/// [`base58_decode`] of at most `max_len` characters, with the caller's
/// buffer for the bytes as they are built (a buffer wiped on drop, with
/// room for `s.len()` bytes, when the string is secret).
fn base58_decode_with(s: &str, max_len: usize, bytes: &mut Vec<u8>) -> Result<Vec<u8>, CoreError> {
    if s.is_empty() {
        return Ok(Vec::new());
    }
    if s.len() > max_len {
        return Err(CoreError::InvalidBase58(format!(
            "longer than {max_len} characters"
        )));
    }

    // Count leading 'r' (base58 zero character)
    let zero_char = *XRPL_ALPHABET.first().unwrap_or(&b'r');
    let leading_zeros = s.chars().take_while(|&c| c == zero_char as char).count();

    // Convert from base58 to bytes (each character carries under 6 bits, so
    // the bytes never outnumber the characters: one allocation).
    for c in s.chars() {
        if c as u32 >= 128 {
            return Err(CoreError::InvalidBase58(format!("invalid character: {c}")));
        }
        let digit = *DECODE_TABLE.get(c as usize).unwrap_or(&255);
        if digit == 255 {
            return Err(CoreError::InvalidBase58(format!("invalid character: {c}")));
        }

        let mut carry = digit as u32;
        for byte in bytes.iter_mut() {
            carry += (*byte as u32) * 58;
            *byte = (carry & 0xFF) as u8;
            carry >>= 8;
        }
        while carry > 0 {
            bytes.push((carry & 0xFF) as u8);
            carry >>= 8;
        }
    }

    // Add leading zeros
    let mut result = Vec::with_capacity(leading_zeros + bytes.len());
    result.resize(leading_zeros, 0);
    result.extend(bytes.iter().rev());
    Ok(result)
}

/// Encode a 20-byte account ID to a classic address with base58check.
/// Prefix: `0x00`, checksum appended.
///
/// ```
/// use xrpl_core::address::encode_account_id;
///
/// let mut account_id = [0u8; 20];
/// hex::decode_to_slice("B5F762798A53D543A014CAF8B297CFF8F2F937E8", &mut account_id)?;
/// assert_eq!(encode_account_id(&account_id), "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
/// # Ok::<(), hex::FromHexError>(())
/// ```
pub fn encode_account_id(bytes: &[u8; 20]) -> String {
    let mut payload = Vec::with_capacity(25);
    payload.push(0x00); // account ID prefix
    payload.extend_from_slice(bytes);
    let cksum = checksum(&payload);
    payload.extend_from_slice(&cksum);
    base58_encode(&payload)
}

/// Decode a classic address to a 20-byte account ID.
/// Validates prefix `0x00` and checksum.
///
/// ```
/// use xrpl_core::address::decode_account_id;
///
/// let account_id = decode_account_id("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
/// assert_eq!(hex::encode_upper(account_id), "B5F762798A53D543A014CAF8B297CFF8F2F937E8");
/// // A typo breaks the checksum.
/// assert!(decode_account_id("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTx").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidBase58`] for a character outside the XRPL alphabet
/// or a string over 128 characters; [`CoreError::InvalidAddress`] if it
/// does not decode to 25 bytes or the prefix is not `0x00`;
/// [`CoreError::InvalidChecksum`] if the checksum does not match.
pub fn decode_account_id(addr: &str) -> Result<[u8; 20], CoreError> {
    let decoded = base58_decode(addr)?;

    // Expected: 1 byte prefix + 20 bytes payload + 4 bytes checksum = 25 bytes
    if decoded.len() != 25 {
        return Err(CoreError::InvalidAddress(format!(
            "expected 25 bytes, got {}",
            decoded.len()
        )));
    }

    // Convert to fixed-size array — length was already checked to be 25
    let decoded: [u8; 25] = decoded
        .try_into()
        .map_err(|_| CoreError::InvalidAddress("expected 25 bytes".to_string()))?;

    if decoded[0] != 0x00 {
        return Err(CoreError::InvalidAddress(format!(
            "expected prefix 0x00, got 0x{:02X}",
            decoded[0]
        )));
    }

    let payload = &decoded[..21];
    let expected_checksum = checksum(payload);
    let actual_checksum: [u8; 4] = [decoded[21], decoded[22], decoded[23], decoded[24]];

    if expected_checksum.ct_eq(&actual_checksum).unwrap_u8() != 1 {
        return Err(CoreError::InvalidChecksum {
            expected: expected_checksum,
            got: actual_checksum,
        });
    }

    let mut result = [0u8; 20];
    result.copy_from_slice(&decoded[1..21]);
    Ok(result)
}

/// X-address prefixes (XLS-5d): mainnet addresses start with "X", testnet with "T".
const X_ADDRESS_MAIN: [u8; 2] = [0x05, 0x44];
const X_ADDRESS_TEST: [u8; 2] = [0x04, 0x93];

/// Encode an account ID and optional tag as an X-address (XLS-5d): prefix,
/// account ID, flag (1 = tag present), the tag as 4 little-endian bytes,
/// 4 reserved zero bytes (64-bit tags), then the base58check checksum.
///
/// ```
/// use xrpl_core::address::{decode_account_id, decode_x_address, encode_x_address};
///
/// let account_id = decode_account_id("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
/// let mainnet = encode_x_address(&account_id, Some(12345), false);
/// assert!(mainnet.starts_with('X'));
/// assert!(encode_x_address(&account_id, Some(12345), true).starts_with('T'));
/// assert_eq!(decode_x_address(&mainnet)?.tag, Some(12345));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
pub fn encode_x_address(account_id: &[u8; 20], tag: Option<u32>, test: bool) -> String {
    let mut payload = Vec::with_capacity(35);
    payload.extend_from_slice(if test {
        &X_ADDRESS_TEST
    } else {
        &X_ADDRESS_MAIN
    });
    payload.extend_from_slice(account_id);
    payload.push(u8::from(tag.is_some()));
    payload.extend_from_slice(&tag.unwrap_or(0).to_le_bytes());
    payload.extend_from_slice(&[0; 4]);
    let cksum = checksum(&payload);
    payload.extend_from_slice(&cksum);
    base58_encode(&payload)
}

/// An X-address (XLS-5d) taken apart: the account, the destination tag it
/// carries (if any) and whether it is for a test network (`T…`) or mainnet
/// (`X…`). Read from text by [`decode_x_address`] (or `parse`), written back
/// by `Display`.
///
/// ```
/// use xrpl_core::address::{classic_to_x_address, decode_x_address};
///
/// let x = classic_to_x_address("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", Some(12345), false)?;
/// let decoded = decode_x_address(&x)?;
/// assert_eq!(decoded.classic_address(), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
/// assert_eq!(decoded.tag, Some(12345));
/// assert!(!decoded.test_network);
/// assert_eq!(decoded.to_string(), x);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct XAddress {
    /// The account.
    pub account_id: AccountId,
    /// The destination tag the address carries, if any.
    pub tag: Option<u32>,
    /// Whether the address is for a test network (`T…`) rather than mainnet
    /// (`X…`).
    pub test_network: bool,
}

impl XAddress {
    /// An X-address for `account_id`, with `tag`, for a test network or
    /// mainnet.
    ///
    /// ```
    /// use xrpl_core::address::XAddress;
    /// use xrpl_core::types::AccountId;
    ///
    /// let account = AccountId::from_address("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// let x = XAddress::new(account, Some(7), true);
    /// let text = x.to_string();
    /// assert!(text.starts_with('T'));
    /// assert_eq!(text.parse::<XAddress>()?, x);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn new(account_id: AccountId, tag: Option<u32>, test_network: bool) -> Self {
        XAddress {
            account_id,
            tag,
            test_network,
        }
    }

    /// The account's classic address (`r…`).
    ///
    /// ```
    /// use xrpl_core::address::{classic_to_x_address, XAddress};
    ///
    /// let x: XAddress = classic_to_x_address("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", None, false)?.parse()?;
    /// assert_eq!(x.classic_address(), "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn classic_address(&self) -> String {
        encode_account_id(&self.account_id.0)
    }
}

impl core::fmt::Display for XAddress {
    /// The X-address (`X…` or `T…`).
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&encode_x_address(
            &self.account_id.0,
            self.tag,
            self.test_network,
        ))
    }
}

impl core::str::FromStr for XAddress {
    type Err = CoreError;

    /// As [`decode_x_address`].
    fn from_str(s: &str) -> Result<Self, CoreError> {
        decode_x_address(s)
    }
}

/// Decode an X-address. Rejects unknown prefixes and flags, 64-bit tags,
/// and tag bytes without the tag flag.
///
/// ```
/// use xrpl_core::address::{classic_to_x_address, decode_x_address};
///
/// let x = classic_to_x_address("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", Some(42), true)?;
/// let decoded = decode_x_address(&x)?;
/// assert_eq!(decoded.classic_address(), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
/// assert_eq!((decoded.tag, decoded.test_network), (Some(42), true));
/// // A classic address is not an X-address.
/// assert!(decode_x_address("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidBase58`] for a character outside the XRPL alphabet
/// or a string over 128 characters; [`CoreError::InvalidChecksum`] if the
/// checksum does not match; [`CoreError::InvalidAddress`] if it does not
/// decode to 35 bytes, or has an unknown prefix or flag, a 64-bit tag, or
/// tag bytes without the tag flag.
pub fn decode_x_address(x_address: &str) -> Result<XAddress, CoreError> {
    let decoded: [u8; 35] = base58_decode(x_address)?.try_into().map_err(|d: Vec<u8>| {
        CoreError::InvalidAddress(format!("X-address: expected 35 bytes, got {}", d.len()))
    })?;
    let expected_checksum = checksum(&decoded[..31]);
    let actual_checksum: [u8; 4] = [decoded[31], decoded[32], decoded[33], decoded[34]];
    if expected_checksum.ct_eq(&actual_checksum).unwrap_u8() != 1 {
        return Err(CoreError::InvalidChecksum {
            expected: expected_checksum,
            got: actual_checksum,
        });
    }
    let test = match [decoded[0], decoded[1]] {
        X_ADDRESS_MAIN => false,
        X_ADDRESS_TEST => true,
        [a, b] => {
            return Err(CoreError::InvalidAddress(format!(
                "X-address: unknown prefix {a:02X}{b:02X}"
            )))
        }
    };
    if decoded[27..31] != [0; 4] {
        return Err(CoreError::InvalidAddress(
            "X-address: 64-bit tags are not supported".to_string(),
        ));
    }
    let tag_bytes = [decoded[23], decoded[24], decoded[25], decoded[26]];
    let tag = match decoded[22] {
        0 if tag_bytes == [0; 4] => None,
        0 => {
            return Err(CoreError::InvalidAddress(
                "X-address: tag bytes set without the tag flag".to_string(),
            ))
        }
        1 => Some(u32::from_le_bytes(tag_bytes)),
        flag => {
            return Err(CoreError::InvalidAddress(format!(
                "X-address: unknown flag {flag}"
            )))
        }
    };
    let mut account_id = [0u8; 20];
    account_id.copy_from_slice(&decoded[2..22]);
    Ok(XAddress::new(AccountId(account_id), tag, test))
}

/// Classic address (+ optional tag) → X-address.
///
/// ```
/// use xrpl_core::address::{classic_to_x_address, decode_x_address};
///
/// let x = classic_to_x_address("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", None, false)?;
/// assert!(x.starts_with('X'));
/// assert_eq!(decode_x_address(&x)?.tag, None);
/// assert!(classic_to_x_address("not an address", None, false).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`decode_account_id`]: [`CoreError::InvalidBase58`],
/// [`CoreError::InvalidAddress`] or [`CoreError::InvalidChecksum`] when
/// `classic` is not a valid classic address.
pub fn classic_to_x_address(
    classic: &str,
    tag: Option<u32>,
    test: bool,
) -> Result<String, CoreError> {
    Ok(encode_x_address(&decode_account_id(classic)?, tag, test))
}

/// The signature scheme of a key. Written as `rippled`'s `key_type` writes
/// it (`"ed25519"`, `"secp256k1"`, with the `pq` feature `"dilithium"` and
/// `"uov"`, with the `falcon` feature `"falcon"`, with the `slhdsa` feature
/// `"sphincs"`, with the `mldsa65` feature `"ml-dsa-65"` and with the
/// `shrincs` feature `"shrincs"`): by `Display`, `FromStr` and serde.
///
/// ```
/// use xrpl_core::address::KeyType;
///
/// assert_eq!("secp256k1".parse::<KeyType>()?, KeyType::Secp256k1);
/// assert_eq!(KeyType::Ed25519.to_string(), "ed25519");
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyType {
    /// Ed25519: what `Wallet::generate` and xrpl.js make by default.
    Ed25519,
    /// secp256k1 (ECDSA): `rippled`'s `wallet_propose` default, and Xaman's.
    Secp256k1,
    /// ML-DSA-44 (FIPS 204), the post-quantum scheme XRPLF's `xrplf/quantum`
    /// branch of `rippled` calls `dilithium` (`KeyType.h`). It is in no
    /// `rippled` release: a ledger takes these keys only where that
    /// branch's `Quantum` amendment is enabled. Needs the `pq` feature.
    ///
    /// A dilithium seed is an ordinary `s…` seed (the secp256k1 prefix,
    /// `0x21`): the seed does not record the key type, so it is always
    /// given with the seed ([`Seed::from_base58_with_type`](crate::crypto::Seed::from_base58_with_type)).
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("dilithium".parse::<KeyType>()?, KeyType::Dilithium);
    /// assert_eq!(KeyType::Dilithium.to_string(), "dilithium");
    /// assert_eq!(serde_json::to_string(&KeyType::Dilithium)?, r#""dilithium""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "pq")]
    Dilithium,
    /// UOV (OV-Ip with a compressed public key, pqov round 3 at `fac2ec1`),
    /// the post-quantum scheme XRPLF's UOV branches of `xrpld` call `uov`
    /// (`KeyType::UOV = 4`, `KeyType.h` at `xrplf/alphanet-uov-falcon`
    /// `8b755aec22`; internal, never on the wire). A ledger takes these keys
    /// only where the `QuantumUOV` amendment is enabled (AlphaNet). Needs the
    /// `pq` feature; see [`crypto::uov`](crate::crypto::uov).
    ///
    /// The 32-byte UOV seed is SHA-512Half of an ordinary `s…` seed's 16 bytes
    /// (the secp256k1 prefix, `0x21`), so the seed is always given with its
    /// key type, as for dilithium. A UOV key signs **by reference**: its
    /// public key is the 21-byte account reference `F1` ‖ key id, and its
    /// address the key id's.
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("uov".parse::<KeyType>()?, KeyType::Uov);
    /// assert_eq!(KeyType::Uov.to_string(), "uov");
    /// assert_eq!(serde_json::to_string(&KeyType::Uov)?, r#""uov""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "pq")]
    Uov,
    /// Falcon-512 (round 3, padded signatures), the post-quantum scheme
    /// XRPLF's `xrplf/falcon` branch of `xrpld` and the AlphaNet test network
    /// call `falcon` (`KeyType::Falcon = 5`, internal, never on the wire). It
    /// is in no `rippled` release: a ledger takes these keys only where the
    /// `QuantumFalcon` amendment is enabled. Needs the `falcon` feature
    /// (which builds C code, see `crypto::falcon`).
    ///
    /// A falcon seed is an ordinary `s…` seed (the secp256k1 prefix, `0x21`),
    /// as for dilithium: the key type is always given with the seed
    /// ([`Seed::from_base58_with_type`](crate::crypto::Seed::from_base58_with_type)).
    /// Its key type and tokens are the same under every numbering profile
    /// ([`Definitions`](crate::codec::Definitions)): Falcon adds no
    /// transaction type, field or ledger entry.
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("falcon".parse::<KeyType>()?, KeyType::Falcon);
    /// assert_eq!(KeyType::Falcon.to_string(), "falcon");
    /// assert_eq!(serde_json::to_string(&KeyType::Falcon)?, r#""falcon""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "falcon")]
    Falcon,
    /// SLH-DSA-SHA2-128s (FIPS 205, the standard form of SPHINCS+), the
    /// post-quantum scheme XRPLF's `xrplf/alphanet-slh-dsa` branch of `xrpld`
    /// and the AlphaNet test network call `sphincs` (`KeyType::Sphincs = 6`,
    /// internal, never on the wire). It is in no `rippled` release: a ledger
    /// takes these keys only where the `QuantumSphincs` amendment is enabled.
    /// Needs the `slhdsa` feature; see [`crypto::slhdsa`](crate::crypto::slhdsa).
    ///
    /// A sphincs seed is an ordinary `s…` seed (the secp256k1 prefix, `0x21`),
    /// as for dilithium: the key type is always given with the seed. The
    /// public key is 33 bytes, `F5` and the FIPS 205 key; the address hashes
    /// all 33.
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("sphincs".parse::<KeyType>()?, KeyType::Sphincs);
    /// assert_eq!(KeyType::Sphincs.to_string(), "sphincs");
    /// assert_eq!(serde_json::to_string(&KeyType::Sphincs)?, r#""sphincs""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "slhdsa")]
    Sphincs,
    /// ML-DSA-65 (FIPS 204), the post-quantum scheme XRPLF's
    /// `xrplf/alphanet-ml-dsa-65` branch of `xrpld` and the AlphaNet test
    /// network call `ml-dsa-65` (`KeyType::MLDSA65 = 8`, internal, never on
    /// the wire). It is in no `rippled` release: a ledger takes these keys
    /// only where the `QuantumMLDSA65` amendment is enabled, and only as
    /// account keys (never in a manifest). Needs the `mldsa65` feature; see
    /// [`crypto::mldsa65`](crate::crypto::mldsa65).
    ///
    /// An ml-dsa-65 seed is an ordinary `s…` seed (the secp256k1 prefix,
    /// `0x21`): the key type is always given with the seed. The public key
    /// is the raw 1952 bytes; the address hashes all of them.
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("ml-dsa-65".parse::<KeyType>()?, KeyType::MlDsa65);
    /// assert_eq!(KeyType::MlDsa65.to_string(), "ml-dsa-65");
    /// assert_eq!(serde_json::to_string(&KeyType::MlDsa65)?, r#""ml-dsa-65""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "mldsa65")]
    #[serde(rename = "ml-dsa-65")]
    MlDsa65,
    /// SHRINCS (the draft BIP SHRINCS/shrincs-bip at `f6ec72b`), the
    /// post-quantum scheme XRPLF's `xrplf/alphanet-shrincs` branch of `xrpld`
    /// and the AlphaNet test network call `shrincs` (`KeyType::Shrincs = 7`,
    /// internal, never on the wire). It is in no `rippled` release: a ledger
    /// takes these keys only where the `QuantumShrincs` amendment is enabled.
    /// Needs the `shrincs` feature; see
    /// [`crypto::shrincs`](crate::crypto::shrincs).
    ///
    /// A shrincs seed is an ordinary `s…` seed (the secp256k1 prefix, `0x21`):
    /// the key type is always given with the seed. The public key is 49
    /// bytes, `F7` and the SHRINCS key; the address hashes all 49. It signs,
    /// as `xrpld` does, on SHRINCS's stateless path only.
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("shrincs".parse::<KeyType>()?, KeyType::Shrincs);
    /// assert_eq!(KeyType::Shrincs.to_string(), "shrincs");
    /// assert_eq!(serde_json::to_string(&KeyType::Shrincs)?, r#""shrincs""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "shrincs")]
    Shrincs,
    /// P-256 (NIST secp256r1), the key of a passkey: `xrpld` 5f17c29
    /// (AlphaNet) calls it `p256` (`KeyType::P256 = 2`) and takes it only
    /// where the `Passkey` amendment is enabled. Needs the `passkey` feature;
    /// see [`crypto::p256`](crate::crypto::p256) and
    /// [`transaction::passkey`](crate::transaction::passkey).
    ///
    /// The public key is 65 bytes, `F6 ‖ x ‖ y`. A P-256 seed is an
    /// ordinary `s…` seed (the secp256k1 prefix, `0x21`) whose secp256k1
    /// root key is the P-256 scalar, as xrpld's `generateKeyPair` derives
    /// it; no RPC of xrpld makes one, since a passkey's key lives in its
    /// authenticator.
    ///
    /// ```
    /// use xrpl_core::address::KeyType;
    ///
    /// assert_eq!("p256".parse::<KeyType>()?, KeyType::P256);
    /// assert_eq!(KeyType::P256.to_string(), "p256");
    /// assert_eq!(serde_json::to_string(&KeyType::P256)?, r#""p256""#);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[cfg(feature = "passkey")]
    P256,
}

impl core::fmt::Display for KeyType {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            KeyType::Ed25519 => "ed25519",
            KeyType::Secp256k1 => "secp256k1",
            #[cfg(feature = "pq")]
            KeyType::Dilithium => "dilithium",
            #[cfg(feature = "pq")]
            KeyType::Uov => "uov",
            #[cfg(feature = "falcon")]
            KeyType::Falcon => "falcon",
            #[cfg(feature = "slhdsa")]
            KeyType::Sphincs => "sphincs",
            #[cfg(feature = "mldsa65")]
            KeyType::MlDsa65 => "ml-dsa-65",
            #[cfg(feature = "shrincs")]
            KeyType::Shrincs => "shrincs",
            #[cfg(feature = "passkey")]
            KeyType::P256 => "p256",
        })
    }
}

impl core::str::FromStr for KeyType {
    type Err = CoreError;

    /// `"ed25519"` or `"secp256k1"` (with the `pq` feature, also
    /// `"dilithium"` and `"uov"`; with the `falcon` feature, also
    /// `"falcon"`; with `slhdsa`, `"sphincs"`; with `mldsa65`,
    /// `"ml-dsa-65"`; with `shrincs`, `"shrincs"`; with `passkey`, `"p256"`),
    /// in any case.
    fn from_str(s: &str) -> Result<Self, CoreError> {
        if s.eq_ignore_ascii_case("ed25519") {
            Ok(KeyType::Ed25519)
        } else if s.eq_ignore_ascii_case("secp256k1") {
            Ok(KeyType::Secp256k1)
        } else {
            #[cfg(feature = "pq")]
            if s.eq_ignore_ascii_case("dilithium") {
                return Ok(KeyType::Dilithium);
            }
            #[cfg(feature = "pq")]
            if s.eq_ignore_ascii_case("uov") {
                return Ok(KeyType::Uov);
            }
            #[cfg(feature = "falcon")]
            if s.eq_ignore_ascii_case("falcon") {
                return Ok(KeyType::Falcon);
            }
            #[cfg(feature = "slhdsa")]
            if s.eq_ignore_ascii_case("sphincs") {
                return Ok(KeyType::Sphincs);
            }
            #[cfg(feature = "mldsa65")]
            if s.eq_ignore_ascii_case("ml-dsa-65") {
                return Ok(KeyType::MlDsa65);
            }
            #[cfg(feature = "shrincs")]
            if s.eq_ignore_ascii_case("shrincs") {
                return Ok(KeyType::Shrincs);
            }
            #[cfg(feature = "passkey")]
            if s.eq_ignore_ascii_case("p256") {
                return Ok(KeyType::P256);
            }
            Err(CoreError::ValidationError(format!(
                "a key type is {}, not {s:?}",
                expected_key_types()
            )))
        }
    }
}

/// The key type names `FromStr` reads, quoted, for its error message:
/// `"ed25519" or "secp256k1"`, and the others the features add, in
/// `xrpld`'s `KeyType` order.
fn expected_key_types() -> String {
    let names: &[&str] = &[
        "ed25519",
        "secp256k1",
        #[cfg(feature = "pq")]
        "dilithium",
        #[cfg(feature = "pq")]
        "uov",
        #[cfg(feature = "falcon")]
        "falcon",
        #[cfg(feature = "slhdsa")]
        "sphincs",
        #[cfg(feature = "shrincs")]
        "shrincs",
        #[cfg(feature = "mldsa65")]
        "ml-dsa-65",
        #[cfg(feature = "passkey")]
        "p256",
    ];
    let mut out = String::new();
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            out.push_str(if i + 1 == names.len() { " or " } else { ", " });
        }
        out.push('"');
        out.push_str(name);
        out.push('"');
    }
    out
}

/// Encode a 16-byte seed to base58check.
/// Ed25519 prefix: [0x01, 0xE1, 0x4B] → starts with "sEd"
/// Secp256k1 prefix: `0x21` → starts with "s"
///
/// A dilithium seed (the `pq` feature) takes the secp256k1 prefix, as
/// `rippled`'s `xrplf/quantum` branch writes it: the string does not say
/// the key type, and [`decode_seed`] reads it back as secp256k1. So does a
/// falcon seed (the `falcon` feature; `Seed.cpp` is unchanged in
/// `xrplf/falcon`).
///
/// ```
/// use xrpl_core::address::{decode_seed, encode_seed, KeyType};
///
/// let (bytes, key_type) = decode_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// assert_eq!(encode_seed(&bytes, key_type), "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r");
/// // The same 16 bytes as a secp256k1 seed: another prefix, another string.
/// assert!(!encode_seed(&bytes, KeyType::Secp256k1).starts_with("sEd"));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
pub fn encode_seed(bytes: &[u8; 16], key_type: KeyType) -> String {
    let prefix: &[u8] = match key_type {
        KeyType::Ed25519 => &[0x01, 0xE1, 0x4B],
        KeyType::Secp256k1 => &[0x21],
        // rippled's Seed.cpp has no dilithium or UOV seed: a family seed it is.
        #[cfg(feature = "pq")]
        KeyType::Dilithium | KeyType::Uov => &[0x21],
        // Nor a falcon seed (xrplf/falcon's Seed.cpp is develop's).
        #[cfg(feature = "falcon")]
        KeyType::Falcon => &[0x21],
        // Nor a sphincs or an ml-dsa-65 seed: AlphaNet's Seed.h writes every
        // seed as a FamilySeed token (TokenType::FamilySeed = 33).
        #[cfg(feature = "slhdsa")]
        KeyType::Sphincs => &[0x21],
        #[cfg(feature = "mldsa65")]
        KeyType::MlDsa65 => &[0x21],
        // Nor a shrincs seed: xrpld's and xrpl.js's SHRINCS test seeds are
        // family seeds (`s…`, 0x21), like a secp256k1 one.
        #[cfg(feature = "shrincs")]
        KeyType::Shrincs => &[0x21],
        // Nor a P-256 seed: xrpld's tests make one from a family seed.
        #[cfg(feature = "passkey")]
        KeyType::P256 => &[0x21],
    };

    // The payload holds the seed: wiped when done.
    let mut payload = zeroize::Zeroizing::new(Vec::with_capacity(prefix.len() + 16 + 4));
    payload.extend_from_slice(prefix);
    payload.extend_from_slice(bytes);
    let cksum = checksum(&payload);
    payload.extend_from_slice(&cksum);
    base58_encode(&payload)
}

/// Decode a base58check seed string to 16 raw bytes + key type.
///
/// Errors say only what kind of mistake the string has: never a character
/// of it or a checksum computed from it, which would put part of a secret
/// into a log.
///
/// ```
/// use xrpl_core::address::{decode_seed, KeyType};
///
/// let (bytes, key_type) = decode_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
/// assert_eq!(key_type, KeyType::Secp256k1);
/// assert_eq!(bytes.len(), 16);
/// // An address is not a seed.
/// let err = decode_seed("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1").unwrap_err();
/// assert!(err.to_string().contains("not a seed"));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidSeed`] if the string is not base58, the checksum
/// does not match, or it is not 16 bytes behind an Ed25519 or secp256k1
/// seed prefix.
pub fn decode_seed(seed: &str) -> Result<([u8; 16], KeyType), CoreError> {
    decode_seed_bytes(seed).map_err(|e| {
        CoreError::InvalidSeed(
            match e {
                CoreError::InvalidBase58(_) => "not base58 (a character outside the XRPL alphabet)",
                CoreError::InvalidChecksum { .. } => "the checksum does not match (a typo?)",
                _ => "not a seed (wrong length or prefix)",
            }
            .to_string(),
        )
    })
}

fn decode_seed_bytes(seed: &str) -> Result<([u8; 16], KeyType), CoreError> {
    let decoded = zeroize::Zeroizing::new(base58_decode(seed)?);

    // Try Ed25519 prefix first (3 bytes + 16 bytes + 4 bytes = 23)
    if let Ok(d) = <[u8; 23]>::try_from(decoded.as_slice()) {
        if d[0] == 0x01 && d[1] == 0xE1 && d[2] == 0x4B {
            let payload = &d[..19];
            let expected_cksum = checksum(payload);
            let actual_cksum: [u8; 4] = [d[19], d[20], d[21], d[22]];
            if expected_cksum.ct_eq(&actual_cksum).unwrap_u8() != 1 {
                return Err(CoreError::InvalidChecksum {
                    expected: expected_cksum,
                    got: actual_cksum,
                });
            }
            let mut seed_bytes = [0u8; 16];
            seed_bytes.copy_from_slice(&d[3..19]);
            return Ok((seed_bytes, KeyType::Ed25519));
        }
    }

    // Try Secp256k1 prefix (1 byte + 16 bytes + 4 bytes = 21)
    if let Ok(d) = <[u8; 21]>::try_from(decoded.as_slice()) {
        if d[0] == 0x21 {
            let payload = &d[..17];
            let expected_cksum = checksum(payload);
            let actual_cksum: [u8; 4] = [d[17], d[18], d[19], d[20]];
            if expected_cksum.ct_eq(&actual_cksum).unwrap_u8() != 1 {
                return Err(CoreError::InvalidChecksum {
                    expected: expected_cksum,
                    got: actual_cksum,
                });
            }
            let mut seed_bytes = [0u8; 16];
            seed_bytes.copy_from_slice(&d[1..17]);
            return Ok((seed_bytes, KeyType::Secp256k1));
        }
    }

    Err(CoreError::InvalidSeed(format!(
        "unrecognized seed format (len={})",
        decoded.len()
    )))
}

/// A kind of base58 key token: `rippled`'s `TokenType` for the keys of nodes
/// and accounts. Each kind has its own version byte, so a token of one kind
/// never reads as another. Needs the `pq` feature.
///
/// | Kind | Version byte | Holds | secp256k1 / Ed25519 key | ML-DSA-44 key | Falcon-512 key |
/// |---|---|---|---|---|---|
/// | [`NodePublic`](Self::NodePublic) | `0x1C` | a node's public key (33 bytes) | `n…`, 52 characters | `p…`, 1799 characters | `hf…`, 1232 characters |
/// | [`NodePrivate`](Self::NodePrivate) | `0x20` | a node's secret key (32 bytes) | `p…`, 51 characters | `a…`, 3503 characters | `L9…`, 1756 characters |
/// | [`AccountPublic`](Self::AccountPublic) | `0x23` | an account's public key (33 bytes) | `a…`, 52 characters | `p…`, 1799 characters | `ht…`, 1232 characters |
/// | [`AccountSecret`](Self::AccountSecret) | `0x22` | an account's secret key (32 bytes) | `p…`, 51 characters | `a…`, 3503 characters | `ML…`, 1756 characters |
///
/// The Falcon-512 lengths and prefixes (the `falcon` feature) hold for every
/// key: an 897-byte public key starts `0x09`, a 1281-byte secret key `0x59`
/// (`tokens.cpp:305-337` of XRPLF's `xrplf/falcon`; the six AlphaNet
/// validator keys are such `hf…` tokens).
///
/// With the `slhdsa` feature, a 33-byte SLH-DSA-SHA2-128s public key (`F5`
/// first) takes both public kinds (`n…`, `a…`, 52 characters, as a 33-byte
/// classical key) and its 64-byte secret key both secret kinds (94
/// characters). With the `mldsa65` feature, a 1952-byte ML-DSA-65 public key
/// takes [`AccountPublic`](Self::AccountPublic) only (2673 characters,
/// `p…`); it has no node token, and its 4032-byte secret key no token at all
/// (`maxTokenPayload`, `tokens.cpp:306-321` of AlphaNet's build: the payload
/// limits are 1312 bytes for `NodePublic`, 1952 for `AccountPublic`, 2560
/// for the secret kinds).
///
/// With the `shrincs` feature, a 49-byte SHRINCS public key (`F7` first)
/// takes both public kinds (74 characters: `sL…` as a `NodePublic` token,
/// `su…` as an `AccountPublic` one) and its 82-byte secret key both secret
/// kinds (119 characters, `h…`)
/// (`parseBase58`, `PublicKey.cpp:106-114` and `SecretKey.cpp:1224-1229` of
/// AlphaNet's build).
///
/// ```
/// use xrpl_core::address::{decode_key_token, encode_key_token, KeyToken};
///
/// // The public key of rippled's genesis account (secp256k1), as rippled's
/// // Seed_test.cpp writes it.
/// let key = decode_key_token(KeyToken::AccountPublic, "aBQG8RQAzjs1eTKFEAQXr2gS4utcDiEC9wmi7pfUPTi27VCahwgw")?;
/// assert_eq!(
///     hex::encode_upper(&*key),
///     "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020",
/// );
/// assert_eq!(
///     encode_key_token(KeyToken::AccountPublic, &key)?.as_str(),
///     "aBQG8RQAzjs1eTKFEAQXr2gS4utcDiEC9wmi7pfUPTi27VCahwgw",
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[cfg(feature = "pq")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum KeyToken {
    /// A node's public key (`TokenType::NodePublic`, `0x1C`): a validator's
    /// or a peer's identity.
    NodePublic,
    /// A node's secret key (`TokenType::NodePrivate`, `0x20`).
    NodePrivate,
    /// An account's public key (`TokenType::AccountPublic`, `0x23`).
    AccountPublic,
    /// An account's secret key (`TokenType::AccountSecret`, `0x22`).
    AccountSecret,
}

#[cfg(feature = "pq")]
impl KeyToken {
    /// The version byte the token starts with.
    ///
    /// ```
    /// use xrpl_core::address::KeyToken;
    ///
    /// assert_eq!(KeyToken::NodePublic.version(), 0x1C);
    /// assert_eq!(KeyToken::AccountSecret.version(), 0x22);
    /// ```
    pub const fn version(self) -> u8 {
        match self {
            KeyToken::NodePublic => 0x1C,
            KeyToken::NodePrivate => 0x20,
            KeyToken::AccountPublic => 0x23,
            KeyToken::AccountSecret => 0x22,
        }
    }

    /// Whether the token holds a secret key ([`NodePrivate`](Self::NodePrivate)
    /// or [`AccountSecret`](Self::AccountSecret)).
    ///
    /// ```
    /// use xrpl_core::address::KeyToken;
    ///
    /// assert!(KeyToken::NodePrivate.is_secret());
    /// assert!(!KeyToken::AccountPublic.is_secret());
    /// ```
    pub const fn is_secret(self) -> bool {
        matches!(self, KeyToken::NodePrivate | KeyToken::AccountSecret)
    }

    /// The longest token of this kind that is read: 1799 characters for a
    /// public key token and 3503 for a secret key token, the lengths of an
    /// ML-DSA-44 key's tokens. These are `rippled`'s `maxTokenChars`
    /// (`tokens.cpp`), which bound its decoder since XRPLF's commit 53cb46c3d7
    /// of 3 December 2026 on `xrplf/quantum` (before it, 4096 characters for
    /// every key token). A longer string cannot hold a key of a length the
    /// token takes, so nothing valid is lost; it is refused before decoding.
    ///
    /// With the `mldsa65` feature, an [`AccountPublic`](Self::AccountPublic)
    /// token is read up to 2673 characters, the length of an ML-DSA-65 key's
    /// (AlphaNet's `maxTokenChars`, `tokens.cpp:323-338`).
    ///
    /// ```
    /// use xrpl_core::address::KeyToken;
    ///
    /// assert_eq!(KeyToken::NodePublic.max_len(), 1799);
    /// assert_eq!(KeyToken::AccountSecret.max_len(), 3503);
    /// ```
    pub const fn max_len(self) -> usize {
        if self.is_secret() {
            3503
        } else if cfg!(feature = "mldsa65") && matches!(self, KeyToken::AccountPublic) {
            2673
        } else {
            1799
        }
    }
}

/// The longest key token of any kind that is read: 3503 characters, an
/// ML-DSA-44 secret key token. Each kind has its own limit,
/// [`KeyToken::max_len`]: 1799 characters for a public key token. Every other
/// base58 value (addresses, X-addresses, seeds) keeps the limit of 128
/// characters. Needs the `pq` feature.
///
/// ```
/// use xrpl_core::address::{decode_key_token, KeyToken, MAX_KEY_TOKEN_LEN};
///
/// assert_eq!(MAX_KEY_TOKEN_LEN, 3503);
/// let too_long = "p".repeat(MAX_KEY_TOKEN_LEN + 1);
/// assert!(decode_key_token(KeyToken::NodePrivate, &too_long).is_err());
/// ```
#[cfg(feature = "pq")]
pub const MAX_KEY_TOKEN_LEN: usize = 3503;

/// The key lengths a token of `kind` holds, as `rippled` reads them: a
/// public key of 33 bytes starting `0x02`, `0x03` (secp256k1) or `0xED`
/// (Ed25519), or of 1312 bytes (ML-DSA-44; `publicKeyType`, `PublicKey.cpp`);
/// a secret key of 32 bytes or of 2560 (ML-DSA-44; `SecretKey.h`). With the
/// `falcon` feature, also a public key of 897 bytes starting `0x09` and a
/// secret key of 1281 bytes, whatever its first byte (`parseBase58`,
/// `PublicKey.cpp` and `SecretKey.cpp:460-473` of `xrplf/falcon`).
///
/// With the `slhdsa` feature, also a public key of 33 bytes starting `0xF5`
/// and a secret key of 64 bytes, for every kind (`parseBase58`,
/// `PublicKey.cpp:106-114` and `SecretKey.cpp:1230-1235` of AlphaNet's
/// build). With the `mldsa65` feature, also a public key of 1952 bytes for an
/// `AccountPublic` token only; a `NodePublic` token refuses one (its payload
/// stops at 1312 bytes), and no secret token takes a 4032-byte ML-DSA-65
/// secret key (theirs stop at 2560). With the `shrincs` feature, also a
/// public key of 49 bytes starting `0xF7` and a secret key of 82 bytes, for
/// every kind.
#[cfg(feature = "pq")]
fn check_token_key(kind: KeyToken, key: &[u8]) -> Result<(), CoreError> {
    use crate::crypto::dilithium::{PUBLIC_KEY_LEN, SECRET_KEY_LEN};
    #[cfg(feature = "falcon")]
    if falcon_token_key(kind, key) {
        return Ok(());
    }
    #[cfg(feature = "slhdsa")]
    if (kind.is_secret() && key.len() == crate::crypto::slhdsa::SECRET_KEY_LEN)
        || (!kind.is_secret() && crate::crypto::slhdsa::is_public_key(key))
    {
        return Ok(());
    }
    #[cfg(feature = "shrincs")]
    if (kind.is_secret() && key.len() == crate::crypto::shrincs::SECRET_KEY_LEN)
        || (!kind.is_secret() && crate::crypto::shrincs::is_public_key(key))
    {
        return Ok(());
    }
    #[cfg(feature = "mldsa65")]
    if !kind.is_secret() && crate::crypto::mldsa65::is_public_key(key) {
        return if kind == KeyToken::AccountPublic {
            Ok(())
        } else {
            Err(CoreError::ValidationError(String::from(
                "a 1952-byte (ML-DSA-65) key is an account key: it has an AccountPublic token \
                 and no NodePublic token",
            )))
        };
    }
    #[cfg(feature = "falcon")]
    if !kind.is_secret() && key.len() == crate::crypto::falcon::PUBLIC_KEY_LEN {
        return Err(CoreError::ValidationError(String::from(
            "an 897-byte public key starts 0x09 (Falcon-512)",
        )));
    }
    let fits = if kind.is_secret() {
        key.len() == 32 || key.len() == SECRET_KEY_LEN
    } else {
        matches!(key, [0x02 | 0x03 | 0xED, ..] if key.len() == 33) || key.len() == PUBLIC_KEY_LEN
    };
    if fits {
        Ok(())
    } else if kind.is_secret() {
        Err(CoreError::InvalidKeyLength {
            expected: if key.len() > 32 { SECRET_KEY_LEN } else { 32 },
            got: key.len(),
        })
    } else if key.len() == 33 {
        Err(CoreError::ValidationError(String::from(
            if cfg!(feature = "slhdsa") {
                "a 33-byte public key starts 0x02 or 0x03 (secp256k1), 0xED (Ed25519) or 0xF5 \
             (SLH-DSA-SHA2-128s)"
            } else {
                "a 33-byte public key starts 0x02 or 0x03 (secp256k1) or 0xED (Ed25519)"
            },
        )))
    } else {
        Err(CoreError::InvalidKeyLength {
            expected: if key.len() > 33 { PUBLIC_KEY_LEN } else { 33 },
            got: key.len(),
        })
    }
}

/// Whether `key` is a Falcon-512 key a token of `kind` holds: 1281 bytes
/// for a secret token (`SecretKey`'s sizes are 32 and 1281, and `xrpld`
/// reads any 1281 bytes as one), 897 bytes starting `0x09` for a public one
/// (`keyAlgorithmFor`, the key's row).
#[cfg(feature = "falcon")]
fn falcon_token_key(kind: KeyToken, key: &[u8]) -> bool {
    use crate::crypto::falcon;
    if kind.is_secret() {
        key.len() == falcon::SECRET_KEY_LEN
    } else {
        falcon::is_public_key(key)
    }
}

/// Encode a node or account key as a base58check token of `kind`: its
/// version byte, the key, and a 4-byte checksum, as `rippled`'s `toBase58`
/// writes it. Public keys are 33 bytes (secp256k1, Ed25519) or 1312 bytes
/// (ML-DSA-44); secret keys 32 or 2560. With the `falcon` feature, also an
/// 897-byte Falcon-512 public key (starting `0x09`) and a 1281-byte secret
/// key. The string is wiped on drop (it may hold a secret key). Needs the
/// `pq` feature.
///
/// A 1312-byte public key always gives 1799 characters starting `p` (not
/// `n` or `a`, as a 33-byte key does), and a 2560-byte secret key 3503
/// characters starting `a`. A Falcon-512 public key always gives 1232
/// characters (`hf…` as a node key, `ht…` as an account key), and a
/// Falcon-512 secret key 1756 (`L9…`, `ML…`). With the `slhdsa` feature an
/// SLH-DSA public key gives 52 characters and its 64-byte secret key 94;
/// with the `mldsa65` feature an ML-DSA-65 public key gives an
/// `AccountPublic` token of 2673 characters (and no other token); with the
/// `shrincs` feature a SHRINCS public key gives 74 characters and its
/// 82-byte secret key 119.
///
/// ```
/// use xrpl_core::address::{encode_key_token, KeyToken};
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Dilithium))?;
/// let public = encode_key_token(KeyToken::NodePublic, keys.public_key())?;
/// assert_eq!((public.len(), &public[..1]), (1799, "p"));
/// let secret = encode_key_token(KeyToken::NodePrivate, keys.private_key())?;
/// assert_eq!((secret.len(), &secret[..1]), (3503, "a"));
/// // A key of another length is refused.
/// assert!(encode_key_token(KeyToken::NodePublic, &[0x02; 34]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] for a key of a length the token does not
/// hold; [`CoreError::ValidationError`] for a 33-byte public key that does
/// not start `0x02`, `0x03` or `0xED`.
#[cfg(feature = "pq")]
pub fn encode_key_token(
    kind: KeyToken,
    key: &[u8],
) -> Result<zeroize::Zeroizing<String>, CoreError> {
    check_token_key(kind, key)?;
    let mut payload = zeroize::Zeroizing::new(Vec::with_capacity(1 + key.len() + 4));
    payload.push(kind.version());
    payload.extend_from_slice(key);
    let cksum = checksum(&payload);
    payload.extend_from_slice(&cksum);
    // Room for every digit (log 256 / log 58 < 1.37), so the buffer is never
    // reallocated and leaves no copy behind.
    let mut digits = zeroize::Zeroizing::new(Vec::with_capacity(payload.len() * 137 / 100 + 1));
    Ok(zeroize::Zeroizing::new(base58_encode_with(
        &payload,
        &mut digits,
    )))
}

/// Decode a base58check node or account key token of `kind` (see
/// [`encode_key_token`]) to the key, in a buffer wiped on drop. Tokens of up
/// to [`KeyToken::max_len`] characters are read: 1799 for a public key
/// token, 3503 for a secret key token. Needs the `pq` feature.
///
/// For a secret token, an error says only what kind of mistake the string
/// has: never a character of it or a checksum computed from it.
///
/// ```
/// use xrpl_core::address::{decode_key_token, encode_key_token, KeyToken};
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Dilithium))?;
/// let token = encode_key_token(KeyToken::AccountPublic, keys.public_key())?;
/// assert_eq!(*decode_key_token(KeyToken::AccountPublic, &token)?, keys.public_key());
/// // The version byte says the kind: a node token is not an account token.
/// assert!(decode_key_token(KeyToken::NodePublic, &token).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidBase58`] for a string over `kind`'s
/// [`max_len`](KeyToken::max_len) or with a
/// character outside the XRPL alphabet; [`CoreError::InvalidChecksum`] if
/// the checksum does not match; [`CoreError::InvalidAddress`] if the version
/// byte is not `kind`'s; the errors of [`encode_key_token`] for a key of a
/// length the token does not hold. For a secret token, every one of these is
/// [`CoreError::InvalidBase58`], with a message that holds nothing of the
/// string.
#[cfg(feature = "pq")]
pub fn decode_key_token(
    kind: KeyToken,
    token: &str,
) -> Result<zeroize::Zeroizing<Vec<u8>>, CoreError> {
    let result = decode_key_token_bytes(kind, token);
    if !kind.is_secret() {
        return result;
    }
    result.map_err(|e| {
        CoreError::InvalidBase58(String::from(match e {
            CoreError::InvalidBase58(m) if m.starts_with("longer than") => {
                "a secret key token is at most 3503 characters"
            }
            CoreError::InvalidBase58(_) => "not base58 (a character outside the XRPL alphabet)",
            CoreError::InvalidChecksum { .. } => "the checksum does not match (a typo?)",
            CoreError::InvalidAddress(m) if m.starts_with("a key token of version") => {
                "not a secret key token of this kind (wrong version byte)"
            }
            _ => "not a secret key token (wrong length)",
        }))
    })
}

#[cfg(feature = "pq")]
fn decode_key_token_bytes(
    kind: KeyToken,
    token: &str,
) -> Result<zeroize::Zeroizing<Vec<u8>>, CoreError> {
    let mut scratch = zeroize::Zeroizing::new(Vec::with_capacity(token.len()));
    let decoded = zeroize::Zeroizing::new(base58_decode_with(token, kind.max_len(), &mut scratch)?);
    let too_short = || CoreError::InvalidAddress(String::from("too short for a key token"));
    let (body, actual) = decoded.split_last_chunk::<4>().ok_or_else(too_short)?;
    let (version, key) = body.split_first().ok_or_else(too_short)?;
    let expected = checksum(body);
    if expected.ct_eq(actual).unwrap_u8() != 1 {
        return Err(CoreError::InvalidChecksum {
            expected,
            got: *actual,
        });
    }
    if *version != kind.version() {
        return Err(CoreError::InvalidAddress(format!(
            "a key token of version 0x{version:02X}, not 0x{:02X} ({kind:?})",
            kind.version()
        )));
    }
    check_token_key(kind, key)?;
    Ok(zeroize::Zeroizing::new(key.to_vec()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    // xrpl.js ripple-address-codec test/index.test.ts: classic, tag, mainnet X, testnet X.
    const X_ADDRESS_CASES: &[(&str, Option<u32>, &str, &str)] = &[
        (
            "r9cZA1mLK5R5Am25ArfXFmqgNwjZgnfk59",
            None,
            "X7AcgcsBL6XDcUb289X4mJ8djcdyKaB5hJDWMArnXr61cqZ",
            "T719a5UwUCnEs54UsxG9CJYYDhwmFCqkr7wxCcNcfZ6p5GZ",
        ),
        (
            "r9cZA1mLK5R5Am25ArfXFmqgNwjZgnfk59",
            Some(1),
            "X7AcgcsBL6XDcUb289X4mJ8djcdyKaGZMhc9YTE92ehJ2Fu",
            "T719a5UwUCnEs54UsxG9CJYYDhwmFCvbJNZbi37gBGkRkbE",
        ),
        (
            "r9cZA1mLK5R5Am25ArfXFmqgNwjZgnfk59",
            Some(14),
            "X7AcgcsBL6XDcUb289X4mJ8djcdyKaGo2K5VpXpmCqbV2gS",
            "T719a5UwUCnEs54UsxG9CJYYDhwmFCvqXVCALUGJGSbNV3x",
        ),
        (
            "r9cZA1mLK5R5Am25ArfXFmqgNwjZgnfk59",
            Some(11747),
            "X7AcgcsBL6XDcUb289X4mJ8djcdyKaLFuhLRuNXPrDeJd9A",
            "T719a5UwUCnEs54UsxG9CJYYDhwmFCziiNHtUukubF2Mg6t",
        ),
        (
            "rLczgQHxPhWtjkaQqn3Q6UM8AbRbbRvs5K",
            None,
            "XVZVpQj8YSVpNyiwXYSqvQoQqgBttTxAZwMcuJd4xteQHyt",
            "TVVrSWtmQQssgVcmoMBcFQZKKf56QscyWLKnUyiuZW8ALU4",
        ),
        (
            "rpZc4mVfWUif9CRoHRKKcmhu1nx2xktxBo",
            None,
            "X7YenJqxv3L66CwhBSfd3N8RzGXxYqPopMGMsCcpho79rex",
            "T77wVQzA8ntj9wvCTNiQpNYLT5hmhRsFyXDoMLqYC4BzQtV",
        ),
        (
            "rpZc4mVfWUif9CRoHRKKcmhu1nx2xktxBo",
            Some(58),
            "X7YenJqxv3L66CwhBSfd3N8RzGXxYqV56ZkTCa9UCzgaao1",
            "T77wVQzA8ntj9wvCTNiQpNYLT5hmhR9kej6uxm4jGcQD7rZ",
        ),
        (
            "rsA2LpzuawewSBQXkiju3YQTMzW13pAAdW",
            Some(23480),
            "X7d3eHCXzwBeWrZec1yT24iZerQjYL8m8zCJ16ACxu1BrBY",
            "T7YChPFWifjCAXLEtg5N74c7fSAYsvSokwcmBPBUZWhxH5P",
        ),
        (
            "rsA2LpzuawewSBQXkiju3YQTMzW13pAAdW",
            Some(11747),
            "X7d3eHCXzwBeWrZec1yT24iZerQjYLo2CJf8oVC5CMWey5m",
            "T7YChPFWifjCAXLEtg5N74c7fSAYsvTcc7nEfwuEEvn5Q4w",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            None,
            "XVLhHMPHU98es4dbozjVtdWzVrDjtV5fdx1mHp98tDMoQXb",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQn49b3qD26PK7FcGSKE",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(0),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtV8AqEL4xcZj5whKbmc",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnSy8RHqGHoGJ59spi2",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(1),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtV8xvjGQTYPiAx6gwDC",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnSz1uDimDdPYXzSpyw",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(2),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtV8zpDURx7DzBCkrQE7",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnTryP9tG9TW8GeMBmd",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(32),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtVoYiC9UvKfjKar4LJe",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnT2oqaCDzMEuCDAj1j",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(276),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtVoKj3MnFGMXEFMnvJV",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnTMgJJYfAbsiPsc6Zg",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(65591),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtVozpjdhPQVdt3ghaWw",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQn7ryu2W6njw7mT1jmS",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(16781933),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtVqrDUk2vDpkTjPsY73",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnVsw45sDtGHhLi27Qa",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(4294967294),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtV1kAsixQTdMjbWi39u",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnX8tDFQ53itLNqs6vU",
        ),
        (
            "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
            Some(4294967295),
            "XVLhHMPHU98es4dbozjVtdWzVrDjtV18pX8yuPT7y4xaEHi",
            "TVE26TYGhfLC7tQDno7G8dGtxSkYQnXoy6kSDh6rZzApc69",
        ),
        (
            "rPEPPER7kfTD9w2To4CQk6UCfuHM9c6GDY",
            None,
            "XV5sbjUmgPpvXv4ixFWZ5ptAYZ6PD2gYsjNFQLKYW33DzBm",
            "TVd2rqMkYL2AyS97NdELcpeiprNBjwLZzuUG5rZnaewsahi",
        ),
        (
            "rPEPPER7kfTD9w2To4CQk6UCfuHM9c6GDY",
            Some(0),
            "XV5sbjUmgPpvXv4ixFWZ5ptAYZ6PD2m4Er6SnvjVLpMWPjR",
            "TVd2rqMkYL2AyS97NdELcpeiprNBjwRQUBetPbyrvXSTuxU",
        ),
        (
            "rPEPPER7kfTD9w2To4CQk6UCfuHM9c6GDY",
            Some(13371337),
            "XV5sbjUmgPpvXv4ixFWZ5ptAYZ6PD2qwGkhgc48zzcx6Gkr",
            "TVd2rqMkYL2AyS97NdELcpeiprNBjwVUDvp3vhpXbNhLwJi",
        ),
    ];

    #[test]
    fn x_addresses_match_xrpl_js() {
        for &(classic, tag, main, test) in X_ADDRESS_CASES {
            assert_eq!(
                classic_to_x_address(classic, tag, false).unwrap(),
                main,
                "{classic} {tag:?}"
            );
            assert_eq!(
                classic_to_x_address(classic, tag, true).unwrap(),
                test,
                "{classic} {tag:?}"
            );
            for (x, test_network) in [(main, false), (test, true)] {
                let decoded = decode_x_address(x).unwrap();
                assert_eq!(decoded.classic_address(), classic);
                assert_eq!((decoded.tag, decoded.test_network), (tag, test_network));
                assert_eq!(decoded.to_string(), x);
                assert_eq!(x.parse::<XAddress>().unwrap(), decoded);
            }
        }
    }

    #[test]
    fn x_address_rejects_what_xls5d_does_not_define() {
        let raw = |prefix: [u8; 2], flag: u8, tail: [u8; 8]| {
            let mut p = prefix.to_vec();
            p.extend_from_slice(&[0x11; 20]);
            p.push(flag);
            p.extend_from_slice(&tail);
            let c = checksum(&p);
            p.extend_from_slice(&c);
            base58_encode(&p)
        };
        assert!(decode_x_address(&raw(X_ADDRESS_MAIN, 1, [1, 0, 0, 0, 0, 0, 0, 0])).is_ok());
        assert!(
            decode_x_address(&raw(X_ADDRESS_MAIN, 1, [1, 0, 0, 0, 1, 0, 0, 0])).is_err(),
            "64-bit tag"
        );
        assert!(
            decode_x_address(&raw(X_ADDRESS_MAIN, 0, [1, 0, 0, 0, 0, 0, 0, 0])).is_err(),
            "tag bytes, no flag"
        );
        assert!(
            decode_x_address(&raw(X_ADDRESS_MAIN, 2, [0; 8])).is_err(),
            "unknown flag"
        );
        assert!(
            decode_x_address(&raw([0x05, 0x45], 0, [0; 8])).is_err(),
            "unknown prefix"
        );
        let good = X_ADDRESS_CASES[0].2;
        let bad_checksum = format!(
            "{}{}",
            &good[..good.len() - 1],
            if good.ends_with('Z') { 'Y' } else { 'Z' }
        );
        assert!(decode_x_address(&bad_checksum).is_err(), "checksum");
        assert!(
            decode_x_address("rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf").is_err(),
            "classic address"
        );
    }

    #[test]
    fn account_id_roundtrip_known() {
        // Known address: rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh
        let addr = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
        let bytes = decode_account_id(addr).unwrap();
        let re_encoded = encode_account_id(&bytes);
        assert_eq!(re_encoded, addr);
    }

    #[test]
    fn account_id_roundtrip_random() {
        let bytes: [u8; 20] = [
            0xB5, 0xF7, 0x62, 0x79, 0x8A, 0x53, 0xD5, 0x43, 0xA0, 0x14, 0xCA, 0xF8, 0xB2, 0x97,
            0xCF, 0xF8, 0xF2, 0xF9, 0x37, 0xE8,
        ];
        let encoded = encode_account_id(&bytes);
        assert!(encoded.starts_with('r'));
        let decoded = decode_account_id(&encoded).unwrap();
        assert_eq!(decoded, bytes);
    }

    #[test]
    fn account_id_bad_checksum() {
        // Change last character
        let addr = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTx";
        assert!(decode_account_id(addr).is_err());
    }

    #[test]
    fn account_id_invalid_prefix() {
        // This would need a carefully crafted string with wrong prefix
        // Just test invalid base58 chars
        let addr = "0OIl"; // characters not in XRPL alphabet
        assert!(decode_account_id(addr).is_err());
    }

    #[cfg(feature = "std")]
    #[test]
    fn seed_secp256k1_roundtrip() {
        // Generate random 16 bytes and round-trip through encode/decode
        use rand::Rng;
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        let encoded = encode_seed(&bytes, KeyType::Secp256k1);
        assert!(encoded.starts_with('s'));
        assert!(!encoded.starts_with("sEd"));
        let (decoded_bytes, key_type) = decode_seed(&encoded).unwrap();
        assert_eq!(key_type, KeyType::Secp256k1);
        assert_eq!(decoded_bytes, bytes);
        // Double round-trip
        let re_encoded = encode_seed(&decoded_bytes, KeyType::Secp256k1);
        assert_eq!(re_encoded, encoded);
    }

    #[cfg(feature = "std")]
    #[test]
    fn seed_ed25519_roundtrip() {
        // Generate random 16 bytes and round-trip through encode/decode
        use rand::Rng;
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        let encoded = encode_seed(&bytes, KeyType::Ed25519);
        assert!(encoded.starts_with("sEd"));
        let (decoded_bytes, key_type) = decode_seed(&encoded).unwrap();
        assert_eq!(key_type, KeyType::Ed25519);
        assert_eq!(decoded_bytes, bytes);
        // Double round-trip
        let re_encoded = encode_seed(&decoded_bytes, KeyType::Ed25519);
        assert_eq!(re_encoded, encoded);
    }

    #[cfg(feature = "std")]
    #[test]
    fn seed_detect_key_type() {
        use rand::Rng;
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);

        // secp256k1 seed starts with 's' but not 'sEd'
        let secp_encoded = encode_seed(&bytes, KeyType::Secp256k1);
        let (_, kt) = decode_seed(&secp_encoded).unwrap();
        assert_eq!(kt, KeyType::Secp256k1);

        // ed25519 seed starts with 'sEd'
        let ed_encoded = encode_seed(&bytes, KeyType::Ed25519);
        let (_, kt) = decode_seed(&ed_encoded).unwrap();
        assert_eq!(kt, KeyType::Ed25519);
    }

    /// A seed with a typo or a stray character is refused without its
    /// characters, or a checksum computed from it, in the message.
    #[test]
    fn seed_errors_carry_no_part_of_the_seed() {
        for (bad, why) in [
            ("sp5fghtJtpUorTwvof1NpDXAzNwf6", "checksum"),
            ("sp5fghtJtpUorTwvof1NpDXAzNwf0", "base58"),
            ("sp5fghtJtpUorTwvof1NpDXAz", "not a seed"),
        ] {
            let message = decode_seed(bad).unwrap_err().to_string();
            assert!(message.contains(why), "{message}");
            assert!(
                !message.contains("sp5f") && !message.contains('[') && !message.contains('0'),
                "{message}"
            );
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn a_huge_string_is_refused_before_decoding() {
        let huge = "p".repeat(200_000);
        let started = std::time::Instant::now();
        assert!(decode_account_id(&huge).is_err());
        assert!(started.elapsed() < std::time::Duration::from_millis(50));
    }
}
