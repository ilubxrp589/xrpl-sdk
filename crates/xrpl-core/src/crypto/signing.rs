#[cfg(feature = "std")]
use super::signing_key::{AsyncSigningKey, SigningKey};
use crate::address::{self, KeyType};
use crate::types::AccountId;
use crate::CoreError;
use core::fmt;
use ripemd::Ripemd160;
use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroizing;

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

/// An XRPL seed: 16 secret bytes and the key type they derive (`s…` in
/// base58, `sEd…` for Ed25519). The bytes are wiped on drop, and `Debug`
/// shows only the key type, so a seed cannot reach a log by `{:?}`.
///
/// ```
/// use xrpl_core::crypto::{KeyType, Seed};
///
/// let seed = Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// assert_eq!(seed.key_type(), KeyType::Ed25519);
/// assert_eq!(seed.derive_keypair()?.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
/// assert_eq!(format!("{seed:?}"), r#"Seed { key_type: Ed25519, bytes: "[REDACTED]" }"#);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Clone, zeroize::ZeroizeOnDrop)]
pub struct Seed {
    bytes: [u8; 16],
    #[zeroize(skip)]
    key_type: KeyType,
}

impl Seed {
    /// Generate a random seed (default: Ed25519) from the operating system's
    /// random source.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::generate();
    /// assert_eq!(seed.key_type(), KeyType::Ed25519);
    /// assert!(seed.to_base58().starts_with("sEd"));
    /// ```
    #[cfg(feature = "std")]
    pub fn generate() -> Self {
        Self::generate_with_type(KeyType::Ed25519)
    }

    /// Generate a random seed with a specific key type.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::generate_with_type(KeyType::Secp256k1);
    /// assert_eq!(seed.key_type(), KeyType::Secp256k1);
    /// assert_eq!(seed.derive_keypair()?.key_type(), KeyType::Secp256k1);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    #[cfg(feature = "std")]
    pub fn generate_with_type(key_type: KeyType) -> Self {
        Self {
            bytes: generate_random_bytes_16(),
            key_type,
        }
    }

    /// A seed from its 16 bytes and key type.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// // rippled's wallet_propose gives this account for the all-zero seed.
    /// let seed = Seed::from_bytes([0; 16], KeyType::Secp256k1);
    /// assert_eq!(seed.derive_keypair()?.classic_address(), "rGCkuB7PBr5tNy68tPEABEtcdno4hE6Y7f");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn from_bytes(bytes: [u8; 16], key_type: KeyType) -> Self {
        Self { bytes, key_type }
    }

    /// Decode from base58check string.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// assert_eq!(seed.key_type(), KeyType::Secp256k1);
    /// assert!(Seed::from_base58("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1").is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if `s` is not a base58check seed (see
    /// [`address::decode_seed`]).
    pub fn from_base58(s: &str) -> Result<Self, CoreError> {
        let (bytes, key_type) = address::decode_seed(s)?;
        Ok(Self { bytes, key_type })
    }

    /// Read a base58check seed (`s…`) for the key type given, as `rippled`'s
    /// `wallet_propose` and `sign` read `seed` with `key_type`
    /// (`RPCHelpers.cpp`, `keypairForSignature`): a family seed (`s…`, not
    /// `sEd…`) derives any key type; an Ed25519 seed (`sEd…`) only Ed25519.
    /// This is how a dilithium seed (and, with the `falcon` feature, a falcon
    /// seed) is read, since the string does not say the key type. Needs the
    /// `pq` feature.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::from_base58_with_type("snoPBrXtMeMyMHUVTgbuqAfg1SUTb", KeyType::Dilithium)?;
    /// assert_eq!(seed.key_type(), KeyType::Dilithium);
    /// assert_eq!(seed.derive_keypair()?.classic_address(), "rajLbcNJhGJGb8BsGMaaGBzRMvhgja9oZB");
    /// // It is written back as the same family seed.
    /// assert_eq!(seed.to_base58().as_str(), "snoPBrXtMeMyMHUVTgbuqAfg1SUTb");
    /// // An Ed25519 seed is for Ed25519 only ("Specified seed is for an Ed25519 wallet").
    /// assert!(Seed::from_base58_with_type("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r", KeyType::Dilithium).is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if `s` is not a base58check seed (see
    /// [`address::decode_seed`]), or is an Ed25519 seed and `key_type` is
    /// not [`KeyType::Ed25519`].
    #[cfg(feature = "pq")]
    pub fn from_base58_with_type(s: &str, key_type: KeyType) -> Result<Self, CoreError> {
        let (bytes, encoded_type) = address::decode_seed(s)?;
        // Built first, so the bytes are wiped on the error path too.
        let seed = Self { bytes, key_type };
        if encoded_type == KeyType::Ed25519 && key_type != KeyType::Ed25519 {
            return Err(CoreError::InvalidSeed(String::from(
                "the seed is for an Ed25519 key (sEd…), not the key type given",
            )));
        }
        Ok(seed)
    }

    /// Encode to base58check (`s…`), in a string wiped on drop.
    ///
    /// ```
    /// use xrpl_core::crypto::Seed;
    ///
    /// let seed = Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// assert_eq!(seed.to_base58().as_str(), "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn to_base58(&self) -> Zeroizing<String> {
        Zeroizing::new(address::encode_seed(&self.bytes, self.key_type))
    }

    /// The 16 secret bytes.
    ///
    /// ```
    /// use xrpl_core::crypto::Seed;
    ///
    /// let seed = Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let again = Seed::from_bytes(*seed.as_bytes(), seed.key_type());
    /// assert_eq!(again.to_base58(), seed.to_base58());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.bytes
    }

    /// The key type the seed derives.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// assert_eq!(Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?.key_type(), KeyType::Ed25519);
    /// assert_eq!(Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?.key_type(), KeyType::Secp256k1);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn key_type(&self) -> KeyType {
        self.key_type
    }

    /// Derive a keypair from this seed.
    ///
    /// ```
    /// use xrpl_core::crypto::Seed;
    ///
    /// let keys = Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?.derive_keypair()?;
    /// assert_eq!(keys.classic_address(), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Keypair::from_seed`].
    pub fn derive_keypair(&self) -> Result<Keypair, CoreError> {
        Keypair::from_seed(self)
    }

    /// Read a seed from its secret numbers (XLS-12, as Xaman shows them:
    /// eight blocks of six digits). The numbers do not say the key type;
    /// Xaman's accounts are [`KeyType::Secp256k1`].
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::from_secret_numbers(
    ///     "399150 474506 009147 088773 432160 282843 253738 605430",
    ///     KeyType::Secp256k1,
    /// )?;
    /// assert_eq!(seed.to_base58().as_str(), "sh1HiK7SwjS1VxFdXi7qeMHRedrYX");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if the text is not 48 digits or a block
    /// fails its check digit (see [`secret_numbers::decode`](super::secret_numbers::decode)).
    pub fn from_secret_numbers(numbers: &str, key_type: KeyType) -> Result<Self, CoreError> {
        let bytes = super::secret_numbers::decode(numbers)?;
        Ok(Self::from_bytes(*bytes, key_type))
    }

    /// This seed as secret numbers (eight blocks of six digits), in a string
    /// wiped on drop. They hold the 16 bytes only, not the key type.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let numbers = seed.to_secret_numbers();
    /// assert_eq!(numbers.split(' ').count(), 8);
    /// let again = Seed::from_secret_numbers(&numbers, KeyType::Secp256k1)?;
    /// assert_eq!(again.to_base58(), seed.to_base58());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn to_secret_numbers(&self) -> Zeroizing<String> {
        super::secret_numbers::encode(&self.bytes)
    }

    /// Read a seed from its RFC 1751 key: the twelve words `rippled`'s
    /// `wallet_propose` returns as `master_key`. The words do not say the
    /// key type: give the one the account uses.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::from_rfc1751(
    ///     "YOKE DREW DIME DRUM LAIN NIBS DUAL PEA BAIT CHOW JOY FILE",
    ///     KeyType::Secp256k1,
    /// )?;
    /// assert_eq!(seed.to_base58().as_str(), "sp6M2Pi6H9S6YW47PKUsQJxd3Pgi5");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if there are not twelve dictionary words or
    /// a half fails its parity check (see [`rfc1751::decode`](super::rfc1751::decode)).
    pub fn from_rfc1751(words: &str, key_type: KeyType) -> Result<Self, CoreError> {
        let bytes = super::rfc1751::decode(words)?;
        Ok(Self::from_bytes(*bytes, key_type))
    }

    /// This seed as an RFC 1751 key (twelve words, as `wallet_propose`'s
    /// `master_key`), in a string wiped on drop. The words hold the 16 bytes
    /// only, not the key type.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Seed};
    ///
    /// let seed = Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// let words = seed.to_rfc1751();
    /// assert_eq!(words.split(' ').count(), 12);
    /// let again = Seed::from_rfc1751(&words, KeyType::Ed25519)?;
    /// assert_eq!(again.to_base58(), seed.to_base58());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn to_rfc1751(&self) -> Zeroizing<String> {
        super::rfc1751::encode(&self.bytes)
    }
}

impl fmt::Debug for Seed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Seed")
            .field("key_type", &self.key_type)
            .field("bytes", &"[REDACTED]")
            .finish()
    }
}

