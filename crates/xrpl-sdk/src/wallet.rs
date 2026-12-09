use xrpl_core::address::KeyType;
use xrpl_core::codec::encode_transaction_json;
use xrpl_core::crypto::hd::DerivationPath;
use xrpl_core::crypto::mnemonic::Mnemonic;
use xrpl_core::crypto::{verify_signing_data, AsyncSigningKey, Keypair, Seed, SigningKey};
use xrpl_core::transaction::ToTxJson;
use xrpl_core::types::AccountId;
use xrpl_core::types::Hash256;
use xrpl_core::CoreError;
use zeroize::Zeroizing;

pub use xrpl_core::crypto::MAX_MULTISIGNERS;

/// A signed transaction: what [`Wallet::sign`], [`sign`] and [`sign_async`]
/// return.
///
/// ```
/// use xrpl_sdk::{hash_signed_tx_blob, verify_transaction, Wallet};
///
/// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// let tx = serde_json::json!({
///     "TransactionType": "Payment",
///     "Account": wallet.classic_address(),
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000", "Fee": "12", "Sequence": 1,
/// });
/// let signed = wallet.sign(&tx)?;
/// assert!(verify_transaction(&signed.tx_json)?);
/// assert_eq!(signed.hash, hash_signed_tx_blob(&signed.tx_blob)?);
/// # Ok::<(), xrpl_sdk::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SignedTransaction {
    /// The signed transaction as JSON (`SigningPubKey` and `TxnSignature`
    /// set).
    pub tx_json: serde_json::Value,
    /// The blob to submit, in upper-case hex.
    pub tx_blob: String,
    /// The transaction's ID: the hash it has on the ledger, known before it
    /// is submitted (look it up with `tx` to learn its outcome).
    pub hash: Hash256,
}

/// High-level wallet for XRPL transactions: a key pair, its address and,
/// when it was made from one, its seed. `Debug` shows the address and key
/// type only; the secrets are wiped on drop.
///
/// ```
/// use xrpl_sdk::{KeyType, Wallet};
///
/// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// assert_eq!(wallet.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
/// assert_eq!(wallet.key_type(), KeyType::Ed25519);
/// // `Debug` shows no secret.
/// assert!(!format!("{wallet:?}").contains("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r"));
/// # Ok::<(), xrpl_sdk::CoreError>(())
/// ```
#[derive(Clone)]
pub struct Wallet {
    keypair: Keypair,
    address: String,
    account_id: AccountId,
    seed: Option<Seed>,
}

