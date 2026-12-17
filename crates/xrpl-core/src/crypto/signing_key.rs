//! [`SigningKey`] and [`AsyncSigningKey`]: what signs, in memory or not.

#[cfg(feature = "std")]
use super::signing::verify_signing_data;
use super::signing::Keypair;
use crate::{CoreError, MaybeSend};
use core::future::Future;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// A key that signs XRPL signing data, synchronously: a [`Keypair`] (and
/// the SDK's `Wallet`), or a key of your own that never leaves an HSM or a
/// hardware wallet. Every signing function here and in `halcyon-xrpl-sdk`
/// takes one, and every `SigningKey` is an [`AsyncSigningKey`] too.
///
/// A key signs XRPL signing data (a hash prefix and serialized fields) as
/// `rippled` verifies it: an Ed25519 key signs the data itself; a
/// secp256k1 key signs SHA-512Half of the data
/// ([`sha512_half`](super::sha512_half)) and returns a DER signature; with
/// the `pq` feature, an ML-DSA-44 (dilithium) key signs the data itself
/// (FIPS 204 pure ML-DSA with an empty context) and returns 2420 bytes; with
/// the `falcon` feature, a Falcon-512 key signs the data itself too and
/// returns a padded 666-byte signature; with the `mldsa65` feature, an
/// ML-DSA-65 key signs the data itself (pure, empty context) and returns
/// 3309 bytes; with the `slhdsa` feature, an SLH-DSA-SHA2-128s key signs the
/// data itself (pure, empty context) and returns 7856 bytes; with the
/// `shrincs` feature, a SHRINCS key signs SHA-512Half of the data, as a
/// secp256k1 key does, on SHRINCS's stateless path (empty context, no added
/// randomness) and returns 5,777 bytes. A
/// secp256k1 signature with a high S is fine: the signing functions turn it
/// into the low-S form `rippled` requires.
///
/// ```
/// # #[cfg(feature = "std")] {
/// use xrpl_core::crypto::{secp256k1, sha512_half, SigningKey};
/// use xrpl_core::CoreError;
///
/// /// A key on a device. (Here a stand-in holds the secret, to keep the
/// /// example self-contained.)
/// struct Device {
///     public_key: Vec<u8>,
///     secret: Vec<u8>,
/// }
///
/// impl SigningKey for Device {
///     fn public_key(&self) -> &[u8] {
///         &self.public_key
///     }
///
///     fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
///         // A secp256k1 device signs the 32-byte digest and returns DER.
///         secp256k1::sign(&self.secret, &sha512_half(data))
///     }
/// }
///
/// let keys = xrpl_core::crypto::Keypair::from_seed(
///     &xrpl_core::crypto::Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?,
/// )?;
/// let device = Device { public_key: keys.public_key().to_vec(), secret: keys.private_key().to_vec() };
/// let tx = serde_json::json!({
///     "TransactionType": "Payment",
///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000", "Fee": "12", "Sequence": 1,
/// });
/// let signed = xrpl_core::crypto::sign_transaction(&tx, &device)?;
/// assert!(xrpl_core::crypto::verify_transaction(&signed)?);
/// # }
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
pub trait SigningKey {
    /// The public key as the XRP Ledger writes it (`SigningPubKey`): 33
    /// bytes, `0xED` and the key for Ed25519, the compressed point (`0x02`
    /// or `0x03`, then X) for secp256k1; with the `pq` feature, the raw 1312
    /// bytes of an ML-DSA-44 (dilithium) key; with the `falcon` feature, the
    /// raw 897 bytes of a Falcon-512 key (starting `0x09`).
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed, SigningKey};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// let public_key = SigningKey::public_key(&keys);
    /// assert_eq!(public_key.len(), 33);
    /// assert_eq!(public_key[0], 0x03);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    fn public_key(&self) -> &[u8];

    /// Sign XRPL signing data: Ed25519 over `data` itself, secp256k1 over
    /// SHA-512Half of `data` (DER); with the `pq` feature, ML-DSA-44 over
    /// `data` itself (pure, empty context, 2420 bytes).
    ///
    /// ```
    /// use xrpl_core::crypto::{verify_signing_data, Keypair, Seed, SigningKey};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// let data = b"XRPL signing data";
    /// let signature = SigningKey::sign_signing_data(&keys, data)?;
    /// assert!(verify_signing_data(SigningKey::public_key(&keys), data, &signature)?);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Whatever the key fails with; an error of your own goes in
    /// [`CoreError::SigningKeyFailed`] (`CoreError::SigningKeyFailed(e.into())`).
    fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError>;

    /// The public key that verifies this key's signatures. It is
    /// [`public_key`](Self::public_key) itself (the default) for every key
    /// except one that signs **by reference** (the `pq` feature): there
    /// `public_key` is the 21-byte account reference `F1` ‖ key id that the
    /// transaction carries, and this is the 1312-byte ML-DSA-44 key it names
    /// (see `pq_key::AccountReference`). The signing functions check that the
    /// reference names this key, and an async signature is verified with it.
    ///
    /// ```
    /// use xrpl_core::crypto::{Keypair, Seed, SigningKey};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// assert_eq!(SigningKey::verifying_key(&keys), SigningKey::public_key(&keys));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    fn verifying_key(&self) -> &[u8] {
        self.public_key()
    }
}