/// An XRPL key pair. The secret key is wiped on drop and never shown by
/// `Debug`; the public key always belongs to the secret key (every
/// constructor derives it).
///
/// ```
/// use xrpl_core::crypto::{Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// assert_eq!(keys.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
/// let signature = keys.sign_message(b"hello")?;
/// assert!(keys.verify_message(b"hello", &signature)?);
/// assert!(format!("{keys:?}").contains(r#"private_key: "[REDACTED]""#));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Clone, zeroize::ZeroizeOnDrop)]
pub struct Keypair {
    private_key: Vec<u8>,
    #[zeroize(skip)]
    public_key: Vec<u8>,
    /// The key that verifies this key's signatures, when it is not
    /// `public_key`: a UOV key's 46,593-byte key form (its public key is the
    /// 21-byte reference).
    #[zeroize(skip)]
    verifying_key: Option<Vec<u8>>,
    #[zeroize(skip)]
    key_type: KeyType,
}

impl Keypair {
    /// Derive a keypair from a seed.
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// assert_eq!(
    ///     hex::encode_upper(keys.public_key()),
    ///     "030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435",
    /// );
    /// assert_eq!(keys.classic_address(), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::KeyDerivationFailed`] only for a secp256k1 seed with no
    /// valid key, which has no real chance of happening (see
    /// [`secp256k1::derive_keypair`](super::secp256k1::derive_keypair)). An
    /// Ed25519 seed always derives, and so do a dilithium or a UOV seed (the
    /// `pq` feature), a falcon seed (the `falcon` feature), a sphincs seed
    /// (the `slhdsa` feature), an ml-dsa-65 seed (the `mldsa65` feature) and
    /// a shrincs seed (the `shrincs` feature; its account key,
    /// [`shrincs::Role::Account`](super::shrincs::Role::Account); see
    /// [`shrincs::keypair`](super::shrincs::keypair) for a validator's keys).
    ///
    /// A UOV seed derives as `xrpld`'s `generateKeyPair(KeyType::UOV, seed)`:
    /// the 32-byte secret is SHA-512Half of the 16 bytes
    /// (`uov::derive_seed`); the public key is the
    /// 21-byte account reference `F1` ‖ key id, and the key form
    /// (`F0 01` ‖ the 46,591-byte UOV public key) verifies its signatures
    /// ([`SigningKey::verifying_key`]).
    pub fn from_seed(seed: &Seed) -> Result<Self, CoreError> {
        let (mut private_key, public_key) = match seed.key_type {
            KeyType::Ed25519 => super::ed25519::derive_keypair(&seed.bytes)?,
            KeyType::Secp256k1 => super::secp256k1::derive_keypair(&seed.bytes)?,
            #[cfg(feature = "pq")]
            KeyType::Dilithium => super::dilithium::derive_keypair(&seed.bytes)?,
            #[cfg(feature = "pq")]
            KeyType::Uov => {
                let (secret, public_key) = super::uov::derive_keypair(&seed.bytes);
                return Self::uov(secret, &public_key);
            }
            #[cfg(feature = "falcon")]
            KeyType::Falcon => super::falcon::derive_keypair(&seed.bytes)?,
            #[cfg(feature = "slhdsa")]
            KeyType::Sphincs => super::slhdsa::derive_keypair(&seed.bytes)?,
            #[cfg(feature = "mldsa65")]
            KeyType::MlDsa65 => super::mldsa65::derive_keypair(&seed.bytes)?,
            #[cfg(feature = "shrincs")]
            KeyType::Shrincs => super::shrincs::derive_keypair(&seed.bytes)?,
            #[cfg(feature = "passkey")]
            KeyType::P256 => super::p256::derive_keypair(&seed.bytes)?,
        };
        Ok(Self {
            // Moved out of the wiped buffer, not copied.
            private_key: core::mem::take(&mut *private_key),
            public_key,
            verifying_key: None,
            key_type: seed.key_type,
        })
    }

    /// A SHRINCS keypair of an 82-byte secret key and its 49-byte public key,
    /// as `shrincs` derived them.
    #[cfg(feature = "shrincs")]
    pub(crate) fn from_shrincs_parts(mut secret: Zeroizing<Vec<u8>>, public_key: Vec<u8>) -> Self {
        Self {
            private_key: core::mem::take(&mut *secret),
            public_key,
            verifying_key: None,
            key_type: KeyType::Shrincs,
        }
    }

    /// A UOV keypair: the 32-byte `secret` and its 46,591-byte public key.
    #[cfg(feature = "pq")]
    fn uov(mut secret: Zeroizing<Vec<u8>>, public_key: &[u8]) -> Result<Self, CoreError> {
        let form = super::pq_key::key_form(public_key)?;
        let reference = super::pq_key::account_reference(&super::pq_key::key_id(&form)?);
        Ok(Self {
            private_key: core::mem::take(&mut *secret),
            public_key: reference.to_vec(),
            verifying_key: Some(form),
            key_type: KeyType::Uov,
        })
    }

    /// The secp256k1 keypair a BIP-39 recovery phrase derives at `path`
    /// (BIP-32), with `passphrase` (`""` for none). Ledger devices and xrpl.js
    /// use [`DerivationPath::default`](super::hd::DerivationPath::default),
    /// `m/44'/144'/0'/0/0`, for the first XRP account.
    ///
    /// ```
    /// use xrpl_core::crypto::hd::DerivationPath;
    /// use xrpl_core::crypto::mnemonic::Mnemonic;
    /// use xrpl_core::crypto::Keypair;
    ///
    /// let phrase: Mnemonic =
    ///     "assault rare scout seed design extend noble drink talk control guitar quote".parse()?;
    /// let keypair = Keypair::from_mnemonic(&phrase, "", &DerivationPath::default())?;
    /// assert_eq!(keypair.classic_address(), "rJUr92pXcNtH6PtFfbRhHCo469XmPrbTJU");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::KeyDerivationFailed`] in the case BIP-32 calls invalid
    /// (probability below 2^-127).
    pub fn from_mnemonic(
        mnemonic: &super::mnemonic::Mnemonic,
        passphrase: &str,
        path: &super::hd::DerivationPath,
    ) -> Result<Self, CoreError> {
        path.derive(mnemonic.to_seed(passphrase).as_slice())
    }

    /// A keypair from a secret key (32 bytes; with the `pq` feature, 2560 for
    /// a dilithium key, and for a UOV key its 32-byte seed; with the `falcon`
    /// feature, 1281 for a falcon key; with `slhdsa`, 64 for a sphincs key;
    /// with `mldsa65`, 4032 for an ml-dsa-65 key; with `shrincs`, 82 for a
    /// shrincs key, of any role); the public key is derived from it.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// let again = Keypair::from_private_key(KeyType::Secp256k1, keys.private_key())?;
    /// assert_eq!(again.public_key(), keys.public_key());
    /// assert!(Keypair::from_private_key(KeyType::Ed25519, &[1; 31]).is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidKeyLength`] if `private_key` is not 32 bytes (2560
    /// for dilithium); for secp256k1, [`CoreError::SigningFailed`] if it is
    /// zero or not below the curve order; for dilithium,
    /// [`CoreError::SigningFailed`] if it is not a well-formed ML-DSA-44
    /// secret key (see `dilithium::public_key`); for falcon (1281 bytes),
    /// [`CoreError::SigningFailed`] if it is not a Falcon-512 secret key
    /// (see `falcon::public_key`); for sphincs (64 bytes) and ml-dsa-65 (4032
    /// bytes), [`CoreError::SigningFailed`] if it does not give its own public
    /// key (see `slhdsa::public_key`, `mldsa65::public_key`); for shrincs (82
    /// bytes), [`CoreError::SigningFailed`] if generating it again from its
    /// seed and structure gives other bytes (see `shrincs::public_key`).
    pub fn from_private_key(key_type: KeyType, private_key: &[u8]) -> Result<Self, CoreError> {
        let public_key = match key_type {
            KeyType::Ed25519 => super::ed25519::public_key(private_key)?,
            KeyType::Secp256k1 => super::secp256k1::public_key(private_key)?,
            #[cfg(feature = "pq")]
            KeyType::Dilithium => super::dilithium::public_key(private_key)?,
            #[cfg(feature = "pq")]
            KeyType::Uov => {
                let public_key = super::uov::public_key(private_key)?;
                return Self::uov(Zeroizing::new(private_key.to_vec()), &public_key);
            }
            #[cfg(feature = "falcon")]
            KeyType::Falcon => super::falcon::public_key(private_key)?,
            #[cfg(feature = "slhdsa")]
            KeyType::Sphincs => super::slhdsa::public_key(private_key)?,
            #[cfg(feature = "mldsa65")]
            KeyType::MlDsa65 => super::mldsa65::public_key(private_key)?,
            #[cfg(feature = "shrincs")]
            KeyType::Shrincs => super::shrincs::public_key(private_key)?,
            #[cfg(feature = "passkey")]
            KeyType::P256 => super::p256::public_key(private_key)?,
        };
        Ok(Self {
            private_key: private_key.to_vec(),
            public_key,
            verifying_key: None,
            key_type,
        })
    }