impl Wallet {
    /// Generate a new random wallet (Ed25519 by default).
    ///
    /// A freshly generated random seed always derives a valid keypair, so this
    /// is infallible; use [`Wallet::from_seed`] for seeds from elsewhere.
    ///
    /// ```
    /// use xrpl_sdk::{KeyType, Wallet};
    ///
    /// let wallet = Wallet::generate();
    /// assert_eq!(wallet.key_type(), KeyType::Ed25519);
    /// assert!(wallet.classic_address().starts_with('r'));
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    #[allow(
        clippy::expect_used,
        reason = "a random 16-byte seed always derives a keypair"
    )]
    pub fn generate() -> Self {
        Self::generate_with_type(KeyType::Ed25519)
    }

    /// Generate a new random wallet with a specific key type.
    ///
    /// ```
    /// use xrpl_sdk::{KeyType, Wallet};
    ///
    /// let wallet = Wallet::generate_with_type(KeyType::Secp256k1);
    /// assert_eq!(wallet.key_type(), KeyType::Secp256k1);
    /// // Keep the seed to open the same wallet again.
    /// let backup = wallet.seed().expect("a generated wallet has its seed");
    /// assert_eq!(Wallet::from_seed(&backup)?.classic_address(), wallet.classic_address());
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    #[allow(
        clippy::expect_used,
        reason = "a random 16-byte seed always derives a keypair"
    )]
    pub fn generate_with_type(key_type: KeyType) -> Self {
        let seed = Seed::generate_with_type(key_type);
        let keypair =
            Keypair::from_seed(&seed).expect("freshly generated seed must produce valid keypair");
        Self::from_keypair(keypair).with_seed(seed)
    }

    /// Create a wallet from a base58-encoded seed string.
    ///
    /// ```
    /// use xrpl_sdk::{CoreError, KeyType, Wallet};
    ///
    /// let wallet = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// assert_eq!(wallet.classic_address(), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// assert_eq!(wallet.key_type(), KeyType::Secp256k1); // the seed says which
    /// assert!(matches!(Wallet::from_seed("not a seed"), Err(CoreError::InvalidSeed(_))));
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if `seed_str` is not a seed: not base58, a
    /// checksum that does not match, or the wrong length or prefix.
    pub fn from_seed(seed_str: &str) -> Result<Self, CoreError> {
        Self::from_seed_value(Seed::from_base58(seed_str)?)
    }

    /// Create a wallet from a base58-encoded seed and the key type to derive,
    /// as `rippled`'s `wallet_propose` takes `seed` with `key_type`: a family
    /// seed (`s…`) derives any key type, an Ed25519 seed (`sEd…`) only
    /// Ed25519. A dilithium wallet's seed (and, with the `falcon` feature, a
    /// falcon wallet's) is a family seed, so it is opened this way. Needs
    /// the `pq` feature.
    ///
    /// ```
    /// use xrpl_sdk::{KeyType, Wallet};
    ///
    /// // rippled's genesis seed ("masterpassphrase") as a dilithium seed.
    /// let wallet = Wallet::from_seed_with_type("snoPBrXtMeMyMHUVTgbuqAfg1SUTb", KeyType::Dilithium)?;
    /// assert_eq!(wallet.key_type(), KeyType::Dilithium);
    /// assert_eq!(wallet.classic_address(), "rajLbcNJhGJGb8BsGMaaGBzRMvhgja9oZB");
    /// assert_eq!(wallet.public_key().len(), 1312);
    /// // The seed it keeps is the same family seed.
    /// assert_eq!(wallet.seed().as_deref().map(String::as_str), Some("snoPBrXtMeMyMHUVTgbuqAfg1SUTb"));
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::from_seed`], and [`CoreError::InvalidSeed`] for an
    /// Ed25519 seed with another key type.
    #[cfg(feature = "pq")]
    pub fn from_seed_with_type(seed_str: &str, key_type: KeyType) -> Result<Self, CoreError> {
        Self::from_seed_value(Seed::from_base58_with_type(seed_str, key_type)?)
    }

    /// Alias for `from_seed` — XRPL often uses "secret" to mean seed.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_secret("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// assert_eq!(wallet.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::from_seed`].
    pub fn from_secret(secret: &str) -> Result<Self, CoreError> {
        Self::from_seed(secret)
    }

    /// Open a wallet from a BIP-39 recovery phrase (12 to 24 words, as
    /// Ledger devices and multi-coin wallets show), with no passphrase, at
    /// the first XRP account: `m/44'/144'/0'/0/0`, the path Ledger and
    /// xrpl.js use. The key is secp256k1 and the wallet has no XRPL seed
    /// ([`Wallet::seed`] is `None`): the phrase is its backup.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_mnemonic(
    ///     "assault rare scout seed design extend noble drink talk control guitar quote",
    /// )?;
    /// assert_eq!(wallet.classic_address(), "rJUr92pXcNtH6PtFfbRhHCo469XmPrbTJU");
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidMnemonic`] if a word is not on the BIP-39 English
    /// list, the word count is wrong or the checksum does not match.
    pub fn from_mnemonic(phrase: &str) -> Result<Self, CoreError> {
        Self::from_mnemonic_with(phrase, "", &DerivationPath::default())
    }

    /// Open a wallet from a BIP-39 recovery phrase with a passphrase (the
    /// "25th word"; `""` for none) at `path`, for example
    /// [`DerivationPath::xrp_account`] for a later account. A wrong
    /// passphrase or path is not an error: it opens a different, empty
    /// wallet, so check the address.
    ///
    /// ```
    /// use xrpl_sdk::{DerivationPath, Wallet};
    ///
    /// let phrase = "assault rare scout seed design extend noble drink talk control guitar quote";
    /// // Account 0 with no passphrase is what `from_mnemonic` opens.
    /// let first = Wallet::from_mnemonic_with(phrase, "", &DerivationPath::xrp_account(0)?)?;
    /// assert_eq!(first.classic_address(), Wallet::from_mnemonic(phrase)?.classic_address());
    /// // Another account, or a passphrase, is another wallet.
    /// let second = Wallet::from_mnemonic_with(phrase, "", &DerivationPath::xrp_account(1)?)?;
    /// assert_ne!(second.classic_address(), first.classic_address());
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::from_mnemonic`].
    pub fn from_mnemonic_with(
        phrase: &str,
        passphrase: &str,
        path: &DerivationPath,
    ) -> Result<Self, CoreError> {
        let mnemonic = Mnemonic::parse(phrase)?;
        Ok(Self::from_keypair(Keypair::from_mnemonic(
            &mnemonic, passphrase, path,
        )?))
    }

    /// Open a wallet from Xaman's secret numbers (eight blocks of six
    /// digits; separators and row letters are skipped). The key is
    /// secp256k1, as Xaman makes it and as xrpl.js reads it; use
    /// [`Wallet::from_secret_numbers_with_type`] for Ed25519.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_secret_numbers(
    ///     "399150 474506 009147 088773 432160 282843 253738 605430",
    /// )?;
    /// assert_eq!(wallet.classic_address(), "rQKQsPeE3iTRyfUypLhuq74gZdcRdwWqDp");
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if there are not 48 digits or a block
    /// fails its check digit.
    pub fn from_secret_numbers(numbers: &str) -> Result<Self, CoreError> {
        Self::from_secret_numbers_with_type(numbers, KeyType::Secp256k1)
    }

    /// Open a wallet from secret numbers with the given key type.
    ///
    /// ```
    /// use xrpl_sdk::{KeyType, Wallet};
    ///
    /// let numbers = "399150 474506 009147 088773 432160 282843 253738 605430";
    /// let ed25519 = Wallet::from_secret_numbers_with_type(numbers, KeyType::Ed25519)?;
    /// assert_eq!(ed25519.key_type(), KeyType::Ed25519);
    /// // The same numbers with the other key type are another account.
    /// assert_ne!(ed25519.classic_address(), Wallet::from_secret_numbers(numbers)?.classic_address());
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::from_secret_numbers`].
    pub fn from_secret_numbers_with_type(
        numbers: &str,
        key_type: KeyType,
    ) -> Result<Self, CoreError> {
        Self::from_seed_value(Seed::from_secret_numbers(numbers, key_type)?)
    }

    /// Open a wallet from an RFC 1751 key: the twelve words `rippled`'s
    /// `wallet_propose` returns as `master_key`. The words do not record the
    /// key type, so give the one `wallet_propose` was asked for (its
    /// `key_type`; `rippled`'s default is secp256k1).
    ///
    /// ```
    /// use xrpl_sdk::{KeyType, Wallet};
    ///
    /// let wallet = Wallet::from_rfc1751(
    ///     "YOKE DREW DIME DRUM LAIN NIBS DUAL PEA BAIT CHOW JOY FILE",
    ///     KeyType::Secp256k1,
    /// )?;
    /// assert_eq!(wallet.classic_address(), "rNiNSFyhVr5xfp8o8G5Ku81if8rdDrai5z");
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidSeed`] if there are not twelve dictionary words or
    /// a half fails its parity check.
    pub fn from_rfc1751(words: &str, key_type: KeyType) -> Result<Self, CoreError> {
        Self::from_seed_value(Seed::from_rfc1751(words, key_type)?)
    }

    fn from_seed_value(seed: Seed) -> Result<Self, CoreError> {
        let keypair = Keypair::from_seed(&seed)?;
        Ok(Self::from_keypair(keypair).with_seed(seed))
    }

    /// Create a wallet from an existing keypair.
    ///
    /// ```
    /// use xrpl_sdk::{Keypair, Seed, Wallet};
    ///
    /// let keypair = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
    /// let wallet = Wallet::from_keypair(keypair);
    /// assert_eq!(wallet.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
    /// assert!(wallet.seed().is_none()); // a bare key pair has no seed
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn from_keypair(keypair: Keypair) -> Self {
        let account_id = keypair.account_id();
        let address = keypair.classic_address();
        Self {
            keypair,
            address,
            account_id,
            seed: None,
        }
    }

    fn with_seed(mut self, seed: Seed) -> Self {
        self.seed = Some(seed);
        self
    }

    /// The seed (`s…`), to store and restore this wallet with
    /// [`Wallet::from_seed`], in a string wiped on drop. `None` for a wallet
    /// made from a bare keypair. A dilithium wallet's seed (the `pq`
    /// feature) does not record its key type: restore it with
    /// `Wallet::from_seed_with_type`.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::generate();
    /// let backup = wallet.seed().expect("a generated wallet has its seed");
    /// assert!(backup.starts_with('s'));
    /// assert_eq!(Wallet::from_seed(&backup)?.classic_address(), wallet.classic_address());
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn seed(&self) -> Option<Zeroizing<String>> {
        self.seed.as_ref().map(Seed::to_base58)
    }

    /// The key pair.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// assert_eq!(wallet.keypair().classic_address(), wallet.classic_address());
    /// assert_eq!(wallet.keypair().public_key(), wallet.public_key());
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn keypair(&self) -> &Keypair {
        &self.keypair
    }

    /// The key type.
    ///
    /// ```
    /// use xrpl_sdk::{KeyType, Wallet};
    ///
    /// assert_eq!(Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?.key_type(), KeyType::Ed25519);
    /// assert_eq!(Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?.key_type(), KeyType::Secp256k1);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn key_type(&self) -> KeyType {
        self.keypair.key_type()
    }

    /// The 20-byte account ID.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// assert_eq!(wallet.account_id().to_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
    /// assert_eq!(wallet.account_id().as_bytes().len(), 20);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn account_id(&self) -> AccountId {
        self.account_id
    }

    /// Sign a `Batch` as one of its participants (an account with an inner
    /// transaction that is not the batch's own account): the `BatchSigner`
    /// to add with `transaction::batch::add_batch_signers`.
    ///
    /// ```
    /// use xrpl_sdk::{batch, Wallet};
    ///
    /// // Bob has an inner transaction in Alice's batch `tx`, so he signs it too.
    /// let bob = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// # let alice = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// # let (a, b) = (alice.classic_address(), bob.classic_address());
    /// # let mut tx = serde_json::json!({"TransactionType": "Batch", "Account": a, "Sequence": 10, "Flags": 0x0001_0000,
    /// #     "Fee": batch::batch_fee(10, 2, 1).to_string(), "RawTransactions": [
    /// #     {"RawTransaction": batch::inner_transaction(&serde_json::json!({"TransactionType": "Payment", "Account": a, "Destination": b, "Amount": "5000000", "Sequence": 11}))?},
    /// #     {"RawTransaction": batch::inner_transaction(&serde_json::json!({"TransactionType": "Payment", "Account": b, "Destination": a, "Amount": "1000000", "Sequence": 3}))?},
    /// # ]});
    /// let approval = bob.sign_batch(&tx)?;
    /// assert_eq!(approval.account, bob.classic_address());
    /// batch::add_batch_signers(&mut tx, vec![approval])?;
    /// assert!(batch::verify_batch_signers(&tx)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of
    /// [`batch_signing_data`](xrpl_core::transaction::batch::batch_signing_data):
    /// [`CoreError::ValidationError`] for a `batch` with no `Account`, no
    /// `Sequence` or `TicketSequence`, no `RawTransactions`, or an inner
    /// transaction neither signed nor marked `tfInnerBatchTxn`; an address
    /// error for an `Account` that is not a classic address; and a codec
    /// error for an inner transaction that does not encode.
    pub fn sign_batch(
        &self,
        batch: &serde_json::Value,
    ) -> Result<xrpl_core::transaction::models::BatchSigner, CoreError> {
        xrpl_core::transaction::batch::sign_batch(batch, &self.keypair)
    }

    /// Sign a `Batch` for `account`, an account whose regular key this
    /// wallet holds: the `BatchSigner` to add with
    /// `transaction::batch::add_batch_signers`.
    ///
    /// ```
    /// use xrpl_sdk::{batch, Wallet};
    ///
    /// // This wallet holds the regular key of rPT1Sjq2…, which has an inner
    /// // transaction in Alice's batch `tx`.
    /// let regular_key = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// # let alice = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// # let (a, b) = (alice.classic_address(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// # let mut tx = serde_json::json!({"TransactionType": "Batch", "Account": a, "Sequence": 10, "Flags": 0x0001_0000,
    /// #     "Fee": batch::batch_fee(10, 2, 1).to_string(), "RawTransactions": [
    /// #     {"RawTransaction": batch::inner_transaction(&serde_json::json!({"TransactionType": "Payment", "Account": a, "Destination": b, "Amount": "5000000", "Sequence": 11}))?},
    /// #     {"RawTransaction": batch::inner_transaction(&serde_json::json!({"TransactionType": "Payment", "Account": b, "Destination": a, "Amount": "1000000", "Sequence": 3}))?},
    /// # ]});
    /// let approval = regular_key.sign_batch_as(&tx, "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// batch::add_batch_signers(&mut tx, vec![approval])?;
    /// assert!(batch::verify_batch_signers(&tx)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::sign_batch`], and an address error
    /// ([`CoreError::InvalidAddress`], `InvalidBase58` or `InvalidChecksum`)
    /// for an `account` that is not a classic address.
    pub fn sign_batch_as(
        &self,
        batch: &serde_json::Value,
        account: &str,
    ) -> Result<xrpl_core::transaction::models::BatchSigner, CoreError> {
        xrpl_core::transaction::batch::sign_batch_as(batch, account, &self.keypair)
    }

    /// Sign a `Batch` for `batch_signer`, an account whose signer list this
    /// wallet is on: one of the `Signers` of its multi-signed `BatchSigner`.
    ///
    /// ```
    /// use xrpl_sdk::{batch, Wallet};
    ///
    /// // rPT1Sjq2…, with an inner transaction in Alice's batch `tx`, approves
    /// // through its signer list; this wallet is on the list.
    /// let member = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// # let alice = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// # let (a, b) = (alice.classic_address(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// # let mut tx = serde_json::json!({"TransactionType": "Batch", "Account": a, "Sequence": 10, "Flags": 0x0001_0000,
    /// #     "Fee": batch::batch_fee(10, 2, 1).to_string(), "RawTransactions": [
    /// #     {"RawTransaction": batch::inner_transaction(&serde_json::json!({"TransactionType": "Payment", "Account": a, "Destination": b, "Amount": "5000000", "Sequence": 11}))?},
    /// #     {"RawTransaction": batch::inner_transaction(&serde_json::json!({"TransactionType": "Payment", "Account": b, "Destination": a, "Amount": "1000000", "Sequence": 3}))?},
    /// # ]});
    /// let signature = member.sign_batch_for(&tx, "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// let approval = batch::multisigned_batch_signer("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", vec![signature])?;
    /// batch::add_batch_signers(&mut tx, vec![approval])?;
    /// assert!(batch::verify_batch_signers(&tx)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::sign_batch`], and an address error
    /// ([`CoreError::InvalidAddress`], `InvalidBase58` or `InvalidChecksum`)
    /// for a `batch_signer` that is not a classic address.
    pub fn sign_batch_for(
        &self,
        batch: &serde_json::Value,
        batch_signer: &str,
    ) -> Result<xrpl_core::transaction::models::Signer, CoreError> {
        xrpl_core::transaction::batch::sign_batch_for(batch, batch_signer, &self.address, self)
    }

    /// Approve a `LoanSet` as its counterparty (the borrower, or the loan
    /// broker's owner: whichever of the two did not send it) with this
    /// wallet's key, the counterparty's master key or regular key. Returns the
    /// transaction with its `CounterpartySignature` set; the sender then signs
    /// it with [`Wallet::sign`] and submits it.
    ///
    /// The `LoanSet` must be final first (`Client::autofill` in
    /// `xrpl-client`: `Sequence`, `Fee` with the counterparty's share, and
    /// `LastLedgerSequence`), with the sender's `SigningPubKey` set, since the
    /// counterparty's signature covers all of them. `rules` is
    /// [`SigningRules::Current`](xrpl_core::transaction::loan::SigningRules::Current)
    /// on Mainnet, Testnet and Devnet; see
    /// [`transaction::loan`](xrpl_core::transaction::loan) for the bytes.
    ///
    /// ```
    /// use xrpl_sdk::{loan, Wallet};
    /// use xrpl_sdk::loan::SigningRules;
    ///
    /// // Alice borrows from the broker Bob owns; Alice sends the LoanSet.
    /// let alice = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// let bob = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let tx = serde_json::json!({"TransactionType": "LoanSet", "Account": alice.classic_address(),
    ///     "LoanBrokerID": "92230C14371FE613C3080DE0C78FDC76EF39078722D592DBFF89E6B59115F3B6",
    ///     "PrincipalRequested": "1000000", "Sequence": 7, "Fee": "20",
    ///     "LastLedgerSequence": 7155889, "SigningPubKey": alice.public_key_hex()});
    /// let approved = bob.sign_as_counterparty(&tx, SigningRules::Current)?;
    /// assert!(loan::verify_counterparty_signature(&approved, SigningRules::Current)?);
    /// let signed = alice.sign(&approved)?; // then submit signed.tx_blob
    /// assert!(xrpl_sdk::verify_transaction(&signed.tx_json)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of
    /// [`sign_as_counterparty`](xrpl_core::transaction::loan::sign_as_counterparty):
    /// [`CoreError::ValidationError`] for a transaction that is not a
    /// `LoanSet`, is inside a `Batch`, lacks its `SigningPubKey`, `Fee` or
    /// `Sequence`, or already has a multi-signed `CounterpartySignature`; a
    /// codec error for one that does not encode.
    pub fn sign_as_counterparty(
        &self,
        tx: &serde_json::Value,
        rules: xrpl_core::transaction::loan::SigningRules,
    ) -> Result<serde_json::Value, CoreError> {
        xrpl_core::transaction::loan::sign_as_counterparty(tx, &self.keypair, rules)
    }

    /// Sign a `LoanSet` for a counterparty that approves through its signer
    /// list, as this wallet, a member of that list: one of the `Signers` of
    /// the `CounterpartySignature`. Unlike [`Wallet::sign_batch_for`], it
    /// takes no account to sign for: a counterparty multi-signature covers
    /// the member's own account ID, not the counterparty's. Combine enough of them to meet the list's
    /// quorum with
    /// [`loan::add_counterparty_signers`](xrpl_core::transaction::loan::add_counterparty_signers).
    ///
    /// ```
    /// use xrpl_sdk::{loan, Wallet};
    /// use xrpl_sdk::loan::SigningRules;
    ///
    /// // The broker's owner signs through its signer list; Carol is on it.
    /// let carol = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let mut tx = serde_json::json!({"TransactionType": "LoanSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
    ///     "LoanBrokerID": "92230C14371FE613C3080DE0C78FDC76EF39078722D592DBFF89E6B59115F3B6",
    ///     "PrincipalRequested": "1000000", "Sequence": 7, "Fee": "20",
    ///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
    /// let signature = carol.sign_for_counterparty(&tx, SigningRules::Current)?;
    /// loan::add_counterparty_signers(&mut tx, vec![signature])?;
    /// assert!(loan::verify_counterparty_signature(&tx, SigningRules::Current)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::sign_as_counterparty`], except that a single-signed
    /// `CounterpartySignature` already there is left for
    /// `add_counterparty_signers` to refuse.
    pub fn sign_for_counterparty(
        &self,
        tx: &serde_json::Value,
        rules: xrpl_core::transaction::loan::SigningRules,
    ) -> Result<xrpl_core::transaction::models::Signer, CoreError> {
        xrpl_core::transaction::loan::sign_for_counterparty(tx, &self.address, self, rules)
    }

    /// Co-sign a transaction as its sponsor (the account in its `Sponsor`
    /// field), with this wallet's key: the transaction with its
    /// `SponsorSignature` set. See
    /// [`transaction::sponsor`](xrpl_core::transaction::sponsor) for the
    /// bytes and the rules; the sender signs the result as usual.
    ///
    /// ```
    /// use xrpl_sdk::loan::SigningRules;
    /// use xrpl_sdk::xrpl_core::transaction::sponsor;
    /// use xrpl_sdk::Wallet;
    ///
    /// let sender = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// let sponsor_wallet = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let tx = serde_json::json!({"TransactionType": "AccountSet", "Account": sender.classic_address(),
    ///     "Sponsor": sponsor_wallet.classic_address(), "Fee": "10", "Sequence": 3,
    ///     "SigningPubKey": sender.public_key_hex()});
    /// let cosigned = sponsor_wallet.sign_as_sponsor(&tx, SigningRules::Current)?;
    /// assert!(sponsor::verify_sponsor_signature(&cosigned, SigningRules::Current)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of
    /// [`sign_as_sponsor`](xrpl_core::transaction::sponsor::sign_as_sponsor):
    /// [`CoreError::ValidationError`] for a transaction that names no
    /// `Sponsor`, lacks its `SigningPubKey`, `Fee` or `Sequence`, or already
    /// has a multi-signed `SponsorSignature`; a codec error for one that does
    /// not encode.
    pub fn sign_as_sponsor(
        &self,
        tx: &serde_json::Value,
        rules: xrpl_core::transaction::loan::SigningRules,
    ) -> Result<serde_json::Value, CoreError> {
        xrpl_core::transaction::sponsor::sign_as_sponsor(tx, self, rules)
    }

    /// Sign a transaction for a sponsor that signs through its signer list,
    /// as this wallet, a member of that list: one of the `Signers` of the
    /// `SponsorSignature` (it covers this wallet's own account ID). Combine
    /// enough of them to meet the list's quorum with
    /// [`sponsor::add_sponsor_signers`](xrpl_core::transaction::sponsor::add_sponsor_signers).
    ///
    /// ```
    /// use xrpl_sdk::loan::SigningRules;
    /// use xrpl_sdk::xrpl_core::transaction::sponsor;
    /// use xrpl_sdk::Wallet;
    ///
    /// // The sponsor (rU6K7…) signs through its signer list; Carol is on it.
    /// let carol = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let mut tx = serde_json::json!({"TransactionType": "AccountSet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
    ///     "Sponsor": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "Fee": "20", "Sequence": 3,
    ///     "SigningPubKey": "ED5F5AC8B98974A3CA843326D9B88CEBD0560177B973EE0B149F782CFAA06DC66A"});
    /// let signature = carol.sign_for_sponsor(&tx, SigningRules::Current)?;
    /// sponsor::add_sponsor_signers(&mut tx, vec![signature])?;
    /// assert!(sponsor::verify_sponsor_signature(&tx, SigningRules::Current)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Wallet::sign_as_sponsor`], except that a single-signed
    /// `SponsorSignature` already there is left for `add_sponsor_signers` to
    /// refuse.
    pub fn sign_for_sponsor(
        &self,
        tx: &serde_json::Value,
        rules: xrpl_core::transaction::loan::SigningRules,
    ) -> Result<xrpl_core::transaction::models::Signer, CoreError> {
        xrpl_core::transaction::sponsor::sign_for_sponsor(tx, &self.address, self, rules)
    }

    /// Sign a payment channel claim for `amount_drops` (the channel's total
    /// paid out, not an increment) with this wallet's key.
    ///
    /// ```
    /// use xrpl_sdk::{verify_payment_channel_claim, Wallet};
    ///
    /// let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
    /// let source = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// // The destination may now have taken 1 XRP from the channel in all.
    /// let claim = source.sign_payment_channel_claim(channel, 1_000_000)?;
    /// assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &source.public_key_hex())?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`] if `channel_id` is not 32 bytes of hex.
    pub fn sign_payment_channel_claim(
        &self,
        channel_id: &str,
        amount_drops: u64,
    ) -> Result<String, CoreError> {
        xrpl_core::crypto::sign_payment_channel_claim(channel_id, amount_drops, &self.keypair)
    }

    /// Sign `tx` as it is: a typed transaction
    /// ([`models`](xrpl_core::transaction::models), checked first) or JSON.
    /// Fill in `Fee`, `Sequence` and `LastLedgerSequence` before
    /// (`Client::autofill`), or use [`crate::sign_and_submit`], which does it
    /// all. Returns the signed JSON, the blob to submit and the transaction's
    /// ID. (The same as [`sign`]`(tx, &wallet)`.)
    ///
    /// ```
    /// use xrpl_sdk::{models, Amount, TxModel, Wallet};
    ///
    /// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// let payment = models::Payment::new(
    ///     wallet.classic_address(),
    ///     "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
    ///     Amount::xrp(1_000_000)?,
    /// )
    /// .with_fee(12)
    /// .with_sequence(1);
    /// let signed = wallet.sign(&payment)?;
    /// assert_eq!(signed.hash, xrpl_sdk::hash_signed_tx_blob(&signed.tx_blob)?);
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CoreError`] when the transaction fails its checks, does not
    /// encode (an unknown field, a value that does not fit) or is
    /// multi-signed (`Signers` set: see [`Wallet::sign_for_multisigning`]).
    pub fn sign(&self, tx: &impl ToTxJson) -> Result<SignedTransaction, CoreError> {
        sign(tx, self)
    }

    /// Get the classic address (starts with 'r').
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// assert_eq!(wallet.classic_address(), "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn classic_address(&self) -> &str {
        &self.address
    }

    /// The public key as the XRP Ledger writes it (33 bytes).
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// assert_eq!(wallet.public_key().len(), 33);
    /// assert!(matches!(wallet.public_key()[0], 0x02 | 0x03)); // a compressed secp256k1 key
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn public_key(&self) -> &[u8] {
        self.keypair.public_key()
    }

    /// The public key in upper-case hex, as `SigningPubKey` holds it.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
    /// assert_eq!(wallet.public_key_hex(), "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63");
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    pub fn public_key_hex(&self) -> String {
        hex::encode_upper(self.keypair.public_key())
    }

    /// Sign `tx` (a typed transaction or JSON) as one of its multi-signers:
    /// this wallet's [`Signer`](xrpl_core::transaction::models::Signer) for
    /// [`collect_signers`]. The transaction is signed with an empty
    /// `SigningPubKey` (a missing one counts as empty; a non-empty one is an
    /// error), as `rippled`'s `sign_for` does.
    ///
    /// ```
    /// use xrpl_sdk::Wallet;
    ///
    /// // rHb9CJAW…'s Payment, which this wallet signs as one of its signers.
    /// let wallet = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
    /// let tx = serde_json::json!({
    ///     "TransactionType": "Payment",
    ///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
    ///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
    ///     "Amount": "1000000", "Fee": "30", "Sequence": 1,
    /// });
    /// let signer = wallet.sign_for_multisigning(&tx)?;
    /// assert_eq!(signer.account, wallet.classic_address());
    /// assert_eq!(signer.signing_pub_key, wallet.public_key_hex());
    /// # Ok::<(), xrpl_sdk::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`ToTxJson::to_tx_json`] (a model that fails its
    /// checks) and of
    /// [`encode_for_multisigning`](xrpl_core::codec::encode_for_multisigning):
    /// [`CoreError::ValidationError`] for a non-empty `SigningPubKey`, and a
    /// codec error for a field that does not encode.
    pub fn sign_for_multisigning(
        &self,
        tx: &impl ToTxJson,
    ) -> Result<xrpl_core::transaction::models::Signer, CoreError> {
        xrpl_core::crypto::sign_for_multisigning(&tx.to_tx_json()?, &self.address, self)
    }
}