/// A key that signs XRPL signing data asynchronously: a remote key (a cloud
/// KMS, a signing service). It signs as a [`SigningKey`] does, and every
/// `SigningKey` is one. Implement it with `async fn sign_signing_data`; on
/// native targets its future must be `Send`.
///
/// A signature from an `AsyncSigningKey` is checked against its public key
/// before it is used, so a key that signs the wrong thing (the data where
/// it should sign the digest, or with another key) fails here, with
/// [`CoreError::SigningKeyFailed`], not on the network.
///
/// ```
/// # #[cfg(feature = "std")] {
/// use xrpl_core::crypto::{secp256k1, sha512_half, AsyncSigningKey};
/// use xrpl_core::CoreError;
///
/// /// A key held by a signing service. (Here a stand-in holds the secret,
/// /// to keep the example self-contained.)
/// struct RemoteKey {
///     public_key: Vec<u8>, // fetched once, when the key is set up
///     secret: Vec<u8>,
/// }
///
/// impl AsyncSigningKey for RemoteKey {
///     fn public_key(&self) -> &[u8] {
///         &self.public_key
///     }
///
///     async fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
///         // A secp256k1 KMS signs the 32-byte digest (message type
///         // "DIGEST") and returns DER; its own errors go in with `.into()`.
///         let digest = sha512_half(data);
///         secp256k1::sign(&self.secret, &digest)
///             .map_err(|e| CoreError::SigningKeyFailed(e.to_string().into()))
///     }
/// }
///
/// # async fn run() -> Result<(), CoreError> {
/// # let keys = xrpl_core::crypto::Keypair::from_seed(
/// #     &xrpl_core::crypto::Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?,
/// # )?;
/// # let key = RemoteKey { public_key: keys.public_key().to_vec(), secret: keys.private_key().to_vec() };
/// let tx = serde_json::json!({
///     "TransactionType": "Payment",
///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000", "Fee": "12", "Sequence": 1,
/// });
/// let signed = xrpl_core::crypto::sign_transaction_async(&tx, &key).await?;
/// assert!(xrpl_core::crypto::verify_transaction(&signed)?);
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
/// # }
/// ```
pub trait AsyncSigningKey {
    /// The public key as the XRP Ledger writes it (see
    /// [`SigningKey::public_key`]). Fetch it once, when the key is set up.
    ///
    /// ```
    /// use xrpl_core::crypto::{AsyncSigningKey, Keypair, Seed};
    ///
    /// // Every `SigningKey` is an `AsyncSigningKey`.
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// let public_key = AsyncSigningKey::public_key(&keys);
    /// assert_eq!(public_key, keys.public_key());
    /// assert_eq!(public_key[0], 0xED);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    fn public_key(&self) -> &[u8];

    /// Sign XRPL signing data: Ed25519 over `data` itself, secp256k1 over
    /// SHA-512Half of `data` (DER); with the `pq` feature, ML-DSA-44 over
    /// `data` itself (pure, empty context, 2420 bytes).
    ///
    /// ```
    /// use xrpl_core::crypto::{verify_signing_data, AsyncSigningKey, Keypair, Seed};
    ///
    /// # async fn run() -> Result<(), xrpl_core::CoreError> {
    /// let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
    /// let data = b"XRPL signing data";
    /// let signature = AsyncSigningKey::sign_signing_data(&keys, data).await?;
    /// assert!(verify_signing_data(keys.public_key(), data, &signature)?);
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
    /// Whatever the key fails with; an error of your own goes in
    /// [`CoreError::SigningKeyFailed`] (`CoreError::SigningKeyFailed(e.into())`).
    fn sign_signing_data(
        &self,
        data: &[u8],
    ) -> impl Future<Output = Result<Vec<u8>, CoreError>> + MaybeSend;