    /// The public key as it appears on the ledger: 33 bytes (0xED + point
    /// for Ed25519, compressed for secp256k1; with the `pq` feature, the
    /// raw 1312 bytes of a dilithium key, and for a UOV key the 21-byte
    /// account reference `F1` ‖ key id, which a transaction carries in place
    /// of the key; with the `falcon` feature, the raw 897 bytes of a falcon
    /// key; with `slhdsa`, the 33 bytes `F5` ‖ key of a sphincs key; with
    /// `mldsa65`, the raw 1952 bytes of an ml-dsa-65 key; with `shrincs`, the
    /// 49 bytes `F7` ‖ key of a shrincs key).
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// assert_eq!(
    ///     hex::encode_upper(keys.public_key()),
    ///     "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63",
    /// );
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    /// The key that verifies this key's signatures: [`public_key`](Self::public_key)
    /// itself, except for a UOV key (the `pq` feature), whose public key is a
    /// reference and whose signatures verify with its 46,593-byte key form
    /// `F0 01` ‖ the UOV public key: the bytes a `PQKeySet` publishes and a
    /// manifest holds.
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// assert_eq!(keys.verifying_key(), keys.public_key());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn verifying_key(&self) -> &[u8] {
        self.verifying_key.as_deref().unwrap_or(&self.public_key)
    }

    /// The secret key: 32 bytes (2560 for a dilithium key, with the `pq`
    /// feature; a UOV key's 32-byte seed; 1281 for a falcon key, with the
    /// `falcon` feature). Treat it as you treat the seed.
    ///
    /// ```
    /// use xrpl_core::crypto::{ed25519, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// assert_eq!(keys.private_key().len(), 32);
    /// assert_eq!(ed25519::public_key(keys.private_key())?, keys.public_key());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn private_key(&self) -> &[u8] {
        &self.private_key
    }

    /// The key type.
    ///
    /// ```
    /// use xrpl_core::crypto::{KeyType, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// assert_eq!(keys.key_type(), KeyType::Ed25519);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn key_type(&self) -> KeyType {
        self.key_type
    }

    /// Derive the 20-byte account ID from the public key.
    /// account_id = RIPEMD160(SHA256(public_key)); for a UOV key (the `pq`
    /// feature), the key id its reference carries (`calcAccountID` of an
    /// `F1` reference, `AccountID.cpp:154-155` at the 12-05 `xrplf/uov` pin).
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed};
    /// use xrpl_core::types::AccountId;
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// assert_eq!(keys.account_id(), AccountId::from_address("rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1")?);
    /// assert_eq!(keys.account_id(), AccountId::from_public_key(keys.public_key()));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn account_id(&self) -> AccountId {
        AccountId::from_public_key(&self.public_key)
    }

    /// Get the classic address (base58check encoded account ID).
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// assert_eq!(keys.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn classic_address(&self) -> String {
        self.account_id().to_address()
    }

    /// Sign `message` the way `rippled` verifies a signature from this key
    /// (`PublicKey.cpp` `verify`): Ed25519 signs the message itself;
    /// secp256k1 signs SHA-512Half(message). Use this for any message,
    /// including XRPL signing data (a hash prefix plus serialized fields).
    ///
    /// With the `pq` feature, a dilithium key signs the message itself too
    /// (ML-DSA-44, pure, empty context: `dilithium::sign`),
    /// hedged with fresh random bytes, so two signatures over one message
    /// differ; each verifies. So does a falcon key, with the `falcon`
    /// feature (Falcon-512, padded, 666 bytes: `falcon::sign`), a sphincs key
    /// with the `slhdsa` feature (SLH-DSA-SHA2-128s, pure, empty context,
    /// 7856 bytes: `slhdsa::sign`) and an ml-dsa-65 key with the `mldsa65`
    /// feature (ML-DSA-65, pure, empty context, 3309 bytes: `mldsa65::sign`).
    /// A shrincs key, with the `shrincs` feature, signs as a secp256k1 key
    /// does, SHA-512Half of the message, on SHRINCS's stateless path: 5,777
    /// bytes, deterministic, so two signatures over one message are the same
    /// (`shrincs::sign`; a `Keypair` never signs statefully, a
    /// `shrincs::StatefulSigner` does). A p256 key, with the `passkey`
    /// feature, signs with ECDSA over SHA-256 of the message, S low, DER
    /// (`p256::sign`; RFC 6979's nonce, so deterministic).
    ///
    /// ```
    /// use xrpl_core::crypto::{verify_signing_data, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// let signature = keys.sign_message(b"I own this account")?;
    /// assert!(verify_signing_data(keys.public_key(), b"I own this account", &signature)?);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// None for Ed25519. For secp256k1, [`CoreError::SigningFailed`] only if
    /// the ECDSA primitive fails (a zero nonce or signature value), which has
    /// no real chance of happening. For a dilithium key, as
    /// `dilithium::sign`; without the `std`
    /// feature a dilithium key does not sign ([`CoreError::SigningFailed`]),
    /// since hedged signing needs the operating system's random source. For
    /// a falcon key, as `falcon::sign` (the `falcon` feature implies `std`).
    /// For a sphincs or an ml-dsa-65 key, as `slhdsa::sign` or
    /// `mldsa65::sign`; without the `std` feature neither signs, as for
    /// dilithium. For a shrincs key, as `shrincs::sign`, with or without
    /// `std` (it draws no random bytes). For a p256 key, as `p256::sign`.
    pub fn sign_message(&self, message: &[u8]) -> Result<Vec<u8>, CoreError> {
        match self.key_type {
            KeyType::Ed25519 => super::ed25519::sign(&self.private_key, message),
            KeyType::Secp256k1 => super::secp256k1::sign(&self.private_key, &sha512_half(message)),
            #[cfg(all(feature = "pq", feature = "std"))]
            KeyType::Dilithium => super::dilithium::sign(&self.private_key, message),
            #[cfg(all(feature = "pq", not(feature = "std")))]
            KeyType::Dilithium => Err(CoreError::SigningFailed(String::from(
                "ML-DSA-44 (dilithium) signing is hedged: it needs the operating system's \
                 random source (the `std` feature)",
            ))),
            #[cfg(all(feature = "pq", feature = "std"))]
            KeyType::Uov => super::uov::sign(&self.private_key, message),
            #[cfg(all(feature = "pq", not(feature = "std")))]
            KeyType::Uov => Err(CoreError::SigningFailed(String::from(
                "UOV signing draws a random salt: it needs the operating system's random \
                 source (the `std` feature)",
            ))),
            #[cfg(feature = "falcon")]
            KeyType::Falcon => super::falcon::sign(&self.private_key, message),
            #[cfg(all(feature = "slhdsa", feature = "std"))]
            KeyType::Sphincs => super::slhdsa::sign(&self.private_key, message),
            #[cfg(all(feature = "slhdsa", not(feature = "std")))]
            KeyType::Sphincs => Err(CoreError::SigningFailed(String::from(
                "SLH-DSA (sphincs) signing is hedged: it needs the operating system's random \
                 source (the `std` feature)",
            ))),
            #[cfg(all(feature = "mldsa65", feature = "std"))]
            KeyType::MlDsa65 => super::mldsa65::sign(&self.private_key, message),
            #[cfg(all(feature = "mldsa65", not(feature = "std")))]
            KeyType::MlDsa65 => Err(CoreError::SigningFailed(String::from(
                "ML-DSA-65 signing is hedged: it needs the operating system's random source \
                 (the `std` feature)",
            ))),
            #[cfg(feature = "shrincs")]
            KeyType::Shrincs => super::shrincs::sign(&self.private_key, message),
            #[cfg(feature = "passkey")]
            KeyType::P256 => super::p256::sign(&self.private_key, message),
        }
    }

    /// Whether `signature` is this key's [`Keypair::sign_message`] signature
    /// over `message`.
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// let signature = keys.sign_message(b"pay 10 XRP")?;
    /// assert!(keys.verify_message(b"pay 10 XRP", &signature)?);
    /// assert!(!keys.verify_message(b"pay 99 XRP", &signature)?);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::SigningFailed`] for a secp256k1 key when `signature` is
    /// not DER. For an Ed25519 key (and a dilithium key, with the `pq`
    /// feature), a malformed signature is `Ok(false)`.
    pub fn verify_message(&self, message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
        verify_signing_data(self.verifying_key(), message, signature)
    }

    /// Sign XRPL signing data (a hash prefix plus serialized fields) the way
    /// rippled verifies it: the same as [`Keypair::sign_message`].
    ///
    /// ```
    /// # #[cfg(feature = "std")] {
    /// use xrpl_core::codec::encode_for_signing;
    /// use xrpl_core::crypto::{verify_signing_data, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// let tx = serde_json::json!({"TransactionType": "AccountSet",
    ///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "12", "Sequence": 1,
    ///     "SigningPubKey": hex::encode_upper(keys.public_key())});
    /// let data = encode_for_signing(&tx)?;
    /// let signature = keys.sign_signing_data(&data)?;
    /// assert!(verify_signing_data(keys.public_key(), &data, &signature)?);
    /// # }
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Keypair::sign_message`].
    pub fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.sign_message(data)
    }
}

impl fmt::Debug for Keypair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keypair")
            .field("key_type", &self.key_type)
            .field("public_key", &hex::encode_upper(&self.public_key))
            .field("private_key", &"[REDACTED]")
            .finish()
    }
}

/// Whether `signature` is `public_key`'s signature over XRPL signing data
/// (or any message), as `rippled` checks it: the key type is the key's
/// first byte (0xED for Ed25519), Ed25519 over the data itself, secp256k1
/// over SHA-512Half of it.
///
/// With the `pq` feature, a key of 1312 bytes is a dilithium (ML-DSA-44)
/// key, whatever its first byte, as `rippled`'s `publicKeyType` reads it
/// (by length); its signature is over the data itself
/// (`dilithium::verify`: pure ML-DSA, empty
/// context, exactly 2420 bytes). A UOV key is given as its 46,593-byte key
/// form `F0 01` ‖ key (how a manifest holds it, and what a reference
/// resolves to); its signature is over the data itself too (`uov::verify`,
/// exactly 135 bytes). Neither form of reference (`F1`, `F2`) verifies
/// anything by itself: it names a key held elsewhere.
///
/// With the `falcon` feature, a key of 897 bytes starting `0x09` is a falcon
/// (Falcon-512) key, as `xrpld`'s `keyAlgorithmOf` reads it (length and
/// first byte); its signature is over the data itself (`falcon::verify`:
/// SHAKE256(nonce ‖ data), exactly 666 bytes).
///
/// With the `slhdsa` feature, a key of 33 bytes starting `0xF5` is a sphincs
/// (SLH-DSA-SHA2-128s) key, as AlphaNet's `publicKeyType` reads it (without
/// the feature such a key is read as secp256k1, and refused); its signature
/// is over the data itself (`slhdsa::verify`: pure, empty context, exactly
/// 7856 bytes). With the `mldsa65` feature, a key of 1952 bytes is an
/// ml-dsa-65 key, by its length alone; its signature is over the data
/// itself (`mldsa65::verify`: pure, empty context, exactly 3309 bytes).
///
/// With the `shrincs` feature, a key of 49 bytes starting `0xF7` is a
/// shrincs (SHRINCS) key, as AlphaNet's `publicKeyType` reads it; its
/// signature is over SHA-512Half of the data, as a secp256k1 key's
/// (`shrincs::verify`: either path, empty context, 548 to 4,619 or exactly
/// 5,777 bytes). Without the feature such a key is refused (a wrong length
/// for secp256k1), never read as another key type.
///
/// This checks a payment `rippled` 3.4.1 signed:
///
/// ```
/// # #[cfg(feature = "std")] {
/// use xrpl_core::codec::{decode_transaction_binary, encode_for_signing};
/// use xrpl_core::crypto::verify_signing_data;
///
/// let blob = hex::decode(
///     "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8",
/// )?;
/// let tx = decode_transaction_binary(&blob)?;
/// let public_key = hex::decode(tx["SigningPubKey"].as_str().unwrap_or_default())?;
/// let signature = hex::decode(tx["TxnSignature"].as_str().unwrap_or_default())?;
/// let data = encode_for_signing(&tx)?;
/// assert!(verify_signing_data(&public_key, &data, &signature)?);
/// assert!(!verify_signing_data(&public_key, b"other data", &signature)?);
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// For a key starting 0xED, as [`ed25519::verify`](super::ed25519::verify);
/// [`CoreError::UnknownKeyType`] for a 33-byte key whose first byte names no
/// key type (not 0x02, 0x03 or 0xED, nor 0xF5 with the `slhdsa` feature);
/// for any other, as [`secp256k1::verify`](super::secp256k1::verify):
/// [`CoreError::InvalidKeyLength`] for a key of the wrong length,
/// [`CoreError::SigningFailed`] for a key not on the curve or a secp256k1
/// signature that is not DER. A dilithium, falcon, ML-DSA-65, SLH-DSA or
/// SHRINCS signature that is malformed or of the wrong length is
/// `Ok(false)`, and so is a P-256 one (the `passkey` feature: 65 bytes
/// starting 0xF6, ECDSA over SHA-256 of the data, strict DER and S low, as
/// xrpld reads it; see [`p256::verify`](super::p256::verify)).
pub fn verify_signing_data(
    public_key: &[u8],
    data: &[u8],
    signature: &[u8],
) -> Result<bool, CoreError> {
    #[cfg(feature = "pq")]
    if public_key.len() == super::dilithium::PUBLIC_KEY_LEN {
        return super::dilithium::verify(public_key, data, signature);
    }
    #[cfg(feature = "pq")]
    if super::pq_key::key_form_type(public_key) == Some(super::pq_key::UOV_IP) {
        return super::uov::verify(public_key.get(2..).unwrap_or_default(), data, signature);
    }
    #[cfg(feature = "falcon")]
    if super::falcon::is_public_key(public_key) {
        return super::falcon::verify(public_key, data, signature);
    }
    #[cfg(feature = "slhdsa")]
    if super::slhdsa::is_public_key(public_key) {
        return super::slhdsa::verify(public_key, data, signature);
    }
    #[cfg(feature = "mldsa65")]
    if super::mldsa65::is_public_key(public_key) {
        return super::mldsa65::verify(public_key, data, signature);
    }
    #[cfg(feature = "shrincs")]
    if super::shrincs::is_public_key(public_key) {
        return super::shrincs::verify(public_key, data, signature);
    }
    #[cfg(feature = "passkey")]
    if super::p256::is_public_key(public_key) {
        return super::p256::verify(public_key, data, signature);
    }
    match public_key {
        [0xED, ..] => super::ed25519::verify(public_key, data, signature),
        [first, ..] if public_key.len() == 33 && !matches!(first, 0x02 | 0x03) => {
            Err(unknown_33_byte_key(*first))
        }
        _ => super::secp256k1::verify(public_key, &sha512_half(data), signature),
    }
}