impl SigningKey for Wallet {
    fn public_key(&self) -> &[u8] {
        self.keypair.public_key()
    }

    fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.keypair.sign_signing_data(data)
    }

    /// The key pair's: a UOV wallet's (the `pq` feature) is its key form,
    /// since its public key is the 21-byte reference.
    fn verifying_key(&self) -> &[u8] {
        self.keypair.verifying_key()
    }
}

/// Sign `tx` (a typed transaction, checked first, or JSON) with `key`: a
/// [`Wallet`], a [`Keypair`], or a key of your own that never leaves an HSM
/// or a hardware wallet ([`SigningKey`]). Returns the signed JSON, the blob
/// to submit and the transaction's ID.
///
/// ```
/// use xrpl_sdk::{sign, verify_transaction, Wallet};
///
/// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// let tx = serde_json::json!({
///     "TransactionType": "Payment",
///     "Account": wallet.classic_address(),
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000", "Fee": "12", "Sequence": 1,
/// });
/// // The wallet's key pair signs as the wallet does.
/// let signed = sign(&tx, wallet.keypair())?;
/// assert_eq!(signed, wallet.sign(&tx)?);
/// assert!(verify_transaction(&signed.tx_json)?);
/// # Ok::<(), xrpl_sdk::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`Wallet::sign`], and the key's own errors
/// ([`CoreError::SigningKeyFailed`]).
pub fn sign<K: SigningKey + ?Sized>(
    tx: &impl ToTxJson,
    key: &K,
) -> Result<SignedTransaction, CoreError> {
    signed(xrpl_core::crypto::sign_transaction(&tx.to_tx_json()?, key)?)
}