    /// The public key that verifies this key's signatures: see
    /// [`SigningKey::verifying_key`]. A remote ML-DSA-44 key that signs by
    /// reference (the `pq` feature) returns the 21-byte reference from
    /// [`public_key`](Self::public_key) and its 1312-byte key here; its
    /// signatures are verified with this key before they are used.
    ///
    /// ```
    /// use xrpl_core::crypto::{AsyncSigningKey, Keypair, Seed};
    ///
    /// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// assert_eq!(AsyncSigningKey::verifying_key(&keys), keys.public_key());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    fn verifying_key(&self) -> &[u8] {
        self.public_key()
    }
}

impl<K: SigningKey + ?Sized> AsyncSigningKey for K {
    fn public_key(&self) -> &[u8] {
        SigningKey::public_key(self)
    }

    fn sign_signing_data(
        &self,
        data: &[u8],
    ) -> impl Future<Output = Result<Vec<u8>, CoreError>> + MaybeSend {
        core::future::ready(SigningKey::sign_signing_data(self, data))
    }

    fn verifying_key(&self) -> &[u8] {
        SigningKey::verifying_key(self)
    }
}

impl SigningKey for Keypair {
    fn public_key(&self) -> &[u8] {
        Keypair::public_key(self)
    }

    fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        Keypair::sign_signing_data(self, data)
    }

    fn verifying_key(&self) -> &[u8] {
        Keypair::verifying_key(self)
    }
}

/// The key's public key, if it is one the XRP Ledger takes as a
/// `SigningPubKey`: 33 bytes, starting `0xED` (Ed25519) or `0x02` / `0x03`
/// (secp256k1, compressed); with the `pq` feature, also 1312 bytes
/// (ML-DSA-44, told by its length alone, as `rippled`'s `publicKeyType`
/// does) or a 21-byte account reference `F1` ‖ key id (`xrpld`
/// `xrplf/quantum` @`683bd971f0`, `PQPublicKey.cpp:50-54`). The 1314-byte key
/// form and the 33-byte validator reference are not signing keys
/// (`STTx.cpp:451-453`). With the `falcon` feature, also 897 bytes starting
/// `0x09` (Falcon-512, `keyAlgorithmOf`, `KeyAlgorithm.cpp:31-42` of
/// `xrplf/falcon`; Falcon has no reference form). With the `slhdsa` feature,
/// also 33 bytes starting `0xF5` (SLH-DSA-SHA2-128s), and with the `mldsa65`
/// feature 1952 bytes (ML-DSA-65, by its length alone), and with the
/// `shrincs` feature 49 bytes starting `0xF7` (SHRINCS): `publicKeyType`,
/// `PublicKey.cpp:293-294, 311-315` of AlphaNet's build.
///
/// A weak Ed25519 key ([`is_weak_public_key`](super::ed25519::is_weak_public_key):
/// a point of small order, or a `y` that is not reduced) is refused: anyone
/// can make a signature that verifies against it without a secret key, and
/// `rippled` 3.5.0 refuses a transaction signed or multi-signed with one once
/// `fixCleanup3_5_0` is enabled (`temBAD_SIGNATURE`,
/// `preflightCheckSigningKeys`, `Transactor.cpp:149-153` and `:168-172` at
/// `xrplf/quantum` @`ab285170bf`). A key derived from a seed or a secret key
/// is never weak, so only a [`SigningKey`] of one's own can report one.
#[cfg(feature = "std")]
pub(crate) fn checked_public_key(public_key: &[u8]) -> Result<&[u8], CoreError> {
    match public_key {
        [0xED, ..] if public_key.len() == 33 && super::ed25519::is_weak_public_key(public_key) => {
            Err(CoreError::SigningKeyFailed(WEAK_ED25519_KEY.into()))
        }
        [0xED | 0x02 | 0x03, ..] if public_key.len() == 33 => Ok(public_key),
        #[cfg(feature = "pq")]
        _ if public_key.len() == super::dilithium::PUBLIC_KEY_LEN => Ok(public_key),
        #[cfg(feature = "falcon")]
        _ if super::falcon::is_public_key(public_key) => Ok(public_key),
        #[cfg(feature = "slhdsa")]
        _ if super::slhdsa::is_public_key(public_key) => Ok(public_key),
        #[cfg(feature = "mldsa65")]
        _ if super::mldsa65::is_public_key(public_key) => Ok(public_key),
        #[cfg(feature = "shrincs")]
        _ if super::shrincs::is_public_key(public_key) => Ok(public_key),
        #[cfg(feature = "passkey")]
        _ if super::p256::is_public_key(public_key) => Ok(public_key),
        #[cfg(feature = "pq")]
        _ if super::pq_key::account_reference_key_id(public_key).is_some() => Ok(public_key),
        _ => Err(CoreError::SigningKeyFailed(untaken_public_key().into())),
    }
}