/// Why [`verify_signing_data`] refuses a 33-byte key whose first byte names
/// no key type: every 33-byte key the build reads, in turn.
fn unknown_33_byte_key(first: u8) -> CoreError {
    #[cfg(feature = "pq")]
    if first == 0xF2 {
        return CoreError::UnknownKeyType(String::from(
            "a 33-byte key starting 0xF2 is a UOV validator reference: it names a key held \
             elsewhere and verifies nothing by itself",
        ));
    }
    let known = if cfg!(feature = "slhdsa") {
        "0x02 or 0x03 (secp256k1), 0xED (Ed25519) or 0xF5 (SLH-DSA-SHA2-128s)"
    } else {
        "0x02 or 0x03 (secp256k1) or 0xED (Ed25519)"
    };
    CoreError::UnknownKeyType(format!(
        "a 33-byte public key starting 0x{first:02X}: the 33-byte keys start {known}"
    ))
}

/// Random bytes from the operating system (`getrandom`), never a
/// user-space generator: a forked process must not repeat its parent's seeds.
#[cfg(all(feature = "std", not(target_arch = "wasm32")))]
#[allow(
    clippy::expect_used,
    reason = "no OS random source means no safe key; there is nothing to fall back to"
)]
pub(crate) fn fill_random(bytes: &mut [u8]) {
    use rand::TryRng;
    rand::rngs::SysRng
        .try_fill_bytes(bytes)
        .expect("the operating system's random source failed");
}

/// Random bytes from the browser's WebCrypto (WASM).
#[cfg(all(feature = "std", target_arch = "wasm32"))]
#[allow(
    clippy::expect_used,
    reason = "no CSPRNG means no safe key; there is nothing to fall back to"
)]
pub(crate) fn fill_random(bytes: &mut [u8]) {
    getrandom::getrandom(bytes)
        .expect("CSPRNG not available — cannot generate secure random bytes");
}

/// 16 random bytes for a seed, from [`fill_random`].
#[cfg(feature = "std")]
fn generate_random_bytes_16() -> [u8; 16] {
    let mut bytes = [0u8; 16];
    fill_random(&mut bytes);
    bytes
}

/// Derive a 20-byte AccountID from a public key.
/// account_id = RIPEMD160(SHA256(public_key))
///
/// ```
/// use xrpl_core::address::encode_account_id;
/// use xrpl_core::crypto::signing::public_key_to_account_id;
///
/// let public_key =
///     hex::decode("030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435")?;
/// let account_id = public_key_to_account_id(&public_key);
/// assert_eq!(encode_account_id(&account_id), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
/// # Ok::<(), hex::FromHexError>(())
/// ```
pub fn public_key_to_account_id(public_key: &[u8]) -> [u8; 20] {
    let sha = Sha256::digest(public_key);
    let ripemd = Ripemd160::digest(sha);
    let mut id = [0u8; 20];
    id.copy_from_slice(&ripemd);
    id
}

/// SHA512-half: first 32 bytes of SHA512.
///
/// ```
/// use xrpl_core::crypto::sha512_half;
///
/// // SHA-512 of no bytes starts cf83e135…
/// assert_eq!(
///     hex::encode(sha512_half(b"")),
///     "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce",
/// );
/// ```
pub fn sha512_half(data: &[u8]) -> [u8; 32] {
    let digest: [u8; 64] = Sha512::digest(data).into();
    let mut out = [0u8; 32];
    // digest is [u8; 64], so [..32] is always valid
    out.copy_from_slice(&digest[..32]);
    out
}

/// The most signers a multi-signed transaction may carry (`rippled`'s
/// `STTx::maxMultiSigners`).
///
/// ```
/// use xrpl_core::crypto::{verify_transaction, MAX_MULTISIGNERS};
/// use serde_json::json;
///
/// assert_eq!(MAX_MULTISIGNERS, 32);
/// let signer = json!({"Signer": {"Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "SigningPubKey": "", "TxnSignature": ""}});
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Fee": "12", "Sequence": 1, "SigningPubKey": "",
///     "Signers": vec![signer; MAX_MULTISIGNERS + 1]});
/// // One signer too many: rippled refuses it, whatever the signatures.
/// assert!(!verify_transaction(&tx)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[cfg(feature = "std")]
pub const MAX_MULTISIGNERS: usize = 32;