/// [`sign`] with an [`AsyncSigningKey`]: a remote key (a cloud KMS, a
/// signing service). The signature is checked against the key's public key
/// before it is used, so a key that signs the wrong thing is an error here,
/// not a refusal from the network.
///
/// ```
/// use xrpl_sdk::{sign_async, CoreError, Wallet};
///
/// # async fn run() -> Result<(), CoreError> {
/// let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// let tx = serde_json::json!({
///     "TransactionType": "Payment",
///     "Account": wallet.classic_address(),
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000", "Fee": "12", "Sequence": 1,
/// });
/// // Any `AsyncSigningKey`: a KMS, a signing service, or (here) a wallet.
/// let signed = sign_async(&tx, &wallet).await?;
/// assert_eq!(signed, wallet.sign(&tx)?);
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
/// As [`sign`], and [`CoreError::SigningKeyFailed`] for a signature that
/// does not verify.
///
/// The definitions active when this is called (`Definitions::scope`) encode
/// the transaction, wherever the future is polled.
pub fn sign_async<'a, K: AsyncSigningKey + ?Sized>(
    tx: &'a impl ToTxJson,
    key: &'a K,
) -> impl core::future::Future<Output = Result<SignedTransaction, CoreError>> + 'a {
    let definitions = xrpl_core::codec::Definitions::active();
    let json = tx.to_tx_json();
    async move {
        let json = json?;
        let signed_json = definitions
            .scope(|| xrpl_core::crypto::sign_transaction_async(&json, key))
            .await?;
        definitions.scope(|| signed(signed_json))
    }
}

