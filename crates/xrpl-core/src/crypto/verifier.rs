//! One signature check, as `xrpld` makes it for every signature object of a
//! transaction (`verifyAnyKey`, `STTx.cpp:461-490` at `683bd971f0`): a key
//! the ledger takes verifies directly; with the `pq` feature, a 21-byte
//! account reference is resolved first, through the key a `PQKeySet` carries
//! or a lookup of `PQPublicKey` entries, and one that cannot be resolved is
//! recorded, not refused.

use super::verify_signing_data;
use crate::CoreError;

/// Checks signatures for one transaction, remembering the references it
/// could not resolve.
pub(crate) struct Verifier<'a> {
    #[cfg(feature = "pq")]
    lookup: Option<&'a dyn super::pq_key::PqKeyLookup>,
    /// The key id and the key a publishing `PQKeySet` carries: a reference
    /// to it is verified with that key, with no lookup (`STTx.cpp:476-477`).
    #[cfg(feature = "pq")]
    own: Option<([u8; 20], Vec<u8>)>,
    /// The key ids of the references no key was found for, in order.
    #[cfg(feature = "pq")]
    unresolved: Vec<[u8; 20]>,
    #[cfg(not(feature = "pq"))]
    _lookup: core::marker::PhantomData<&'a ()>,
}

impl<'a> Verifier<'a> {
    /// A verifier with no key lookup and no published key.
    pub(crate) fn plain() -> Self {
        Self {
            #[cfg(feature = "pq")]
            lookup: None,
            #[cfg(feature = "pq")]
            own: None,
            #[cfg(feature = "pq")]
            unresolved: Vec::new(),
            #[cfg(not(feature = "pq"))]
            _lookup: core::marker::PhantomData,
        }
    }

    /// A verifier for `tx`: the key it publishes if it is a `PQKeySet` with
    /// a well-formed `PQPublicKey` (`publishedPqKeyID`, `STTx.cpp:386-396`),
    /// and `lookup` for any other reference.
    #[cfg(feature = "pq")]
    pub(crate) fn for_transaction(
        tx: &serde_json::Value,
        lookup: Option<&'a dyn super::pq_key::PqKeyLookup>,
    ) -> Self {
        let mut verifier = Self::plain();
        verifier.lookup = lookup;
        verifier.own = published_key(tx).map(|key| {
            let id = super::signing::public_key_to_account_id(&key);
            (id, key)
        });
        verifier
    }

    /// A verifier for `tx` with no lookup (see [`Self::for_transaction`]).
    #[cfg(not(feature = "pq"))]
    pub(crate) fn for_transaction(_tx: &serde_json::Value) -> Self {
        Self::plain()
    }

    /// The key a publishing `PQKeySet` carries, if `tx` is one.
    #[cfg(feature = "pq")]
    pub(crate) fn published_key(&self) -> Option<&[u8]> {
        self.own.as_ref().map(|(_, key)| key.as_slice())
    }

    /// Whether `signature` is `key`'s over `data`, as `verifyAnyKey` decides
    /// it. A reference with no key to verify with counts as valid and is
    /// recorded: `xrpld` defers it the same way (`STTx.cpp:479-482`), and
    /// the caller decides what an unresolved reference means.
    pub(crate) fn verify(
        &mut self,
        key: &[u8],
        data: &[u8],
        signature: &[u8],
    ) -> Result<bool, CoreError> {
        #[cfg(feature = "pq")]
        if let Some(id) = super::pq_key::account_reference_key_id(key) {
            if let Some((own_id, own_key)) = &self.own {
                if *own_id == id {
                    return verify_signing_data(own_key, data, signature);
                }
            }
            let Some(entry) = self.lookup.and_then(|l| l.pq_public_key(&id)) else {
                self.unresolved.push(id);
                return Ok(true);
            };
            // The ledger, or whoever answered the lookup, is not trusted: the
            // key must be one the key id names (STTx.cpp:484-488).
            return match entry.key_for(&id) {
                Some(raw) => verify_signing_data(raw, data, signature),
                None => Ok(false),
            };
        }
        verify_signing_data(key, data, signature)
    }

    /// [`Self::verify`] with the key and signature as hex.
    pub(crate) fn verify_hex(
        &mut self,
        public_key_hex: &str,
        data: &[u8],
        signature_hex: &str,
    ) -> Result<bool, CoreError> {
        let key = hex::decode(public_key_hex).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
        let sig = hex::decode(signature_hex).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
        self.verify(&key, data, &sig)
    }

    /// The key ids of the references no key was found for.
    #[cfg(feature = "pq")]
    pub(crate) fn into_unresolved(self) -> Vec<[u8; 20]> {
        self.unresolved
    }

    /// The verdict of a function that answers `true` or `false`: `ok`, or an
    /// error when `ok` rests on a reference it could not resolve (it has no
    /// lookup; `verify_transaction_with_keys` takes one).
    pub(crate) fn finish(self, ok: bool) -> Result<bool, CoreError> {
        #[cfg(feature = "pq")]
        if ok {
            if let Some(id) = self.unresolved.first() {
                return Err(CoreError::ValidationError(format!(
                    "a signature is by account reference to the key with key id {} \
                     (F1 and the key id as its SigningPubKey), and this function has no \
                     PQPublicKey entries to find that key: verify with \
                     crypto::verify_transaction_with_keys",
                    hex::encode_upper(id)
                )));
            }
        }
        Ok(ok)
    }
}

/// The 1312-byte key a `PQKeySet` publishes, if `tx` is one with a
/// well-formed key form in `PQPublicKey`.
#[cfg(feature = "pq")]
pub(crate) fn published_key(tx: &serde_json::Value) -> Option<Vec<u8>> {
    if tx.get("TransactionType").and_then(serde_json::Value::as_str) != Some("PQKeySet") {
        return None;
    }
    let form = hex::decode(tx.get("PQPublicKey")?.as_str()?).ok()?;
    super::pq_key::key_form_public_key(&form).map(<[u8]>::to_vec)
}