/// Sign a transaction (JSON) with `key` (a [`Keypair`], or any
/// [`SigningKey`]): sets `SigningPubKey` to the key's, signs the
/// transaction's signing data ([`encode_for_signing`](crate::codec::encode_for_signing))
/// and sets `TxnSignature`. Returns the signed transaction; `tx_json` is
/// left as it was.
///
/// A secp256k1 or Ed25519 signature is deterministic, so this is the blob
/// `rippled` 3.4.1's `sign` returns for the same transaction and seed. (A
/// dilithium signature, with the `pq` feature, is hedged: each signing gives
/// another signature, and so another transaction ID; see
/// the `dilithium` module.)
///
/// ```
/// use xrpl_core::codec::encode_transaction_json;
/// use xrpl_core::crypto::{sign_transaction, verify_transaction, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let tx = serde_json::json!({"TransactionType": "Payment",
///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Amount": "1000000", "Fee": "12", "Sequence": 1, "Flags": 0});
/// let signed = sign_transaction(&tx, &keys)?;
/// assert!(verify_transaction(&signed)?);
/// assert_eq!(
///     hex::encode_upper(encode_transaction_json(&signed)?),
///     "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8",
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::CodecError`] if `tx_json` is not a JSON object;
/// [`CoreError::ValidationError`] if it has `Signers` (it is multi-signed:
/// see [`sign_for_multisigning`]); the errors of
/// [`encode_for_signing`](crate::codec::encode_for_signing) when it does not
/// encode; and the key's own errors ([`CoreError::SigningKeyFailed`] for a
/// public key the XRP Ledger does not take, a weak Ed25519 key (a point of
/// small order, or a `y` that is not reduced: anyone can sign for it, and
/// `rippled` 3.5.0 refuses it under `fixCleanup3_5_0`; see
/// [`ed25519::is_weak_public_key`](super::ed25519::is_weak_public_key)), or a
/// secp256k1 signature that is not DER).
#[cfg(feature = "std")]
pub fn sign_transaction<K: SigningKey + ?Sized>(
    tx_json: &serde_json::Value,
    key: &K,
) -> Result<serde_json::Value, CoreError> {
    let (tx, data) = single_signing_data(tx_json, SigningKey::public_key(key))?;
    with_signature(tx, &super::signing_key::sign_with(key, &data)?)
}

/// [`sign_transaction`] with an [`AsyncSigningKey`] (a remote key: a KMS, a
/// signing service). The signature is checked against the key's public key
/// before it is set, so a key that signs the wrong thing is an error here,
/// not a refusal from the network.
///
/// ```
/// use xrpl_core::crypto::{sign_transaction_async, verify_transaction, Keypair, Seed};
///
/// # async fn run() -> Result<(), xrpl_core::CoreError> {
/// // Any `SigningKey` is an `AsyncSigningKey`; a KMS key would go here.
/// let key = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// let tx = serde_json::json!({"TransactionType": "AccountSet",
///     "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD", "Fee": "12", "Sequence": 1});
/// let signed = sign_transaction_async(&tx, &key).await?;
/// assert!(verify_transaction(&signed)?);
/// # Ok(())
/// # }
/// # fn block_on<F: core::future::Future>(f: F) -> F::Output {
/// #     use core::task::{Context, Poll, Waker};
/// #     let mut f = core::pin::pin!(f);
/// #     loop {
/// #         if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
/// #             return v;
/// #         }
/// #     }
/// # }
/// # block_on(run()).unwrap();
/// ```
///
/// # Errors
///
/// As [`sign_transaction`], and [`CoreError::SigningKeyFailed`] for a
/// signature that does not verify.
///
/// The signing data is computed when this function is called, with the
/// definitions active then ([`Definitions::scope`](crate::codec::Definitions::scope)),
/// not when the future is polled.
#[cfg(feature = "std")]
pub fn sign_transaction_async<'a, K: AsyncSigningKey + ?Sized>(
    tx_json: &'a serde_json::Value,
    key: &'a K,
) -> impl core::future::Future<Output = Result<serde_json::Value, CoreError>> + 'a {
    // Encoded now, with the definitions active at the call.
    let prepared = single_signing_data(tx_json, AsyncSigningKey::public_key(key));
    async move {
        let (tx, data) = prepared?;
        with_signature(tx, &super::signing_key::sign_with_async(key, &data).await?)
    }
}

/// The transaction a single key signs (`tx_json` with the key's
/// `SigningPubKey` and no `TxnSignature`), and what the signature covers.
#[cfg(feature = "std")]
pub(crate) fn single_signing_data(
    tx_json: &serde_json::Value,
    public_key: &[u8],
) -> Result<(serde_json::Value, Vec<u8>), CoreError> {
    let public_key = super::signing_key::checked_public_key(public_key)?;
    let mut tx = tx_json.clone();
    let obj = tx
        .as_object_mut()
        .ok_or_else(|| CoreError::CodecError("transaction must be a JSON object".to_string()))?;
    // A multi-signed transaction is signed by each signer, not by one key.
    if obj
        .get("Signers")
        .is_some_and(|s| !s.as_array().is_some_and(Vec::is_empty))
    {
        return Err(CoreError::ValidationError(
            "the transaction has Signers, so it is multi-signed: each signer signs it \
             for multi-signing instead"
                .to_string(),
        ));
    }
    obj.insert(
        "SigningPubKey".to_string(),
        serde_json::Value::String(hex::encode_upper(public_key)),
    );
    obj.remove("TxnSignature");
    // A transaction carries one signature: a new TxnSignature replaces a passkey's.
    #[cfg(feature = "passkey")]
    obj.remove("PasskeySignature");
    let data = crate::codec::encode_for_signing(&tx)?;
    Ok((tx, data))
}

/// `tx` with `signature` as its `TxnSignature`.
#[cfg(feature = "std")]
fn with_signature(
    mut tx: serde_json::Value,
    signature: &[u8],
) -> Result<serde_json::Value, CoreError> {
    let obj = tx
        .as_object_mut()
        .ok_or_else(|| CoreError::CodecError("transaction must be a JSON object".to_string()))?;
    obj.insert(
        "TxnSignature".to_string(),
        serde_json::Value::String(hex::encode_upper(signature)),
    );
    Ok(tx)
}

/// Sign `tx` as one of its multi-signers: `account`'s
/// [`Signer`](crate::transaction::models::Signer) entry, signed by `key`
/// (the account's master key or its regular key), for the transaction's
/// `Signers`. The transaction is signed with an empty `SigningPubKey` (a
/// missing one counts as empty), as `rippled`'s `sign_for` does.
///
/// ```
/// use xrpl_core::crypto::{sign_for_multisigning, verify_transaction, Keypair, Seed};
/// use serde_json::json;
///
/// // rU6K7V… signs for rHb9CJ… (whether it may is the signer list's to say).
/// let signer = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Fee": "24", "Sequence": 1, "SigningPubKey": ""});
/// let entry = sign_for_multisigning(&tx, &signer.classic_address(), &signer)?;
/// assert_eq!(entry.account, "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
/// let mut multisigned = tx.clone();
/// multisigned["Signers"] = json!([{"Signer": entry}]);
/// assert!(verify_transaction(&multisigned)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// The errors of
/// [`encode_for_multisigning`](crate::codec::encode_for_multisigning):
/// [`CoreError::ValidationError`] for a non-empty `SigningPubKey`, an
/// address error for an `account` that is not a classic address, and a
/// codec error for a field that does not encode; and the key's own errors,
/// as [`sign_transaction`].
#[cfg(feature = "std")]
pub fn sign_for_multisigning<K: SigningKey + ?Sized>(
    tx: &serde_json::Value,
    account: &str,
    key: &K,
) -> Result<crate::transaction::models::Signer, CoreError> {
    let public_key = super::signing_key::checked_public_key(SigningKey::public_key(key))?;
    let data = crate::codec::encode_for_multisigning(tx, account)?;
    let signature = super::signing_key::sign_with(key, &data)?;
    Ok(crate::transaction::models::Signer::new(
        account,
        hex::encode_upper(public_key),
        hex::encode_upper(signature),
    ))
}

/// [`sign_for_multisigning`] with an [`AsyncSigningKey`]; the signature is
/// checked against the key's public key, as in [`sign_transaction_async`].
///
/// ```
/// use xrpl_core::crypto::{sign_for_multisigning_async, verify_transaction, Keypair, Seed};
/// use serde_json::json;
///
/// # async fn run() -> Result<(), xrpl_core::CoreError> {
/// let key = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// let tx = json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Fee": "24", "Sequence": 1, "SigningPubKey": ""});
/// let entry = sign_for_multisigning_async(&tx, "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD", &key).await?;
/// let mut multisigned = tx.clone();
/// multisigned["Signers"] = json!([{"Signer": entry}]);
/// assert!(verify_transaction(&multisigned)?);
/// # Ok(())
/// # }
/// # fn block_on<F: core::future::Future>(f: F) -> F::Output {
/// #     use core::task::{Context, Poll, Waker};
/// #     let mut f = core::pin::pin!(f);
/// #     loop {
/// #         if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
/// #             return v;
/// #         }
/// #     }
/// # }
/// # block_on(run()).unwrap();
/// ```
///
/// # Errors
///
/// As [`sign_for_multisigning`], and [`CoreError::SigningKeyFailed`] for a
/// signature that does not verify.
///
/// The signing data is computed when this function is called, with the
/// definitions active then ([`Definitions::scope`](crate::codec::Definitions::scope)),
/// not when the future is polled.
#[cfg(feature = "std")]
pub fn sign_for_multisigning_async<'a, K: AsyncSigningKey + ?Sized>(
    tx: &'a serde_json::Value,
    account: &'a str,
    key: &'a K,
) -> impl core::future::Future<Output = Result<crate::transaction::models::Signer, CoreError>> + 'a
{
    // Encoded now, with the definitions active at the call.
    let prepared = super::signing_key::checked_public_key(AsyncSigningKey::public_key(key))
        .and_then(|public_key| {
            Ok((
                public_key,
                crate::codec::encode_for_multisigning(tx, account)?,
            ))
        });
    async move {
        let (public_key, data) = prepared?;
        let signature = super::signing_key::sign_with_async(key, &data).await?;
        Ok(crate::transaction::models::Signer::new(
            account,
            hex::encode_upper(public_key),
            hex::encode_upper(signature),
        ))
    }
}