/// The key's public key (as [`checked_public_key`]) and the key that
/// verifies its signatures: the same key, or, for an account reference, the
/// 1312-byte ML-DSA-44 key whose key id the reference carries.
#[cfg(feature = "std")]
fn checked_keys<'a>(
    public_key: &'a [u8],
    verifying_key: &'a [u8],
) -> Result<(&'a [u8], &'a [u8]), CoreError> {
    let public_key = checked_public_key(public_key)?;
    #[cfg(feature = "pq")]
    if let Some(id) = super::pq_key::account_reference_key_id(public_key) {
        let names_it = match super::pq_key::key_form_type(verifying_key) {
            // A UOV key verifies as its key form, whose key id hashes it.
            Some(super::pq_key::UOV_IP) => super::pq_key::key_id(verifying_key).ok() == Some(id),
            // An ML-DSA-44 key verifies as its 1312 raw bytes.
            Some(_) => false,
            None => {
                verifying_key.len() == super::dilithium::PUBLIC_KEY_LEN
                    && super::pq_key::key_id(verifying_key).ok() == Some(id)
            }
        };
        if !names_it {
            return Err(CoreError::SigningKeyFailed(
                "its public key is an account reference (F1 and a key id), but its verifying \
                 key is not the key whose key id the reference carries (a 1312-byte ML-DSA-44 \
                 key, or a UOV key form F0 01 and 46,591 bytes)"
                    .into(),
            ));
        }
        return Ok((public_key, verifying_key));
    }
    if verifying_key != public_key {
        return Err(CoreError::SigningKeyFailed(
            "its verifying key differs from its public key, which only a key that signs by \
             reference (an ML-DSA-44 account reference) may do"
                .into(),
        ));
    }
    Ok((public_key, verifying_key))
}

/// Why [`checked_public_key`] refuses a weak Ed25519 key.
#[cfg(feature = "std")]
const WEAK_ED25519_KEY: &str = "its public key is a weak Ed25519 key (a point of small order, \
                                or a y that is not reduced): anyone can make a signature that \
                                verifies against it, and rippled 3.5.0 refuses it once \
                                fixCleanup3_5_0 is enabled";

/// Why [`checked_public_key`] refuses a key.
#[cfg(all(feature = "std", not(any(feature = "pq", feature = "passkey"))))]
fn untaken_public_key() -> &'static str {
    "its public key is not 33 bytes starting 0xED (Ed25519) or 0x02 / 0x03 (a compressed \
     secp256k1 key)"
}

/// Why [`checked_public_key`] refuses a key: every key the features take,
/// in turn.
#[cfg(all(feature = "std", any(feature = "pq", feature = "passkey")))]
fn untaken_public_key() -> String {
    let taken: &[&str] = &[
        "33 bytes starting 0xED (Ed25519) or 0x02 / 0x03 (a compressed secp256k1 key)",
        #[cfg(feature = "pq")]
        "1312 bytes (ML-DSA-44)",
        #[cfg(feature = "falcon")]
        "897 bytes starting 0x09 (Falcon-512)",
        #[cfg(feature = "slhdsa")]
        "33 bytes starting 0xF5 (SLH-DSA-SHA2-128s)",
        #[cfg(feature = "mldsa65")]
        "1952 bytes (ML-DSA-65)",
        #[cfg(feature = "shrincs")]
        "49 bytes starting 0xF7 (SHRINCS)",
        #[cfg(feature = "passkey")]
        "65 bytes starting 0xF6 (P-256)",
        #[cfg(feature = "pq")]
        "a 21-byte account reference (F1 and a key id)",
    ];
    format!("its public key is not {}", taken.join(", nor "))
}