/// A signed transaction's JSON with its blob and ID.
fn signed(tx_json: serde_json::Value) -> Result<SignedTransaction, CoreError> {
    let blob = encode_transaction_json(&tx_json)?;
    Ok(SignedTransaction {
        hash: xrpl_core::hashes::transaction_id(&blob),
        tx_blob: hex::encode_upper(&blob),
        tx_json,
    })
}

/// Put the `Signer` entries from [`Wallet::sign_for_multisigning`] on a
/// transaction as its `Signers`, ready to encode and submit.
///
/// Every signature is checked against the transaction first, so one signed
/// for a different transaction, or a changed one, is an error here rather
/// than a refusal from the network. The signers are sorted by 20-byte
/// AccountID, the order rippled requires (base58 text order is not the same
/// order); an account may sign once, and not for itself; at most
/// [`MAX_MULTISIGNERS`] may sign.
/// `SigningPubKey` is set empty; a `TxnSignature` (a single signature) is an
/// error.
///
/// ```
/// use xrpl_sdk::wallet::collect_signers;
/// use xrpl_sdk::{verify_transaction, Wallet};
///
/// // rHb9CJAW…'s signer list holds both of these.
/// let alice = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// let bob = Wallet::from_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
/// let mut tx = serde_json::json!({"TransactionType": "Payment", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1000000", "Fee": "36", "Sequence": 1});
/// let signers = vec![alice.sign_for_multisigning(&tx)?, bob.sign_for_multisigning(&tx)?];
/// collect_signers(&mut tx, signers)?;
/// assert_eq!(tx["SigningPubKey"], "");
/// assert!(verify_transaction(&tx)?);
/// # Ok::<(), xrpl_sdk::CoreError>(())
/// ```
///
/// # Errors
///
/// - [`CoreError::ValidationError`] for no signers or more than
///   [`MAX_MULTISIGNERS`], a transaction with a `TxnSignature`, a `Signer`
///   entry without its `Account`, `SigningPubKey` or `TxnSignature`, a
///   signature that is not for this transaction, an account that signs
///   twice, or the transaction's own `Account` as a signer.
/// - [`CoreError::InvalidHex`], [`CoreError::InvalidKeyLength`] or
///   [`CoreError::SigningFailed`] for a key or signature that is malformed.
/// - The errors of
///   [`encode_for_multisigning`](xrpl_core::codec::encode_for_multisigning)
///   for the transaction or a signer's `Account`.
pub fn collect_signers(
    tx: &mut serde_json::Value,
    signers: Vec<xrpl_core::transaction::models::Signer>,
) -> Result<(), CoreError> {
    collect(tx, signers, &|public_key: &[u8]| {
        #[cfg(feature = "pq")]
        if xrpl_core::crypto::pq_key::account_reference_key_id(public_key).is_some() {
            return Err(CoreError::ValidationError(
                "a signer signs by account reference (an ML-DSA-44 or UOV key published in the \
                 ledger), whose key is not here: use collect_signers_with_keys"
                    .into(),
            ));
        }
        Ok(public_key.to_vec())
    })
}