/// Whether a signed transaction's signatures verify, as `rippled` checks
/// them (`STTx::checkSign`): the `TxnSignature` against the `SigningPubKey`
/// over the transaction's signing data; or, for a multi-signed transaction
/// (empty `SigningPubKey`, `Signers` set), each signer's signature over its
/// multi-signing data, with at most [`MAX_MULTISIGNERS`] signers in strictly
/// ascending account-ID order, none of them the transaction's own `Account`
/// (a repeat, the wrong order, too many signers or the account signing for
/// itself is `false`, as `rippled` refuses each). A
/// `Batch`'s `BatchSigners` are checked too
/// ([`verify_batch_signers`](crate::transaction::batch::verify_batch_signers)),
/// and so is a `LoanSet`'s `CounterpartySignature`
/// ([`verify_counterparty_signature`](crate::transaction::loan::verify_counterparty_signature))
/// under [`SigningRules::Current`](crate::transaction::loan::SigningRules::Current),
/// the rules of every public network; on a network without
/// `fixCleanup3_4_0`, or for a `LoanSet` from before the amendment was
/// enabled, check it with `verify_counterparty_signature` and
/// [`SigningRules::BeforeFixCleanup3_4_0`](crate::transaction::loan::SigningRules::BeforeFixCleanup3_4_0)
/// instead. A `LoanSet` with no `CounterpartySignature` is not refused here
/// (`rippled` refuses one outside a `Batch` as malformed, `temBAD_SIGNER`, not
/// for its signature).
///
/// This checks the cryptography only. Whether the key may sign for the
/// account (its master key, its regular key, or its signer list with enough
/// weight) is the ledger's to say. A `SponsorSignature` is not checked here
/// ([`transaction::sponsor`](crate::transaction::sponsor) checks it).
///
/// With the `pq` feature (XRPLF's `xrplf/quantum` branch at `683bd971f0`),
/// a `PQKeySet`'s `PQKeySignature` is checked too, and a signing key may be
/// a 21-byte account reference (the `pq_key` module). A reference to
/// the key a `PQKeySet` publishes verifies with that key; any other has no
/// key here, so a transaction whose signatures rest on one is an error:
/// check it with `verify_transaction_with_keys`, which takes the
/// `PQPublicKey` entries.
///
/// With the `passkey` feature, a transaction signed by a passkey (a P-256
/// `SigningPubKey`, a `PasskeySignature` and no `TxnSignature`) is checked as
/// xrpld 5f17c29 checks it: the clientDataJSON's type and challenge, then
/// the assertion's signature
/// ([`transaction::passkey`](crate::transaction::passkey)). The SDK reads
/// the clientDataJSON as strict JSON, so it says `false` to a few texts
/// xrpld's lenient reader takes and no browser writes (a comment, text
/// after the object). A `PasskeySignature` beside a `TxnSignature`, on a key
/// that is not P-256, on a multi-signed transaction, or inside a `Signer` or
/// `BatchSigner`, is `false`, as xrpld refuses each.
///
/// ```
/// use xrpl_core::crypto::{sign_transaction, verify_transaction, Keypair, Seed};
/// use serde_json::json;
///
/// let keypair = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// let tx = json!({"TransactionType": "Payment", "Account": keypair.classic_address(),
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1000000",
///     "Fee": "12", "Sequence": 1});
/// let mut signed = sign_transaction(&tx, &keypair)?;
/// assert!(verify_transaction(&signed)?);
/// signed["Amount"] = json!("2000000");
/// assert!(!verify_transaction(&signed)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a transaction with no signature (no
/// `TxnSignature` and no `Signers`) or with both. For one that `xrpld` marked
/// `"signatures_omitted": true` (read from a ledger with the
/// `WitnessSeparation` amendment, which stores transactions without their
/// signatures) the message says its signatures are omitted; for any other
/// that [`ledger::signatures_omitted`](crate::ledger::signatures_omitted)
/// matches, it says it is not signed and names that cause.
/// [`CoreError::InvalidHex`]
/// for a key or signature that is not hex, and a codec error when the
/// transaction does not encode; for a `CounterpartySignature`, the errors of
/// [`verify_counterparty_signature`](crate::transaction::loan::verify_counterparty_signature)
/// (one on a transaction other than a `LoanSet` among them); with the `pq`
/// feature, [`CoreError::ValidationError`] when a signature is by an account
/// reference this function cannot resolve.
#[cfg(feature = "std")]
pub fn verify_transaction(tx: &serde_json::Value) -> Result<bool, CoreError> {
    #[cfg(feature = "pq")]
    let mut verifier = super::verifier::Verifier::for_transaction(tx, None);
    #[cfg(not(feature = "pq"))]
    let mut verifier = super::verifier::Verifier::for_transaction(tx);
    let ok = transaction_signatures_valid(tx, &mut verifier, false)?;
    verifier.finish(ok)
}

/// What [`verify_transaction_with_keys`] found.
///
/// ```
/// use xrpl_core::crypto::SignatureCheck;
///
/// let unresolved = SignatureCheck::Unresolved { key_ids: vec![[7; 20]] };
/// assert!(!unresolved.is_valid());
/// assert!(SignatureCheck::Valid.is_valid());
/// ```
#[cfg(all(feature = "std", feature = "pq"))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SignatureCheck {
    /// Every signature verifies, each by reference resolved to its key.
    Valid,
    /// A signature does not verify, or the transaction is signed in a way
    /// `xrpld` refuses whatever the signatures (see [`verify_transaction`]),
    /// or a reference resolved to an entry that is not the key its key id
    /// names.
    Invalid,
    /// Every signature that could be checked verifies, but these account
    /// references (their key ids, in the order met) name keys the lookup did
    /// not find. `xrpld` defers such a transaction the same way: it does not
    /// relay or apply it while the key is unknown, and in a ledger it gives
    /// `terNO_PQ_KEY` (`STTx.cpp:479-482`, `Transactor.cpp:989-1020`,
    /// `PeerImp.cpp:3255-3262`).
    Unresolved {
        /// The key ids of the references that were not resolved.
        key_ids: Vec<[u8; 20]>,
    },
}

#[cfg(all(feature = "std", feature = "pq"))]
impl SignatureCheck {
    /// Whether every signature verified ([`SignatureCheck::Valid`]).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        matches!(self, Self::Valid)
    }
}

/// Whether a signed transaction's signatures verify, as `xrpld`'s
/// `STTx::checkSign` checks them on XRPLF's `xrplf/quantum` branch
/// (`683bd971f0`, `STTx.cpp:299-345`), with `keys` to find the key of each
/// **account reference**: a `SigningPubKey` of 21 bytes, `F1` ‖ key id, in
/// any signature object (see [`pq_key`](super::pq_key)).
///
/// Each signature is checked as `verifyAnyKey` checks it
/// (`STTx.cpp:461-490`): a key the ledger takes (33 or 1312 bytes) verifies
/// directly; a reference to the key a `PQKeySet` publishes verifies with that
/// key, with no lookup (proof (a)); any other reference asks `keys` for the
/// `PQPublicKey` entry of its key id, whose key must be type 2, 1312 bytes
/// and hash to that key id. Then, in `xrpld`'s order:
///
/// 1. the transaction's own signature, single or multi (as
///    [`verify_transaction`]);
/// 2. a `PQKeySet`'s `PQKeySignature` (proof (b)), by the key it publishes,
///    over [`pq_key_signature_data`](crate::transaction::pq_key_set::pq_key_signature_data);
/// 3. a `LoanSet`'s `CounterpartySignature`, and a `SponsorSignature`
///    (single or multi), under the rules of every public network
///    (`fixCleanup3_4_0` enabled; see
///    [`SigningRules`](crate::transaction::loan::SigningRules));
/// 4. a `Batch`'s `BatchSigners`.
///
/// This checks `SponsorSignature`, which [`verify_transaction`] leaves out.
/// As there, whether a key may sign for its account (master key, regular
/// key, signer list) is the ledger's to say; so is whether the `Quantum`
/// amendment is enabled, without which `xrpld` refuses every reference.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::pq_key::{AccountReference, PqKeys};
/// use xrpl_core::crypto::{sign_transaction, verify_transaction_with_keys, KeyType, Keypair,
///     Seed, SignatureCheck};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([3; 16], KeyType::Dilithium))?;
/// let tx = json!({"TransactionType": "AccountSet", "Account": keys.classic_address(),
///     "Fee": "10", "Sequence": 1});
/// let signed = sign_transaction(&tx, &AccountReference::new(keys.clone())?)?;
/// // With the published key, the reference resolves and the signature verifies.
/// let published = PqKeys::new([keys.public_key().to_vec()]);
/// assert_eq!(verify_transaction_with_keys(&signed, &published)?, SignatureCheck::Valid);
/// // Without it, the signature cannot be checked.
/// let check = verify_transaction_with_keys(&signed, &PqKeys::default())?;
/// assert_eq!(check, SignatureCheck::Unresolved { key_ids: vec![*keys.account_id().as_bytes()] });
/// // A key that is not the one the reference names: invalid.
/// let other = Keypair::from_seed(&Seed::from_bytes([4; 16], KeyType::Dilithium))?;
/// let liar = |_: &[u8; 20]| Some(xrpl_core::crypto::pq_key::PqPublicKeyEntry::ml_dsa_44(
///     other.public_key().to_vec()));
/// assert_eq!(verify_transaction_with_keys(&signed, &liar)?, SignatureCheck::Invalid);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// As [`verify_transaction`] (an unresolved reference is
/// [`SignatureCheck::Unresolved`], not an error), and those of
/// [`verify_sponsor_signature`](crate::transaction::sponsor::verify_sponsor_signature)
/// for a malformed `SponsorSignature`.
#[cfg(all(feature = "std", feature = "pq"))]
pub fn verify_transaction_with_keys(
    tx: &serde_json::Value,
    keys: &dyn super::pq_key::PqKeyLookup,
) -> Result<SignatureCheck, CoreError> {
    let mut verifier = super::verifier::Verifier::for_transaction(tx, Some(keys));
    if !transaction_signatures_valid(tx, &mut verifier, true)? {
        return Ok(SignatureCheck::Invalid);
    }
    let key_ids = verifier.into_unresolved();
    Ok(if key_ids.is_empty() {
        SignatureCheck::Valid
    } else {
        SignatureCheck::Unresolved { key_ids }
    })
}