/// Whether `public_key` is a compressed secp256k1 key (33 bytes starting
/// `0x02` or `0x03`), whose signatures are DER and must be low-S.
#[cfg(feature = "std")]
fn is_secp256k1(public_key: &[u8]) -> bool {
    matches!(public_key, [0x02 | 0x03, ..]) && public_key.len() == 33
}

/// A key's signature over `data`, made ready to use: a secp256k1 signature
/// in the low-S form `rippled` requires (some KMS return a high S); an
/// Ed25519 or post-quantum signature as it is. With `check`, it must also
/// verify against `public_key`, the key's verifying key (one
/// [`checked_keys`] took).
#[cfg(feature = "std")]
pub(crate) fn finished_signature(
    public_key: &[u8],
    data: &[u8],
    signature: Vec<u8>,
    check: bool,
) -> Result<Vec<u8>, CoreError> {
    let signature = if is_secp256k1(public_key) {
        super::secp256k1::low_s(&signature)
            .map_err(|e| CoreError::SigningKeyFailed(e.to_string().into()))?
    } else {
        signature
    };
    // A P-256 key of your own (a hardware key, an authenticator) may answer
    // with a high S, as an ECDSA signer with a random nonce does half the time.
    #[cfg(feature = "passkey")]
    let signature = if super::p256::is_public_key(public_key) {
        super::p256::low_s(&signature)
            .map_err(|e| CoreError::SigningKeyFailed(e.to_string().into()))?
    } else {
        signature
    };
    if check && !verify_signing_data(public_key, data, &signature)? {
        return Err(CoreError::SigningKeyFailed(
            if cfg!(feature = "shrincs") {
                "its signature does not verify against its public key (a secp256k1 or SHRINCS \
                 key signs SHA-512Half of the data; an Ed25519 or other post-quantum key signs \
                 the data itself)"
            } else {
                "its signature does not verify against its public key (an Ed25519 or \
                 post-quantum key signs the data itself; a secp256k1 key signs SHA-512Half of \
                 the data)"
            }
            .into(),
        ));
    }
    Ok(signature)
}

/// Sign `data` with `key` (synchronously): the finished signature.
#[cfg(feature = "std")]
pub(crate) fn sign_with<K: SigningKey + ?Sized>(
    key: &K,
    data: &[u8],
) -> Result<Vec<u8>, CoreError> {
    let (_, verifying_key) = checked_keys(SigningKey::public_key(key), key.verifying_key())?;
    finished_signature(verifying_key, data, key.sign_signing_data(data)?, false)
}

/// Sign `data` with `key` (asynchronously): the finished signature, checked
/// against the key's public key.
#[cfg(feature = "std")]
pub(crate) async fn sign_with_async<K: AsyncSigningKey + ?Sized>(
    key: &K,
    data: &[u8],
) -> Result<Vec<u8>, CoreError> {
    let (_, verifying_key) = checked_keys(
        AsyncSigningKey::public_key(key),
        AsyncSigningKey::verifying_key(key),
    )?;
    let signature = AsyncSigningKey::sign_signing_data(key, data).await?;
    finished_signature(verifying_key, data, signature, true)
}