/// [`collect_signers`] for signers that may sign by **account reference**
/// (the `pq` feature): a UOV wallet always does, and an ML-DSA-44 key
/// wrapped in `crypto::pq_key::AccountReference`. Such a signer's
/// `SigningPubKey` is `F1` ‖ key id, which names a key published in the
/// ledger; `keys` finds it (a `PqKeys` of keys you hold, or a lookup that
/// asks a server: `Client::pq_public_key`), and each signature is checked
/// with it, after the key is checked to be the one the reference names
/// (`STTx.cpp:476-490` at `683bd971f0`). Every other signer is checked as
/// [`collect_signers`] checks it.
///
/// ```
/// use xrpl_sdk::wallet::{collect_signers, collect_signers_with_keys};
/// use xrpl_sdk::xrpl_core::crypto::pq_key::PqKeys;
/// use xrpl_sdk::{KeyType, Wallet};
///
/// // A UOV signer (by reference) and an Ed25519 signer on rHb9CJAW…'s signer list.
/// let uov = Wallet::from_seed_with_type("sp5fghtJtpUorTwvof1NpDXAzNwf5", KeyType::Uov)?;
/// let ed = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// let mut tx = serde_json::json!({"TransactionType": "Payment", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1000000", "Fee": "36", "Sequence": 1});
/// let signers = vec![uov.sign_for_multisigning(&tx)?, ed.sign_for_multisigning(&tx)?];
/// // The UOV key is not in the transaction: collect_signers cannot check it.
/// assert!(collect_signers(&mut tx.clone(), signers.clone()).is_err());
/// let keys = PqKeys::new([uov.keypair().verifying_key().to_vec()]);
/// collect_signers_with_keys(&mut tx, signers, &keys)?;
/// assert_eq!(tx["Signers"].as_array().map(Vec::len), Some(2));
/// # Ok::<(), xrpl_sdk::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`collect_signers`], and [`CoreError::ValidationError`] for a signer
/// by reference whose key `keys` does not hold, or holds with another type
/// or another key id.
#[cfg(feature = "pq")]
pub fn collect_signers_with_keys(
    tx: &mut serde_json::Value,
    signers: Vec<xrpl_core::transaction::models::Signer>,
    keys: &impl xrpl_core::crypto::pq_key::PqKeyLookup,
) -> Result<(), CoreError> {
    collect(tx, signers, &|public_key: &[u8]| {
        let Some(key_id) = xrpl_core::crypto::pq_key::account_reference_key_id(public_key) else {
            return Ok(public_key.to_vec());
        };
        keys.pq_public_key(&key_id)
            .and_then(|entry| entry.verifying_key_for(&key_id))
            .ok_or_else(|| {
                CoreError::ValidationError(format!(
                    "no key for the account reference F1{}",
                    hex::encode_upper(key_id)
                ))
            })
    })
}

/// The key that checks a signer's signature, from its `SigningPubKey`.
type VerifyingKeyOf<'a> = dyn Fn(&[u8]) -> Result<Vec<u8>, CoreError> + 'a;

/// The work of [`collect_signers`]: `verifying_key` gives the key that
/// checks a signer's signature, from its `SigningPubKey`.
fn collect(
    tx: &mut serde_json::Value,
    signers: Vec<xrpl_core::transaction::models::Signer>,
    verifying_key: &VerifyingKeyOf<'_>,
) -> Result<(), CoreError> {
    let invalid = |m: String| CoreError::ValidationError(m);
    if signers.is_empty() || signers.len() > MAX_MULTISIGNERS {
        return Err(invalid(format!(
            "a multi-signed transaction has 1 to {MAX_MULTISIGNERS} signers, got {}",
            signers.len()
        )));
    }
    if tx.get("TxnSignature").is_some() {
        return Err(invalid(
            "the transaction has a TxnSignature; a multi-signed one has none".to_string(),
        ));
    }
    let mut unsigned = tx.clone();
    if let Some(obj) = unsigned.as_object_mut() {
        obj.remove("Signers");
    }
    let mut keyed = signers
        .into_iter()
        .map(|signer| {
            let account = signer.account.as_str();
            let public_key = hex::decode(&signer.signing_pub_key)
                .map_err(|e| CoreError::InvalidHex(e.to_string()))?;
            let signature = hex::decode(&signer.txn_signature)
                .map_err(|e| CoreError::InvalidHex(e.to_string()))?;
            let data = xrpl_core::codec::encode_for_multisigning(&unsigned, account)?;
            if !verify_signing_data(&verifying_key(&public_key)?, &data, &signature)? {
                return Err(invalid(format!(
                    "{account}'s signature is not for this transaction"
                )));
            }
            Ok((xrpl_core::address::decode_account_id(account)?, signer))
        })
        .collect::<Result<Vec<_>, CoreError>>()?;
    keyed.sort_by_key(|a| a.0);
    if keyed.windows(2).any(|w| matches!(w, [a, b] if a.0 == b.0)) {
        return Err(invalid("an account signs a transaction once".to_string()));
    }
    let own = tx
        .get("Account")
        .and_then(serde_json::Value::as_str)
        .map(xrpl_core::address::decode_account_id)
        .transpose()?;
    if keyed.iter().any(|(id, _)| Some(*id) == own) {
        return Err(invalid(
            "the transaction's own Account cannot multi-sign it (rippled: Invalid multisigner)"
                .to_string(),
        ));
    }

    let obj = tx
        .as_object_mut()
        .ok_or_else(|| CoreError::CodecError("transaction must be a JSON object".to_string()))?;
    let signers = keyed
        .into_iter()
        .map(|(_, signer)| {
            serde_json::to_value(signer)
                .map(|signer| serde_json::json!({ "Signer": signer }))
                .map_err(|e| CoreError::CodecError(e.to_string()))
        })
        .collect::<Result<Vec<_>, CoreError>>()?;
    obj.insert("Signers".to_string(), serde_json::Value::Array(signers));
    obj.insert(
        "SigningPubKey".to_string(),
        serde_json::Value::String(String::new()),
    );
    Ok(())
}