/// The checks of [`verify_transaction`] (and, with `sponsor`, of a
/// `SponsorSignature`), each signature through `verifier`.
#[cfg(feature = "std")]
fn transaction_signatures_valid(
    tx: &serde_json::Value,
    verifier: &mut super::verifier::Verifier<'_>,
    sponsor: bool,
) -> Result<bool, CoreError> {
    use crate::codec::encode_for_multisigning;
    let invalid = |m: &str| CoreError::ValidationError(m.to_string());
    fn text<'a>(v: Option<&'a serde_json::Value>, name: &str) -> Result<&'a str, CoreError> {
        v.and_then(serde_json::Value::as_str)
            .ok_or_else(|| CoreError::ValidationError(format!("{name} is missing or not a string")))
    }
    let hex = |s: &str| hex::decode(s).map_err(|e| CoreError::InvalidHex(e.to_string()));
    let signers = tx
        .get("Signers")
        .and_then(serde_json::Value::as_array)
        .filter(|s| !s.is_empty());
    let single = tx.get("TxnSignature").is_some();
    let signed = match (single, signers) {
        (true, Some(_)) => {
            return Err(invalid(
                "the transaction has both a TxnSignature and Signers",
            ))
        }
        // A passkey's signature (the `passkey` feature): xrpld's R2 and R3.
        #[cfg(feature = "passkey")]
        _ if tx.get("PasskeySignature").is_some() => {
            match crate::transaction::passkey::signed_message(tx, single || signers.is_some())? {
                Some(signed) => verifier.verify(&signed.key, &signed.message, &signed.signature)?,
                None => false,
            }
        }
        (false, None) if tx.get("signatures_omitted") == Some(&serde_json::Value::Bool(true)) => {
            return Err(invalid(
                "the transaction's signatures are omitted (\"signatures_omitted\": true): a \
                 ledger with the WitnessSeparation amendment stores transactions without them, \
                 so they cannot be checked; fetch the full transaction instead",
            ))
        }
        (false, None) if crate::ledger::signatures_omitted(tx) => {
            return Err(invalid(
                "the transaction is not signed: it has no TxnSignature and no Signers (if it \
                 was read from a ledger with the WitnessSeparation amendment, its signatures \
                 were omitted there; fetch the full transaction)",
            ))
        }
        (false, None) => return Err(invalid("the transaction is not signed")),
        (true, None) => {
            let key = hex(text(tx.get("SigningPubKey"), "SigningPubKey")?)?;
            let signature = hex(text(tx.get("TxnSignature"), "TxnSignature")?)?;
            if key.is_empty() {
                return Ok(false);
            }
            verifier.verify(&key, &crate::codec::encode_for_signing(tx)?, &signature)?
        }
        (false, Some(signers)) => {
            if !text(tx.get("SigningPubKey"), "SigningPubKey")?.is_empty() {
                return Ok(false);
            }
            // rippled's bounds (STTx::maxMultiSigners).
            if signers.len() > MAX_MULTISIGNERS {
                return Ok(false);
            }
            let own = tx
                .get("Account")
                .and_then(serde_json::Value::as_str)
                .map(crate::address::decode_account_id)
                .transpose()?;
            let mut previous: Option<[u8; 20]> = None;
            let mut all = true;
            for entry in signers {
                let signer = entry.get("Signer").unwrap_or(entry);
                // A Signer's template has no PasskeySignature (invalidTransaction).
                #[cfg(feature = "passkey")]
                if signer.get("PasskeySignature").is_some() {
                    return Ok(false);
                }
                let account = text(signer.get("Account"), "a signer's Account")?;
                let id = crate::address::decode_account_id(account)?;
                // An account may not multi-sign for itself ("Invalid
                // multisigner"), and the signers are in strictly ascending
                // account-ID order.
                if own == Some(id) || previous.is_some_and(|p| p >= id) {
                    return Ok(false);
                }
                previous = Some(id);
                let key = hex(text(
                    signer.get("SigningPubKey"),
                    "a signer's SigningPubKey",
                )?)?;
                let signature = hex(text(signer.get("TxnSignature"), "a signer's TxnSignature")?)?;
                let data = encode_for_multisigning(tx, account)?;
                all &= verifier.verify(&key, &data, &signature)?;
            }
            all
        }
    };
    // A PQKeySet's proof (b): the key it publishes signs as Account's own
    // multi-signer would (STTx.cpp:316-324).
    #[cfg(feature = "pq")]
    let signed = if signed
        && crate::transaction::pq_key_set::signature_field().is_some_and(|f| tx.get(f).is_some())
    {
        crate::transaction::pq_key_set::pq_key_signature_valid(tx, verifier)?
    } else {
        signed
    };
    let signed = if signed && tx.get("CounterpartySignature").is_some() {
        crate::transaction::loan::counterparty_signature_valid(
            tx,
            crate::transaction::loan::SigningRules::Current,
            verifier,
        )?
    } else {
        signed
    };
    let signed = if sponsor && signed && tx.get("SponsorSignature").is_some() {
        crate::transaction::sponsor::sponsor_signature_valid(
            tx,
            crate::transaction::loan::SigningRules::Current,
            verifier,
        )?
    } else {
        signed
    };
    if signed && tx.get("BatchSigners").is_some() {
        // Nor has a BatchSigner's (invalidTransaction).
        #[cfg(feature = "passkey")]
        if crate::transaction::passkey::in_batch_signer(tx) {
            return Ok(false);
        }
        return crate::transaction::batch::batch_signers_valid(tx, verifier);
    }
    Ok(signed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[cfg(feature = "std")]
    #[test]
    fn seed_roundtrip_secp256k1() {
        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let encoded = seed.to_base58();
        let decoded = Seed::from_base58(&encoded).unwrap();
        assert_eq!(decoded.key_type(), KeyType::Secp256k1);
        assert_eq!(decoded.as_bytes(), seed.as_bytes());
        assert_eq!(decoded.to_base58(), encoded);
    }

    #[cfg(feature = "std")]
    #[test]
    fn seed_roundtrip_ed25519() {
        let seed = Seed::generate();
        let encoded = seed.to_base58();
        let decoded = Seed::from_base58(&encoded).unwrap();
        assert_eq!(decoded.key_type(), KeyType::Ed25519);
        assert_eq!(decoded.as_bytes(), seed.as_bytes());
        assert_eq!(decoded.to_base58(), encoded);
    }

    #[cfg(feature = "std")]
    #[test]
    fn address_derivation_secp256k1() {
        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let keypair = Keypair::from_seed(&seed).unwrap();
        let address = keypair.classic_address();
        // XRPL classic addresses always start with 'r' and are 25-35 chars
        assert!(address.starts_with('r'));
        assert!(address.len() >= 25 && address.len() <= 35);
        // Derivation is deterministic: same seed produces same address
        let keypair2 = Keypair::from_seed(&seed).unwrap();
        assert_eq!(keypair2.classic_address(), address);
    }

    #[cfg(feature = "std")]
    #[test]
    fn address_derivation_ed25519() {
        let seed = Seed::generate();
        let keypair = Keypair::from_seed(&seed).unwrap();
        let address = keypair.classic_address();
        // XRPL classic addresses always start with 'r' and are 25-35 chars
        assert!(address.starts_with('r'));
        assert!(address.len() >= 25 && address.len() <= 35);
        // Derivation is deterministic: same seed produces same address
        let keypair2 = Keypair::from_seed(&seed).unwrap();
        assert_eq!(keypair2.classic_address(), address);
    }

    #[cfg(feature = "std")]
    #[test]
    fn sign_verify_roundtrip_ed25519() {
        let seed = Seed::generate();
        let keypair = Keypair::from_seed(&seed).unwrap();

        let message = b"test transaction data";
        let sig = keypair.sign_message(message).unwrap();
        assert!(keypair.verify_message(message, &sig).unwrap());
    }

    #[cfg(feature = "std")]
    #[test]
    fn sign_verify_roundtrip_secp256k1() {
        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let keypair = Keypair::from_seed(&seed).unwrap();

        let message = b"test transaction data";
        let sig = keypair.sign_message(message).unwrap();
        assert!(keypair.verify_message(message, &sig).unwrap());
        assert!(!keypair.verify_message(b"other data", &sig).unwrap());
    }

    // Known answers. Keys, addresses and the "test message" signatures are
    // xrpl.js's ripple-keypairs fixtures (test/fixtures/api.json); rippled's
    // wallet_propose derives the same keys and addresses. The fixture writes
    // private keys with a type byte (00 / ED) that the keypair does not hold.
    const SECP_SEED: &str = "sp5fghtJtpUorTwvof1NpDXAzNwf5";
    const SECP_ADDRESS: &str = "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1";
    const ED_SEED: &str = "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r";
    const ED_ADDRESS: &str = "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD";

    fn known_keypair(
        seed: &str,
        key_type: KeyType,
        private_key: &str,
        public_key: &str,
        address: &str,
    ) -> Keypair {
        let seed = Seed::from_base58(seed).unwrap();
        assert_eq!(seed.key_type(), key_type);
        let keypair = Keypair::from_seed(&seed).unwrap();
        assert_eq!(hex::encode_upper(keypair.private_key()), private_key[2..]);
        assert_eq!(hex::encode_upper(keypair.public_key()), public_key);
        // The secret key alone gives the same pair.
        let again = Keypair::from_private_key(key_type, keypair.private_key()).unwrap();
        assert_eq!(again.public_key(), keypair.public_key());
        assert_eq!(keypair.classic_address(), address);
        keypair
    }

    #[test]
    fn known_answer_secp256k1_keys_address_and_signature() {
        let keypair = known_keypair(
            SECP_SEED,
            KeyType::Secp256k1,
            "00D78B9735C3F26501C7337B8A5727FD53A6EFDBC6AA55984F098488561F985E23",
            "030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435",
            SECP_ADDRESS,
        );
        // secp256k1 signs SHA512Half(message) (RFC 6979, low S).
        let sig = "30440220583A91C95E54E6A651C47BEC22744E0B101E2C4060E7B08F6341657DAD9BC3EE02207D1489C7395DB0188D3A56A977ECBA54B36FA9371B40319655B1B4429E33EF2D";
        assert_eq!(
            hex::encode_upper(keypair.sign_message(b"test message").unwrap()),
            sig
        );
        assert!(keypair
            .verify_message(b"test message", &hex::decode(sig).unwrap())
            .unwrap());
        // The raw primitive over the hash is the same signature.
        let hash = sha512_half(b"test message");
        assert_eq!(
            hex::encode_upper(super::super::secp256k1::sign(keypair.private_key(), &hash).unwrap()),
            sig
        );
    }

    #[test]
    fn known_answer_ed25519_keys_address_and_signature() {
        let keypair = known_keypair(
            ED_SEED,
            KeyType::Ed25519,
            "EDB4C4E046826BD26190D09715FC31F4E6A728204EADD112905B08B14B7F15C4F3",
            "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63",
            ED_ADDRESS,
        );
        // Ed25519 signs the message itself, with no hash first.
        let sig = "CB199E1BFD4E3DAA105E4832EEDFA36413E1F44205E4EFB9E27E826044C21E3E2E848BBC8195E8959BADF887599B7310AD1B7047EF11B682E0D068F73749750E";
        assert_eq!(
            hex::encode_upper(keypair.sign_message(b"test message").unwrap()),
            sig
        );
        assert!(keypair
            .verify_message(b"test message", &hex::decode(sig).unwrap())
            .unwrap());
    }

    // rippled 3.4.1 signed this Payment with the seeds above (`sign`, offline).
    // Both schemes are deterministic, so the blobs must match byte for byte.
    #[cfg(feature = "std")]
    fn signed_blob(seed: &str, account: &str) -> String {
        let keypair = Keypair::from_seed(&Seed::from_base58(seed).unwrap()).unwrap();
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": account,
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "Amount": "1000000",
            "Fee": "12",
            "Sequence": 1,
            "Flags": 0
        });
        let signed = sign_transaction(&tx, &keypair).unwrap();
        hex::encode_upper(crate::codec::encode_transaction_json(&signed).unwrap())
    }

    #[cfg(feature = "std")]
    #[test]
    fn sign_transaction_matches_rippled_secp256k1() {
        assert_eq!(
            signed_blob(SECP_SEED, SECP_ADDRESS),
            "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8"
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn sign_transaction_matches_rippled_ed25519() {
        assert_eq!(
            signed_blob(ED_SEED, ED_ADDRESS),
            "120000220000000024000000016140000000000F424068400000000000000C7321ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A637440A7C427E6D84B1DB144466DF589D88C2F4CFC530743015EF5E5C31587FDA5334EB5A7E9C418DC17702A56860C28EEC2475098106330504543CEF0965D27EF570C8114D28B177E48D9A8D057E70F7E464B498367281B988314B5F762798A53D543A014CAF8B297CFF8F2F937E8"
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn sign_transaction_produces_valid_blob() {
        use serde_json::json;

        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let keypair = Keypair::from_seed(&seed).unwrap();

        // Use a second generated seed for the destination address
        let dest_seed = Seed::generate();
        let dest_keypair = Keypair::from_seed(&dest_seed).unwrap();

        let tx = json!({
            "TransactionType": "Payment",
            "Account": keypair.classic_address(),
            "Destination": dest_keypair.classic_address(),
            "Amount": "1000000",
            "Fee": "12",
            "Sequence": 1,
            "Flags": 0
        });

        let signed = sign_transaction(&tx, &keypair).unwrap();

        // Should have both SigningPubKey and TxnSignature
        assert!(signed["SigningPubKey"].is_string());
        assert!(signed["TxnSignature"].is_string());

        // TxnSignature should be non-empty hex
        let sig_hex = signed["TxnSignature"].as_str().unwrap();
        assert!(!sig_hex.is_empty());
        assert!(hex::decode(sig_hex).is_ok());
    }

    /// `{:?}` on a seed or key pair never shows a secret.
    #[test]
    fn debug_shows_no_secret() {
        let seed = Seed::from_base58(SECP_SEED).unwrap();
        let keypair = Keypair::from_seed(&seed).unwrap();
        let (s, k) = (format!("{seed:?}"), format!("{keypair:?}"));
        assert!(s.contains("REDACTED") && !s.contains("1, 2, 3"), "{s}");
        let secret = hex::encode_upper(keypair.private_key());
        assert!(k.contains("REDACTED") && !k.contains(&secret), "{k}");
        assert!(!k.contains("215, 139"), "{k}");
    }

    /// secp256k1 signs exactly a 32-byte hash. The ECDSA primitive would
    /// use only the first 32 bytes of a longer input, so a signature over
    /// one message would verify for any message sharing those bytes.
    #[test]
    fn secp256k1_refuses_anything_but_a_32_byte_hash() {
        use super::super::secp256k1;
        let keypair = Keypair::from_seed(&Seed::from_base58(SECP_SEED).unwrap()).unwrap();
        let mut m1 = vec![0xAAu8; 32];
        m1.extend_from_slice(b"pay 1 XRP");
        let mut m2 = vec![0xAAu8; 32];
        m2.extend_from_slice(b"pay 1000000 XRP to mallory");
        assert!(secp256k1::sign(keypair.private_key(), &m1).is_err());
        assert!(secp256k1::sign(keypair.private_key(), &m1[..20]).is_err());
        let sig = keypair.sign_message(&m1).unwrap();
        assert!(keypair.verify_message(&m1, &sig).unwrap());
        assert!(!keypair.verify_message(&m2, &sig).unwrap());
        assert!(secp256k1::verify(keypair.public_key(), &m2, &sig).is_err());
        // Only rippled's 33-byte compressed public keys.
        let uncompressed = {
            use k256::elliptic_curve::sec1::ToSec1Point;
            k256::PublicKey::from_sec1_bytes(keypair.public_key())
                .unwrap()
                .to_sec1_point(false)
                .as_bytes()
                .to_vec()
        };
        assert!(secp256k1::verify(&uncompressed, &sha512_half(&m1), &sig).is_err());
    }

    /// A 33-byte key whose first byte names no key type is refused as one,
    /// not as a secp256k1 key of the wrong length ("expected 33 bytes, got
    /// 33"), by verify_signing_data and by secp256k1::verify.
    #[test]
    fn an_unknown_33_byte_key_is_an_unknown_key_type() {
        use super::super::secp256k1;
        let taken: &[u8] = if cfg!(feature = "slhdsa") {
            &[0x02, 0x03, 0xED, 0xF5]
        } else {
            &[0x02, 0x03, 0xED]
        };
        for first in (0..=255u8).filter(|b| !taken.contains(b)) {
            let mut key = [0x11u8; 33];
            key[0] = first;
            let refused = verify_signing_data(&key, b"data", &[0x30; 70]).unwrap_err();
            let text = format!("{refused}");
            assert!(
                matches!(refused, CoreError::UnknownKeyType(_)),
                "{first:02X}: {text}"
            );
            assert!(!text.contains("expected 33 bytes"), "{text}");
            if !(cfg!(feature = "pq") && first == 0xF2) {
                assert!(text.contains(&format!("starting 0x{first:02X}")), "{text}");
            }
            assert!(matches!(
                secp256k1::verify(&key, &[0; 32], &[0x30; 70]),
                Err(CoreError::UnknownKeyType(_))
            ));
        }
        // Other lengths are still a wrong length, for secp256k1.
        assert!(matches!(
            secp256k1::verify(&[0x02; 34], &[0; 32], &[0x30; 70]),
            Err(CoreError::InvalidKeyLength {
                expected: 33,
                got: 34
            })
        ));
    }

    #[cfg(feature = "std")]
    #[test]
    fn a_keypair_from_a_secret_key_has_its_public_key() {
        for key_type in [KeyType::Ed25519, KeyType::Secp256k1] {
            let keypair = Keypair::from_seed(&Seed::generate_with_type(key_type)).unwrap();
            let again = Keypair::from_private_key(key_type, keypair.private_key()).unwrap();
            assert_eq!(again.public_key(), keypair.public_key());
            assert_eq!(again.classic_address(), keypair.classic_address());
        }
        assert!(Keypair::from_private_key(KeyType::Secp256k1, &[0u8; 32]).is_err());
        assert!(Keypair::from_private_key(KeyType::Ed25519, &[1u8; 31]).is_err());
    }

    #[cfg(feature = "std")]
    #[test]
    fn a_multi_signed_transaction_is_not_single_signed() {
        let keypair = Keypair::from_seed(&Seed::from_base58(SECP_SEED).unwrap()).unwrap();
        let tx = serde_json::json!({"TransactionType": "AccountSet", "Account": SECP_ADDRESS,
            "Fee": "12", "Sequence": 1, "SigningPubKey": "",
            "Signers": [{"Signer": {"Account": ED_ADDRESS, "SigningPubKey": "ED01", "TxnSignature": "AA"}}]});
        assert!(sign_transaction(&tx, &keypair).is_err());
    }
}