#[cfg(all(test, feature = "std"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::crypto::{sign_transaction, verify_transaction, Seed};

    /// A secp256k1 key that answers with the high-S twin of each signature,
    /// as a KMS with a random nonce does about half the time.
    struct HighS(Keypair);

    impl SigningKey for HighS {
        fn public_key(&self) -> &[u8] {
            self.0.public_key()
        }

        fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
            use k256::ecdsa::Signature;
            use k256::elliptic_curve::ops::Neg;
            let low = Signature::from_der(&self.0.sign_signing_data(data)?).unwrap();
            let (r, s) = low.split_scalars();
            let high = Signature::from_scalars(r, s.neg()).unwrap();
            Ok(high.to_der().as_bytes().to_vec())
        }
    }

    #[test]
    fn a_high_s_key_signs_what_rippled_takes() {
        let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5").unwrap())
            .unwrap();
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": keys.classic_address(),
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "1000000", "Fee": "12", "Sequence": 1,
        });
        let high = HighS(keys.clone());
        let signed = sign_transaction(&tx, &high).unwrap();
        assert!(verify_transaction(&signed).unwrap());
        assert_eq!(signed, sign_transaction(&tx, &keys).unwrap());
    }

    /// Drive a future that never waits (every key here answers at once).
    fn block_on<F: core::future::Future>(f: F) -> F::Output {
        use core::task::{Context, Poll, Waker};
        let mut f = core::pin::pin!(f);
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return v;
            }
        }
    }

    /// Every signing function has an async twin that signs the same bytes.
    #[test]
    fn async_signing_signs_what_sync_signing_does() {
        use crate::crypto::{sign_payment_channel_claim, sign_payment_channel_claim_async};
        use crate::transaction::batch;
        let keys = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5").unwrap())
            .unwrap();
        let other = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
        let pay = |from: &str, seq: u32| {
            serde_json::json!({"RawTransaction": {"TransactionType": "Payment", "Account": from,
                "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1", "Fee": "0",
                "Sequence": seq, "SigningPubKey": "", "Flags": 0x4000_0000}})
        };
        let tx = serde_json::json!({"TransactionType": "Batch", "Account": other,
            "Sequence": 3, "Flags": 0x0001_0000, "Fee": "40",
            "RawTransactions": [pay(other, 4), pay(&keys.classic_address(), 9)]});
        assert_eq!(
            block_on(batch::sign_batch_async(&tx, &keys)).unwrap(),
            batch::sign_batch(&tx, &keys).unwrap()
        );
        assert_eq!(
            block_on(batch::sign_batch_for_async(
                &tx,
                other,
                &keys.classic_address(),
                &keys
            ))
            .unwrap(),
            batch::sign_batch_for(&tx, other, &keys.classic_address(), &keys).unwrap()
        );
        let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
        assert_eq!(
            block_on(sign_payment_channel_claim_async(channel, 7, &keys)).unwrap(),
            sign_payment_channel_claim(channel, 7, &keys).unwrap()
        );
        let single = serde_json::json!({"TransactionType": "Payment", "Account": keys.classic_address(),
            "Destination": other, "Amount": "1000000", "Fee": "12", "Sequence": 1});
        assert_eq!(
            block_on(crate::crypto::sign_transaction_async(&single, &keys)).unwrap(),
            sign_transaction(&single, &keys).unwrap()
        );
    }

    #[test]
    fn a_public_key_the_ledger_does_not_take_is_refused() {
        for key in [&[0x04; 65][..], &[0xED; 32], &[0x05; 33], &[]] {
            assert!(matches!(
                checked_public_key(key),
                Err(CoreError::SigningKeyFailed(_))
            ));
        }
        assert!(checked_public_key(&[0x02; 33]).is_ok());
    }

    /// A key that reports a weak Ed25519 public key: the identity point, for
    /// which R = B (the base point) and S = 1 is a signature of every
    /// message, since S·B − h·A = B whatever h is.
    struct Weak([u8; 33]);

    /// The base point's encoding and S = 1: a signature of any message
    /// under the identity key.
    fn forged() -> Vec<u8> {
        let mut signature =
            hex::decode("5866666666666666666666666666666666666666666666666666666666666666")
                .unwrap();
        signature.push(1);
        signature.resize(64, 0);
        signature
    }

    impl SigningKey for Weak {
        fn public_key(&self) -> &[u8] {
            &self.0
        }

        fn sign_signing_data(&self, _: &[u8]) -> Result<Vec<u8>, CoreError> {
            Ok(forged())
        }
    }

    /// rippled 3.5.0 refuses a weak Ed25519 key under fixCleanup3_5_0, and the
    /// signature above verifies for it without any secret: every signing path
    /// refuses such a key, single, multi, batch (by its master key, as an
    /// account, for a multi-signed account), sponsor, counterparty (single
    /// and multi), channel claim and manifest, synchronous and asynchronous;
    /// verifying refuses it
    /// too (0.9.0).
    #[test]
    #[allow(clippy::indexing_slicing)]
    fn a_weak_ed25519_key_is_refused_everywhere() {
        use crate::crypto::{
            sign_for_multisigning, sign_for_multisigning_async, sign_payment_channel_claim,
            sign_payment_channel_claim_async, sign_transaction_async,
        };
        use crate::transaction::{batch, loan, sponsor};
        let mut identity = [0u8; 33];
        identity[0] = 0xED;
        identity[1] = 1;
        // y = p + 1: the identity again, its y not reduced.
        let mut unreduced = [0xFFu8; 33];
        unreduced[0] = 0xED;
        unreduced[1] = 0xEE;
        unreduced[32] = 0x7F;
        fn weak_refused<T: core::fmt::Debug>(r: Result<T, CoreError>) {
            match r {
                Err(CoreError::SigningKeyFailed(e)) => {
                    assert!(e.to_string().contains("weak Ed25519"), "{e}");
                }
                other => panic!("{other:?}"),
            }
        }
        for key in [identity, unreduced] {
            assert!(crate::crypto::ed25519::is_weak_public_key(&key));
            let weak = Weak(key);
            let account = crate::address::encode_account_id(
                &crate::crypto::signing::public_key_to_account_id(&key),
            );
            let other = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
            let pay = serde_json::json!({"TransactionType": "Payment", "Account": account,
                "Destination": other, "Amount": "1000000", "Fee": "12", "Sequence": 1});
            weak_refused(sign_transaction(&pay, &weak));
            weak_refused(block_on(sign_transaction_async(&pay, &weak)));
            let multi = serde_json::json!({"TransactionType": "Payment", "Account": other,
                "Destination": account, "Amount": "1000000", "Fee": "24", "Sequence": 1,
                "SigningPubKey": ""});
            weak_refused(sign_for_multisigning(&multi, &account, &weak));
            weak_refused(block_on(sign_for_multisigning_async(
                &multi, &account, &weak,
            )));
            let inner = |from: &str, to: &str| {
                serde_json::json!({"RawTransaction": batch::inner_transaction(&serde_json::json!({
                    "TransactionType": "Payment", "Account": from, "Destination": to,
                    "Amount": "1", "Sequence": 3})).unwrap()})
            };
            let tx = serde_json::json!({"TransactionType": "Batch", "Account": other,
                "Sequence": 2, "Flags": 0x0001_0000, "Fee": "40",
                "RawTransactions": [inner(other, &account), inner(&account, other)]});
            weak_refused(batch::sign_batch(&tx, &weak));
            weak_refused(block_on(batch::sign_batch_async(&tx, &weak)));
            weak_refused(batch::sign_batch_as(&tx, &account, &weak));
            weak_refused(block_on(batch::sign_batch_as_async(&tx, &account, &weak)));
            weak_refused(batch::sign_batch_for(&tx, other, &account, &weak));
            weak_refused(block_on(batch::sign_batch_for_async(
                &tx, other, &account, &weak,
            )));
            let sponsored = serde_json::json!({"TransactionType": "AccountSet", "Account": other,
                "Sponsor": account, "Fee": "20", "Sequence": 1,
                "SigningPubKey": hex::encode_upper([0x02; 33])});
            let rules = loan::SigningRules::Current;
            weak_refused(sponsor::sign_as_sponsor(&sponsored, &weak, rules));
            let loan_tx = serde_json::json!({"TransactionType": "LoanSet", "Account": other,
                "LoanBrokerID": "92230C14371FE613C3080DE0C78FDC76EF39078722D592DBFF89E6B59115F3B6",
                "PrincipalRequested": "1000000", "Sequence": 7, "Fee": "20",
                "SigningPubKey": hex::encode_upper([0x02; 33])});
            weak_refused(loan::sign_as_counterparty(&loan_tx, &weak, rules));
            weak_refused(block_on(loan::sign_as_counterparty_async(
                &loan_tx, &weak, rules,
            )));
            weak_refused(loan::sign_for_counterparty(
                &loan_tx, &account, &weak, rules,
            ));
            weak_refused(block_on(loan::sign_for_counterparty_async(
                &loan_tx, &account, &weak, rules,
            )));
            let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
            weak_refused(sign_payment_channel_claim(channel, 7, &weak));
            weak_refused(block_on(sign_payment_channel_claim_async(
                channel, 7, &weak,
            )));
            weak_refused(crate::manifest::revoke_master_key(&weak));
            // Verifying refuses it too, and the forged signature would verify
            // for the identity key without the weak-key rule: S·B = B.
            let mut signed = pay.clone();
            signed["SigningPubKey"] = serde_json::json!(hex::encode_upper(key));
            signed["TxnSignature"] = serde_json::json!(hex::encode_upper(forged()));
            assert!(!crate::crypto::verify_transaction(&signed).unwrap());
        }
    }
}