impl std::fmt::Debug for Wallet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wallet")
            .field("address", &self.address)
            .field("key_type", &self.keypair.key_type())
            .finish()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn generate_wallet() {
        let wallet = Wallet::generate();
        assert!(wallet.address.starts_with('r'));
        assert!(!wallet.public_key_hex().is_empty());
    }

    #[test]
    fn wallet_from_seed_round_trip() {
        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let seed_str = seed.to_base58();
        let wallet = Wallet::from_seed(&seed_str).unwrap();
        assert!(wallet.address.starts_with('r'));
        assert_eq!(wallet.key_type(), KeyType::Secp256k1);
        // Round-trip: recreate from same seed and verify identical address
        let wallet2 = Wallet::from_seed(&seed_str).unwrap();
        assert_eq!(wallet.address, wallet2.address);
        assert_eq!(wallet.public_key_hex(), wallet2.public_key_hex());
        assert_eq!(wallet.seed().as_deref(), Some(&*seed_str));
    }

    #[test]
    fn a_generated_wallet_keeps_its_seed() {
        for wallet in [
            Wallet::generate(),
            Wallet::generate_with_type(KeyType::Secp256k1),
        ] {
            let restored = Wallet::from_seed(&wallet.seed().unwrap()).unwrap();
            assert_eq!(restored.address, wallet.address);
            assert_eq!(restored.key_type(), wallet.key_type());
        }
        let bare = Wallet::from_keypair(Wallet::generate().keypair().clone());
        assert!(bare.seed().is_none());
    }

    #[test]
    fn wallet_sign_transaction_round_trip() {
        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let seed_str = seed.to_base58();
        let wallet = Wallet::from_seed(&seed_str).unwrap();
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": wallet.classic_address(),
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "1000000",
            "Fee": "12",
            "Sequence": 1,
            "Flags": 0
        });

        let signed = wallet.sign(&tx).unwrap().tx_json;
        assert!(signed["TxnSignature"].is_string());
        assert!(signed["SigningPubKey"].is_string());
        // Round-trip: same seed produces identical signature
        let wallet2 = Wallet::from_seed(&seed_str).unwrap();
        let signed2 = wallet2.sign(&tx).unwrap().tx_json;
        assert_eq!(
            signed["TxnSignature"].as_str().unwrap(),
            signed2["TxnSignature"].as_str().unwrap()
        );
    }

    /// A key of one's own, synchronous or remote, signs as the wallet does;
    /// a remote one that signs the wrong thing is refused before anything
    /// is submitted.
    #[tokio::test]
    async fn any_signing_key_signs_as_the_wallet_does() {
        use xrpl_core::crypto::{secp256k1, sha512_half};

        struct Remote {
            public_key: Vec<u8>,
            secret: Vec<u8>,
            hash_first: bool,
        }
        impl AsyncSigningKey for Remote {
            fn public_key(&self) -> &[u8] {
                &self.public_key
            }
            async fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
                tokio::task::yield_now().await;
                if self.hash_first {
                    secp256k1::sign(&self.secret, &sha512_half(data))
                } else {
                    // The mistake a KMS integration makes: no SHA-512Half.
                    secp256k1::sign(&self.secret, &data[data.len() - 32..])
                }
            }
        }

        let wallet = Wallet::generate_with_type(KeyType::Secp256k1);
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": wallet.classic_address(),
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "500000",
            "Fee": "12",
            "Sequence": 1,
        });
        let expected = wallet.sign(&tx).unwrap();
        assert_eq!(sign(&tx, wallet.keypair()).unwrap(), expected);
        assert_eq!(sign_async(&tx, &wallet).await.unwrap(), expected);
        let remote = |hash_first| Remote {
            public_key: wallet.public_key().to_vec(),
            secret: wallet.keypair().private_key().to_vec(),
            hash_first,
        };
        assert_eq!(sign_async(&tx, &remote(true)).await.unwrap(), expected);
        let refused = sign_async(&tx, &remote(false)).await.unwrap_err();
        assert!(
            matches!(refused, CoreError::SigningKeyFailed(_)),
            "{refused}"
        );
        // A key whose public key the XRP Ledger does not take is refused.
        let mut uncompressed = remote(true);
        uncompressed.public_key = vec![0x04; 65];
        assert!(matches!(
            sign_async(&tx, &uncompressed).await,
            Err(CoreError::SigningKeyFailed(_))
        ));
        // A boxed key works too.
        let boxed: Box<dyn SigningKey> = Box::new(wallet.keypair().clone());
        assert_eq!(sign(&tx, &*boxed).unwrap(), expected);
    }

    #[test]
    fn multisign_creates_signer_entry_round_trip() {
        let seed = Seed::generate_with_type(KeyType::Secp256k1);
        let seed_str = seed.to_base58();
        let wallet = Wallet::from_seed(&seed_str).unwrap();
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "1000000",
            "Fee": "12",
            "Sequence": 1,
            "Flags": 0,
            "SigningPubKey": ""
        });
        let signer = wallet.sign_for_multisigning(&tx).unwrap();
        assert_eq!(signer.account, wallet.classic_address());
        assert_eq!(signer.signing_pub_key, wallet.public_key_hex());
        // The same seed signs the same transaction the same way.
        let wallet2 = Wallet::from_seed(&seed_str).unwrap();
        assert_eq!(wallet2.sign_for_multisigning(&tx).unwrap(), signer);
    }

    #[test]
    fn collect_signers_rejects_signer_without_valid_account() {
        let mut tx = serde_json::json!({"TransactionType": "Payment"});
        let bad = vec![xrpl_core::transaction::models::Signer::new(
            "rZZZ", "AA", "BB",
        )];
        assert!(super::collect_signers(&mut tx, bad).is_err());
        let not_hex = vec![xrpl_core::transaction::models::Signer::new(
            "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "ZZ",
            "BB",
        )];
        assert!(super::collect_signers(&mut tx, not_hex).is_err());
        assert!(tx.get("Signers").is_none());
    }

    fn multisigned_payment() -> serde_json::Value {
        serde_json::json!({
            "TransactionType": "Payment",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "1000000",
            "Fee": "36",
            "Sequence": 1
        })
    }

    /// Two wallets from fixed seeds whose addresses sort one way as text and
    /// the other way as 20-byte AccountIDs.
    fn text_and_byte_order_disagree() -> (Wallet, Wallet) {
        let wallets: Vec<Wallet> = (0u8..=255)
            .map(|i| {
                Wallet::from_keypair(
                    Seed::from_bytes([i; 16], KeyType::Ed25519)
                        .derive_keypair()
                        .unwrap(),
                )
            })
            .collect();
        for a in &wallets {
            for b in &wallets {
                if a.classic_address() < b.classic_address()
                    && a.account_id().as_bytes() > b.account_id().as_bytes()
                {
                    return (a.clone(), b.clone());
                }
            }
        }
        panic!("no such pair");
    }

    #[test]
    fn collect_signers_orders_by_account_id_bytes_not_base58() {
        // rippled (STTx.cpp) rejects "Unsorted Signers array" unless the
        // signers ascend by 20-byte AccountID; the base58 alphabet is not in
        // ASCII order.
        let (text_first, bytes_first) = text_and_byte_order_disagree();
        let mut tx = multisigned_payment();
        let signers = vec![
            text_first.sign_for_multisigning(&tx).unwrap(),
            bytes_first.sign_for_multisigning(&tx).unwrap(),
        ];
        super::collect_signers(&mut tx, signers).unwrap();
        assert_eq!(tx["SigningPubKey"], "");
        let arr = tx["Signers"].as_array().unwrap();
        assert_eq!(arr[0]["Signer"]["Account"], bytes_first.classic_address());
        assert_eq!(arr[1]["Signer"]["Account"], text_first.classic_address());
    }

    /// A signature over a different transaction, a repeated signer, too many
    /// signers or a single signature are refused before anything is sent.
    #[test]
    fn collect_signers_checks_what_it_collects() {
        let (a, b) = text_and_byte_order_disagree();
        let tx = multisigned_payment();
        let sign = |w: &Wallet, tx: &serde_json::Value| w.sign_for_multisigning(tx).unwrap();
        let mut other = tx.clone();
        other["Amount"] = serde_json::json!("2000000");
        assert!(
            super::collect_signers(&mut tx.clone(), vec![sign(&a, &tx), sign(&b, &other)]).is_err()
        );
        assert!(
            super::collect_signers(&mut tx.clone(), vec![sign(&a, &tx), sign(&a, &tx)]).is_err()
        );
        assert!(super::collect_signers(&mut tx.clone(), vec![]).is_err());
        let many = vec![sign(&a, &tx); MAX_MULTISIGNERS + 1];
        assert!(super::collect_signers(&mut tx.clone(), many).is_err());
        let mut single = tx.clone();
        single["TxnSignature"] = serde_json::json!("AA");
        assert!(super::collect_signers(&mut single, vec![sign(&a, &tx)]).is_err());
        // A signer handed the transaction without its empty SigningPubKey
        // signs the same data.
        let mut spelled = tx.clone();
        spelled["SigningPubKey"] = serde_json::json!("");
        assert_eq!(sign(&a, &spelled), sign(&a, &tx));
        let mut ok = tx.clone();
        super::collect_signers(&mut ok, vec![sign(&a, &spelled), sign(&b, &tx)]).unwrap();
        assert!(xrpl_core::crypto::verify_transaction(&ok).unwrap());
        // The account may not sign for itself, here or at rippled.
        let mut own = tx.clone();
        own["Account"] = serde_json::json!(a.classic_address());
        assert!(
            super::collect_signers(&mut own.clone(), vec![sign(&a, &own), sign(&b, &own)]).is_err()
        );
        let mut forged = ok.clone();
        forged["Account"] = serde_json::json!(a.classic_address());
        let resigned = vec![sign(&a, &forged), sign(&b, &forged)];
        let entries: Vec<serde_json::Value> = {
            let mut keyed: Vec<_> = resigned
                .into_iter()
                .map(|s| {
                    (
                        xrpl_core::address::decode_account_id(&s.account).unwrap(),
                        s,
                    )
                })
                .collect();
            keyed.sort_by_key(|k| k.0);
            keyed
                .into_iter()
                .map(|(_, s)| serde_json::json!({"Signer": s}))
                .collect()
        };
        forged["Signers"] = serde_json::json!(entries);
        assert!(!xrpl_core::crypto::verify_transaction(&forged).unwrap());
    }

    #[test]
    fn multisign_two_wallets() {
        let w1 = Wallet::generate();
        let w2 = Wallet::generate();
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "1000000",
            "Fee": "12",
            "Sequence": 1,
            "Flags": 0,
            "SigningPubKey": ""
        });
        let s1 = w1.sign_for_multisigning(&tx).unwrap();
        let s2 = w2.sign_for_multisigning(&tx).unwrap();
        // Signatures should be different
        assert_ne!(s1.txn_signature, s2.txn_signature);
    }

    #[test]
    fn sign_for_multisigning_matches_rippled() {
        // rippled 3.4.1 `sign_for` (offline) with xrpl.js's keypair fixture
        // seeds; both schemes are deterministic.
        let tx = serde_json::json!({
            "TransactionType": "Payment",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "Amount": "1000000",
            "Fee": "30",
            "Sequence": 1,
            "Flags": 0,
            "SigningPubKey": ""
        });
        for (seed, sig) in [
            ("sp5fghtJtpUorTwvof1NpDXAzNwf5", "30450221009A24EEBC327296E293759F66713325FD9FDF60CF8D7FD9F31D9792CE3281709902203F5FEE128F51892B6A7278E28E8724F05ED55D9B062967B6FF866B53CA67A52B"),
            ("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r", "1209DCDAE666452AB21CA541F6653A80290F96336C52872463AD1D2A9B9D69CC6480E4397FFC9EA0678E45AB93E85D2AFE2AD36D86898387270F851296408406"),
        ] {
            let signer = Wallet::from_seed(seed).unwrap().sign_for_multisigning(&tx).unwrap();
            assert_eq!(signer.txn_signature, sig, "{seed}");
        }
    }

    #[test]
    fn wallet_ed25519_vs_secp256k1() {
        let ed = Wallet::generate_with_type(KeyType::Ed25519);
        let sec = Wallet::generate_with_type(KeyType::Secp256k1);
        assert_ne!(ed.classic_address(), sec.classic_address());
        // Ed25519 public key starts with 0xED
        assert!(ed.public_key_hex().starts_with("ED"));
    }
    /// `sign` takes a typed model, a `Tx` or JSON and signs the same
    /// transaction from each; the hash is the blob's ID; a model `rippled`
    /// would refuse is refused before signing.
    #[test]
    fn sign_takes_every_form_of_a_transaction() {
        use xrpl_core::transaction::models::{self, TxModel};
        use xrpl_core::types::Amount;
        let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap();
        let destination = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
        let json = serde_json::json!({
            "TransactionType": "Payment",
            "Account": wallet.classic_address(),
            "Destination": destination,
            "Amount": "1000000",
            "Fee": "12",
            "Sequence": 1,
        });
        let model = models::Payment::new(
            wallet.classic_address(),
            destination,
            Amount::xrp(1_000_000).unwrap(),
        )
        .with_fee(12)
        .with_sequence(1);
        let from_json = wallet.sign(&json).unwrap();
        assert_eq!(wallet.sign(&model).unwrap(), from_json);
        let refused = models::AMMVote::new(
            wallet.classic_address(),
            models::Asset::xrp(),
            models::Asset::token("USD", destination).unwrap(),
            1500,
        )
        .with_fee(12)
        .with_sequence(1);
        let err = wallet.sign(&refused).unwrap_err();
        assert!(err.to_string().contains("TradingFee"), "{err}");
        assert_eq!(wallet.sign(&models::Tx::Payment(model)).unwrap(), from_json);
        assert_eq!(
            from_json.hash,
            xrpl_core::hashes::hash_signed_tx_blob(&from_json.tx_blob).unwrap()
        );
        assert_eq!(
            from_json.tx_json,
            xrpl_core::crypto::sign_transaction(&json, &wallet).unwrap()
        );
        // A multi-signed transaction is refused, as sign_transaction refuses it.
        let mut multi = json.clone();
        multi["Signers"] = serde_json::json!([{"Signer": {}}]);
        assert!(wallet.sign(&multi).is_err());
    }

    /// A UOV wallet (the `pq` feature) signs by its 21-byte reference, and
    /// the signature verifies with the key a `PQPublicKey` entry holds, under
    /// AlphaNet's numbers.
    #[cfg(feature = "pq")]
    #[test]
    fn a_uov_wallet_signs_by_reference() {
        use xrpl_core::codec::Definitions;
        use xrpl_core::crypto::pq_key::PqKeys;
        use xrpl_core::crypto::{verify_transaction_with_keys, SignatureCheck};
        let wallet =
            Wallet::from_seed_with_type("snMwVWs2hZzfDUF3p2tHZ3EgmyhFs", KeyType::Uov).unwrap();
        assert_eq!(
            wallet.public_key_hex(),
            "F1B828679F57F8DD6C7B3AC9672C7BACF3985CD473"
        );
        assert_eq!(
            hex::encode_upper(wallet.account_id().as_bytes()),
            "B828679F57F8DD6C7B3AC9672C7BACF3985CD473"
        );
        let tx = serde_json::json!({"TransactionType": "AccountSet", "Account": wallet.classic_address(),
            "Fee": "10", "Sequence": 1, "NetworkID": 24100});
        let signed = Definitions::alphanet().scope(|| wallet.sign(&tx)).unwrap();
        assert_eq!(signed.tx_json["SigningPubKey"], wallet.public_key_hex());
        let keys = PqKeys::new([wallet.keypair().verifying_key().to_vec()]);
        let check =
            Definitions::alphanet().scope(|| verify_transaction_with_keys(&signed.tx_json, &keys));
        assert_eq!(check.unwrap(), SignatureCheck::Valid);
        // The blob carries AlphaNet's NetworkID, so the develop numbers refuse it.
        assert!(wallet.sign(&tx).is_err());
    }
}
