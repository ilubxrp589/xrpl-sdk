//! Verification of the five proofs, against what `xrpld` accepts:
//!
//! - `xrpld`'s own tests of its wrapper (`src/tests/libxrpl/protocol/
//!   LatticeConfidential.cpp` at `5f17c29`, ported test by test) on its
//!   vectors (`tests/vectors/xrpld_5f17c29_lattice.json`): each honest proof
//!   holds for its statement and context and for nothing else; every proof
//!   that is not the honest one is refused; and the key-error vectors of the
//!   older register relation are refused;
//! - the proofs that AlphaNet's ledger accepted (`tests/vectors/
//!   alphanet_drill_2026_12_11.json`): each statement rebuilt from the
//!   transactions and their metadata as `xrpld` built it, each proof
//!   verified, and bytes flipped across each proof refused;
//! - the C itself, when `LATTICE_VERIFY_ORACLE` names a test-only build of
//!   Lether's verifiers and provers with a small stdin driver (the build
//!   lives outside this repository and is never linked into the crate):
//!   honest proofs for random witnesses must verify here too, and mutated
//!   proofs and statements must get the C's verdict ([`the_c_agrees`]).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_lattice::params::{
    CIPHERTEXT_BYTES, DEGREE, DELTA, KEY_RANK, MAX_PROOF_BYTES, POLY_BYTES, PUBLIC_KEY_BYTES, Q,
    REFRESH_PARTS, SEND_PARTS,
};
use xrpl_lattice::verify::{Proof, Relation, Verifier};
use xrpl_lattice::wire::{self, Ciphertext, Encryption, Poly, PublicKey};

/// A named change to a case.
type Change<T> = (&'static str, Box<dyn Fn(&mut T)>);

/// A proof check against one statement: proof, context.
type Check = Box<dyn Fn(&[u8], &[u8; 32]) -> bool>;

const VECTORS: &str = include_str!("vectors/xrpld_5f17c29_lattice.json");
const VECTORS_SHA256: &str = "f1675dd9438a7b4b1fff5067b8e674cf0a7cca495d00d9552baabe1cc0f1472d";

fn decode_base64(text: &str) -> Vec<u8> {
    fn value(c: u8) -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {c}"),
        }
    }
    let body = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in body.bytes() {
        acc = (acc << 6) | value(c);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).unwrap());
        }
    }
    out
}

fn vector(name: &str) -> Vec<u8> {
    assert_eq!(
        hex::encode(Sha256::digest(VECTORS.as_bytes())),
        VECTORS_SHA256
    );
    let all: Value = serde_json::from_str(VECTORS).unwrap();
    let v = all["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("no vector {name}"))
        .clone();
    decode_base64(v["base64"].as_str().unwrap())
}

/// xrpld's test `Reader`.
struct Reader {
    bytes: Vec<u8>,
    offset: usize,
}

impl Reader {
    fn new(name: &str) -> Self {
        Self {
            bytes: vector(name),
            offset: 0,
        }
    }
    fn take(&mut self, size: usize) -> &[u8] {
        let out = &self.bytes[self.offset..self.offset + size];
        self.offset += size;
        out
    }
    fn key(&mut self) -> PublicKey {
        wire::decode_public_key(self.take(PUBLIC_KEY_BYTES)).unwrap()
    }
    fn ciphertext(&mut self) -> Ciphertext {
        wire::decode_ciphertext(self.take(CIPHERTEXT_BYTES)).unwrap()
    }
    fn encryption(&mut self, parts: usize) -> Encryption {
        wire::decode_encryption(self.take((KEY_RANK + parts) * POLY_BYTES), parts).unwrap()
    }
    fn poly(&mut self) -> Poly {
        wire::decode_poly(self.take(POLY_BYTES)).unwrap()
    }
    fn amount(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn context(&mut self) -> [u8; 32] {
        self.take(32).try_into().unwrap()
    }
    fn rest(&mut self) -> Vec<u8> {
        let n = self.bytes.len() - self.offset;
        self.take(n).to_vec()
    }
}

/// The context every protocol vector's proof was made for: 0xC2 ^ i.
fn context() -> [u8; 32] {
    core::array::from_fn(|i| 0xC2 ^ i as u8)
}

fn other_context() -> [u8; 32] {
    let mut out = context();
    out[31] ^= 0x01;
    out
}

fn bump(c: &mut u64, by: u64) {
    *c = (*c + by) % Q;
}

/// Each proof that is not the honest one, as xrpld's test makes them: a
/// byte flipped at seven places, one byte less, one more, empty, over the
/// maximum, padded to the maximum, all 0x00 and all 0xFF.
fn bad_proofs(proof: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for k in 1..8 {
        let mut flipped = proof.to_vec();
        flipped[proof.len() * k / 8] ^= 0x10;
        out.push((format!("flipped byte {}", proof.len() * k / 8), flipped));
    }
    out.push(("one byte less".into(), proof[..proof.len() - 1].to_vec()));
    let mut longer = proof.to_vec();
    longer.push(0);
    out.push(("one byte more".into(), longer));
    out.push(("empty".into(), Vec::new()));
    let mut oversize = proof.to_vec();
    oversize.resize(MAX_PROOF_BYTES + 1, 0x55);
    out.push(("over the maximum".into(), oversize));
    let mut maximum = proof.to_vec();
    maximum.resize(MAX_PROOF_BYTES, 0x55);
    out.push(("padded to the maximum".into(), maximum));
    out.push(("all 0x00".into(), vec![0; proof.len()]));
    out.push(("all 0xFF".into(), vec![0xFF; proof.len()]));
    out
}

fn expect_proof_checks(name: &str, proof: &[u8], check: impl Fn(&[u8], &[u8; 32]) -> bool) {
    assert!(check(proof, &context()), "{name}: the honest proof");
    assert!(!check(proof, &other_context()), "{name}: another context");
    for (what, bad) in bad_proofs(proof) {
        assert!(!check(&bad, &context()), "{name}: {what}");
    }
}

#[derive(Clone)]
struct SendCase {
    sender: PublicKey,
    destination: PublicKey,
    issuer: PublicKey,
    spending: Ciphertext,
    send: Encryption,
    proof: Vec<u8>,
}

fn load_send() -> SendCase {
    let mut r = Reader::new("kSendVector");
    SendCase {
        sender: r.key(),
        destination: r.key(),
        issuer: r.key(),
        spending: r.ciphertext(),
        send: r.encryption(SEND_PARTS),
        proof: r.rest(),
    }
}

impl SendCase {
    fn check(&self, v: &Verifier, proof: &[u8], ctx: &[u8; 32]) -> bool {
        v.send(
            proof,
            ctx,
            &self.sender,
            &self.destination,
            &self.issuer,
            &self.spending,
            &self.send,
        )
    }
}

#[test]
fn send_accepts_the_honest_proof_and_refuses_the_rest() {
    let v = Verifier::new();
    let c = load_send();
    expect_proof_checks("send", &c.proof, |p, ctx| c.check(&v, p, ctx));
    let changes: Vec<Change<SendCase>> = vec![
        (
            "another sender key",
            Box::new(|x| bump(&mut x.sender.b[0][7], 1)),
        ),
        (
            "another destination key",
            Box::new(|x| bump(&mut x.destination.b[0][7], 1)),
        ),
        (
            "another issuer key",
            Box::new(|x| bump(&mut x.issuer.b[0][7], 1)),
        ),
        (
            "another spending u",
            Box::new(|x| bump(&mut x.spending.u[3][0], 1)),
        ),
        (
            "another spending v",
            Box::new(|x| bump(&mut x.spending.v[0], DELTA)),
        ),
        ("another c", Box::new(|x| bump(&mut x.send.c[0][9], 1))),
        (
            "another part 0",
            Box::new(|x| bump(&mut x.send.parts[0][5], 1)),
        ),
        (
            "another part 1",
            Box::new(|x| bump(&mut x.send.parts[1][5], 1)),
        ),
        (
            "another part 2",
            Box::new(|x| bump(&mut x.send.parts[2][5], 1)),
        ),
        (
            "destination and issuer swapped",
            Box::new(|x| core::mem::swap(&mut x.destination, &mut x.issuer)),
        ),
        (
            "two parts",
            Box::new(|x| {
                let _ = x.send.parts.pop();
            }),
        ),
    ];
    for (what, change) in changes {
        let mut changed = c.clone();
        change(&mut changed);
        assert!(!changed.check(&v, &c.proof, &context()), "send: {what}");
    }
}

#[derive(Clone)]
struct RefreshCase {
    holder: PublicKey,
    issuer: PublicKey,
    balance: Ciphertext,
    refresh: Encryption,
    proof: Vec<u8>,
}

fn load_refresh() -> RefreshCase {
    let mut r = Reader::new("kRefreshVector");
    RefreshCase {
        holder: r.key(),
        issuer: r.key(),
        balance: r.ciphertext(),
        refresh: r.encryption(REFRESH_PARTS),
        proof: r.rest(),
    }
}

impl RefreshCase {
    fn check(&self, v: &Verifier, proof: &[u8], ctx: &[u8; 32]) -> bool {
        v.refresh(
            proof,
            ctx,
            &self.holder,
            &self.issuer,
            &self.balance,
            &self.refresh,
        )
    }
}

#[test]
fn refresh_accepts_the_honest_proof_and_refuses_the_rest() {
    let v = Verifier::new();
    let c = load_refresh();
    expect_proof_checks("refresh", &c.proof, |p, ctx| c.check(&v, p, ctx));
    let changes: Vec<Change<RefreshCase>> = vec![
        (
            "another holder key",
            Box::new(|x| bump(&mut x.holder.b[0][7], 1)),
        ),
        (
            "another issuer key",
            Box::new(|x| bump(&mut x.issuer.b[0][7], 1)),
        ),
        (
            "another balance u",
            Box::new(|x| bump(&mut x.balance.u[3][0], 1)),
        ),
        (
            "another balance v",
            Box::new(|x| bump(&mut x.balance.v[0], DELTA)),
        ),
        ("another c", Box::new(|x| bump(&mut x.refresh.c[0][9], 1))),
        (
            "another part 0",
            Box::new(|x| bump(&mut x.refresh.parts[0][5], 1)),
        ),
        (
            "another part 1",
            Box::new(|x| bump(&mut x.refresh.parts[1][5], 1)),
        ),
        (
            "three parts",
            Box::new(|x| {
                let last = *x.refresh.parts.last().unwrap();
                x.refresh.parts.push(last);
            }),
        ),
    ];
    for (what, change) in changes {
        let mut changed = c.clone();
        change(&mut changed);
        assert!(!changed.check(&v, &c.proof, &context()), "refresh: {what}");
    }
}

#[derive(Clone)]
struct ConvertBackCase {
    holder: PublicKey,
    spending: Ciphertext,
    amount: u32,
    proof: Vec<u8>,
}

fn load_convert_back() -> ConvertBackCase {
    let mut r = Reader::new("kConvertBackVector");
    ConvertBackCase {
        holder: r.key(),
        spending: r.ciphertext(),
        amount: r.amount(),
        proof: r.rest(),
    }
}

impl ConvertBackCase {
    fn check(&self, v: &Verifier, proof: &[u8], ctx: &[u8; 32]) -> bool {
        v.convert_back(proof, ctx, &self.holder, &self.spending, self.amount)
    }
}

#[test]
fn convert_back_accepts_the_honest_proof_and_refuses_the_rest() {
    let v = Verifier::new();
    let c = load_convert_back();
    expect_proof_checks("convertback", &c.proof, |p, ctx| c.check(&v, p, ctx));
    let changes: Vec<Change<ConvertBackCase>> = vec![
        (
            "another holder key",
            Box::new(|x| bump(&mut x.holder.b[0][7], 1)),
        ),
        (
            "another spending u",
            Box::new(|x| bump(&mut x.spending.u[3][0], 1)),
        ),
        (
            "another spending v",
            Box::new(|x| bump(&mut x.spending.v[0], DELTA)),
        ),
        ("another amount", Box::new(|x| x.amount ^= 1)),
        (
            "the amount plus one",
            Box::new(|x| x.amount = x.amount.wrapping_add(1)),
        ),
    ];
    for (what, change) in changes {
        let mut changed = c.clone();
        change(&mut changed);
        assert!(
            !changed.check(&v, &c.proof, &context()),
            "convertback: {what}"
        );
    }
}

#[derive(Clone)]
struct ClawbackCase {
    issuer: PublicKey,
    mirror: Ciphertext,
    message: Poly,
    proof: Vec<u8>,
}

fn load_clawback() -> ClawbackCase {
    let mut r = Reader::new("kClawbackVector");
    ClawbackCase {
        issuer: r.key(),
        mirror: r.ciphertext(),
        message: r.poly(),
        proof: r.rest(),
    }
}

impl ClawbackCase {
    fn check(&self, v: &Verifier, proof: &[u8], ctx: &[u8; 32]) -> bool {
        v.clawback(proof, ctx, &self.issuer, &self.mirror, &self.message)
    }
}

#[test]
fn clawback_accepts_the_honest_proof_and_refuses_the_rest() {
    let v = Verifier::new();
    let c = load_clawback();
    expect_proof_checks("clawback", &c.proof, |p, ctx| c.check(&v, p, ctx));
    let changes: Vec<Change<ClawbackCase>> = vec![
        (
            "another issuer key",
            Box::new(|x| bump(&mut x.issuer.b[0][7], 1)),
        ),
        (
            "another mirror u",
            Box::new(|x| bump(&mut x.mirror.u[3][0], 1)),
        ),
        (
            "another mirror v",
            Box::new(|x| bump(&mut x.mirror.v[0], DELTA)),
        ),
        ("another message", Box::new(|x| bump(&mut x.message[0], 1))),
    ];
    for (what, change) in changes {
        let mut changed = c.clone();
        change(&mut changed);
        assert!(!changed.check(&v, &c.proof, &context()), "clawback: {what}");
    }
}

#[test]
fn register_accepts_the_honest_proof_and_refuses_the_rest() {
    let v = Verifier::new();
    let mut r = Reader::new("kRegisterVector");
    let key = r.key();
    let proof = r.rest();
    expect_proof_checks("register", &proof, |p, ctx| v.register(p, ctx, &key));
    for (what, at) in [
        ("another key", (0, 7)),
        ("another last coefficient", (24, 63)),
    ] {
        let mut changed = key.clone();
        bump(&mut changed.b[at.0][at.1], 1);
        assert!(
            !v.register(&proof, &context(), &changed),
            "register: {what}"
        );
    }
}

#[test]
fn register_refuses_a_key_with_a_large_error() {
    let v = Verifier::new();
    for name in [
        "kRegisterSmallKeyErrorVector",
        "kRegisterLargeKeyErrorVector",
    ] {
        let mut r = Reader::new(name);
        let key = r.key();
        let proof = r.rest();
        assert!(!v.register(&proof, &context(), &key), "{name}");
    }
    // The ConfidentialTransferLattice suite's vectors carry their own
    // context: an IssuanceSet's and a Convert's key with a large error.
    for name in [
        "kIssuerSmallKeyErrorVector",
        "kIssuerLargeKeyErrorVector",
        "kHolderSmallKeyErrorVector",
        "kHolderLargeKeyErrorVector",
    ] {
        let mut r = Reader::new(name);
        let ctx = r.context();
        let key = r.key();
        let proof = r.rest();
        assert!(!v.register(&proof, &ctx, &key), "{name}");
        assert!(!v.register(&proof, &context(), &key), "{name}");
    }
}

/// The honest proof of each vector, its relation, and its size.
fn honest_proofs() -> Vec<(Relation, Vec<u8>)> {
    vec![
        (Relation::Send, load_send().proof),
        (Relation::Refresh, load_refresh().proof),
        (Relation::ConvertBack, load_convert_back().proof),
        (Relation::Clawback, load_clawback().proof),
        (Relation::Register, {
            let mut r = Reader::new("kRegisterVector");
            let _ = r.key();
            r.rest()
        }),
    ]
}

#[test]
fn proofs_decode_and_encode_to_the_same_bytes() {
    let sizes = [40_123, 39_910, 30_873, 29_487, 25_393];
    for ((relation, proof), size) in honest_proofs().into_iter().zip(sizes) {
        assert_eq!(proof.len(), size, "{relation:?}");
        let decoded = Proof::decode(relation, &proof).unwrap();
        assert_eq!(decoded.relation(), relation);
        assert_eq!(decoded.encode(), proof, "{relation:?}");
        // One byte more or less is not a proof; nor is another relation's.
        assert!(Proof::decode(relation, &proof[..proof.len() - 1]).is_none());
        let mut longer = proof.clone();
        longer.push(0);
        assert!(Proof::decode(relation, &longer).is_none());
        assert!(Proof::decode(relation, &[]).is_none());
    }
}

#[test]
fn a_proof_of_one_relation_is_no_proof_of_another() {
    let v = Verifier::new();
    let send = load_send();
    let convert_back = load_convert_back();
    let clawback = load_clawback();
    for (relation, proof) in honest_proofs() {
        if relation != Relation::Send {
            assert!(!send.check(&v, &proof, &context()), "{relation:?} as send");
        }
        if relation != Relation::ConvertBack {
            assert!(
                !convert_back.check(&v, &proof, &context()),
                "{relation:?} as convertback"
            );
        }
        if relation != Relation::Clawback {
            assert!(
                !clawback.check(&v, &proof, &context()),
                "{relation:?} as clawback"
            );
        }
        if relation != Relation::Register {
            assert!(
                !v.register(&proof, &context(), &send.sender),
                "{relation:?} as register"
            );
        }
    }
}

#[test]
fn the_free_functions_agree_with_a_verifier() {
    let c = load_convert_back();
    assert!(xrpl_lattice::verify::convert_back(
        &c.proof,
        &context(),
        &c.holder,
        &c.spending,
        c.amount
    ));
    assert!(!xrpl_lattice::verify::convert_back(
        &c.proof,
        &other_context(),
        &c.holder,
        &c.spending,
        c.amount
    ));
    let _ = DEGREE;
}

// ---------------------------------------------------------------------------
// AlphaNet: the proofs its ledger accepted in the drill of 2026-12-11.

const DRILL: &str = include_str!("vectors/alphanet_drill_2026_12_11.json");
const DRILL_SHA256: &str = "aeb7a06f659130464702e7c0a3252070df2af169a9c7dde2bbf37de14355d689";

fn drill() -> Vec<Value> {
    assert_eq!(hex::encode(Sha256::digest(DRILL.as_bytes())), DRILL_SHA256);
    let all: Value = serde_json::from_str(DRILL).unwrap();
    all["vectors"].as_array().unwrap().clone()
}

fn field(v: &Value, name: &str) -> Vec<u8> {
    hex::decode(v[name].as_str().unwrap_or_else(|| panic!("no {name}"))).unwrap()
}

fn number(v: &Value, name: &str) -> u32 {
    u32::try_from(v[name].as_u64().unwrap_or_else(|| panic!("no {name}"))).unwrap()
}

fn key_of(v: &Value, name: &str) -> PublicKey {
    wire::decode_public_key(&field(v, name)).unwrap()
}

/// One drill proof with its statement as xrpld rebuilt it, and a check that
/// takes a proof and a context.
struct DrillCase {
    step: String,
    relation: Relation,
    proof: Vec<u8>,
    context: [u8; 32],
    /// The contexts the transaction would have had with another version,
    /// account or destination: each must fail.
    near_contexts: Vec<(&'static str, [u8; 32])>,
    check: Check,
    /// The same proof against a changed statement: each must fail.
    changed: Vec<(&'static str, Check)>,
}

fn drill_cases() -> Vec<DrillCase> {
    use xrpl_lattice::context;
    let all = drill();
    let keys: Vec<PublicKey> = all
        .iter()
        .filter(|v| v["relation"] == "register")
        .map(|v| key_of(v, "key"))
        .collect();
    let mut out = Vec::new();
    for v in &all {
        let account: [u8; 20] = field(v, "account").try_into().unwrap();
        let issuance: [u8; 24] = field(v, "issuance").try_into().unwrap();
        let sequence = number(v, "sequence");
        let proof = field(v, "proof");
        let step = v["step"].as_str().unwrap().to_owned();
        let case = match v["relation"].as_str().unwrap() {
            "register" => {
                let key = key_of(v, "key");
                let issuer_set = v["transaction_type"] == "MPTokenIssuanceSet";
                let ctx = |seq| {
                    if issuer_set {
                        context::issuance_set(&account, &issuance, seq)
                    } else {
                        context::convert(&account, &issuance, seq)
                    }
                };
                let other = keys.iter().find(|k| **k != key).unwrap().clone();
                DrillCase {
                    step,
                    relation: Relation::Register,
                    proof,
                    context: ctx(sequence),
                    near_contexts: vec![
                        ("the next sequence", ctx(sequence + 1)),
                        (
                            "the other register context",
                            if issuer_set {
                                context::convert(&account, &issuance, sequence)
                            } else {
                                context::issuance_set(&account, &issuance, sequence)
                            },
                        ),
                    ],
                    check: {
                        let key = key.clone();
                        Box::new(move |p, c| xrpl_lattice::verify::register(p, c, &key))
                    },
                    changed: vec![(
                        "another account's key",
                        Box::new(move |p, c| xrpl_lattice::verify::register(p, c, &other)),
                    )],
                }
            }
            "send" => {
                let destination: [u8; 20] = field(v, "destination").try_into().unwrap();
                let version = number(v, "version");
                let sender = key_of(v, "sender_key");
                let dest = key_of(v, "destination_key");
                let issuer = key_of(v, "issuer_key");
                let spending = wire::decode_ciphertext(&field(v, "spending")).unwrap();
                let enc = wire::decode_encryption(&field(v, "encryption"), SEND_PARTS).unwrap();
                let check = {
                    let (s, d, i, sp, e) = (
                        sender.clone(),
                        dest.clone(),
                        issuer.clone(),
                        spending.clone(),
                        enc.clone(),
                    );
                    Box::new(move |p: &[u8], c: &[u8; 32]| {
                        xrpl_lattice::verify::send(p, c, &s, &d, &i, &sp, &e)
                    }) as Check
                };
                let mut bumped = spending.clone();
                bump(&mut bumped.v[0], 1);
                let mut swapped = enc.clone();
                swapped.parts.swap(1, 2);
                let changed: Vec<(&'static str, Check)> = vec![
                    ("destination and issuer keys swapped", {
                        let (s, d, i, sp, e) = (
                            sender.clone(),
                            dest.clone(),
                            issuer.clone(),
                            spending.clone(),
                            enc.clone(),
                        );
                        Box::new(move |p, c| xrpl_lattice::verify::send(p, c, &s, &i, &d, &sp, &e))
                    }),
                    ("the spending after the send, not before", {
                        let (s, d, i, e) =
                            (sender.clone(), dest.clone(), issuer.clone(), enc.clone());
                        Box::new(move |p, c| {
                            xrpl_lattice::verify::send(p, c, &s, &d, &i, &bumped, &e)
                        })
                    }),
                    ("destination and issuer parts swapped", {
                        let (s, d, i, sp) = (
                            sender.clone(),
                            dest.clone(),
                            issuer.clone(),
                            spending.clone(),
                        );
                        Box::new(move |p, c| {
                            xrpl_lattice::verify::send(p, c, &s, &d, &i, &sp, &swapped)
                        })
                    }),
                ];
                DrillCase {
                    step,
                    relation: Relation::Send,
                    proof,
                    context: context::send(&account, &issuance, sequence, &destination, version),
                    near_contexts: vec![
                        (
                            "version + 1",
                            context::send(&account, &issuance, sequence, &destination, version + 1),
                        ),
                        (
                            "version 0",
                            context::send(&account, &issuance, sequence, &destination, 0),
                        ),
                        (
                            "account and destination swapped",
                            context::send(&destination, &issuance, sequence, &account, version),
                        ),
                    ],
                    check,
                    changed,
                }
            }
            "convertback" => {
                let version = number(v, "version");
                let amount = number(v, "amount");
                let holder = key_of(v, "key");
                let spending = wire::decode_ciphertext(&field(v, "spending")).unwrap();
                let check = {
                    let (h, sp) = (holder.clone(), spending.clone());
                    Box::new(move |p: &[u8], c: &[u8; 32]| {
                        xrpl_lattice::verify::convert_back(p, c, &h, &sp, amount)
                    }) as Check
                };
                let changed: Vec<(&'static str, Check)> = vec![
                    ("amount + 1", {
                        let (h, sp) = (holder.clone(), spending.clone());
                        Box::new(move |p, c| {
                            xrpl_lattice::verify::convert_back(p, c, &h, &sp, amount + 1)
                        })
                    }),
                    ("amount 0", {
                        let (h, sp) = (holder.clone(), spending.clone());
                        Box::new(move |p, c| xrpl_lattice::verify::convert_back(p, c, &h, &sp, 0))
                    }),
                    ("another key", {
                        let other = keys.iter().find(|k| **k != holder).unwrap().clone();
                        let sp = spending.clone();
                        Box::new(move |p, c| {
                            xrpl_lattice::verify::convert_back(p, c, &other, &sp, amount)
                        })
                    }),
                ];
                DrillCase {
                    step,
                    relation: Relation::ConvertBack,
                    proof,
                    context: context::convert_back(&account, &issuance, sequence, version),
                    near_contexts: vec![
                        (
                            "version + 1",
                            context::convert_back(&account, &issuance, sequence, version + 1),
                        ),
                        (
                            "version 0",
                            context::convert_back(&account, &issuance, sequence, 0),
                        ),
                        (
                            "the next sequence",
                            context::convert_back(&account, &issuance, sequence + 1, version),
                        ),
                    ],
                    check,
                    changed,
                }
            }
            other => panic!("unexpected relation {other}"),
        };
        out.push(case);
    }
    out
}

/// Where the drill tests flip a byte: the first and last bytes and 62
/// places spread evenly between them.
fn drill_flips(len: usize) -> Vec<usize> {
    let mut at: Vec<usize> = (0..64).map(|k| k * (len - 1) / 63).collect();
    at.dedup();
    at
}

#[test]
fn alphanet_proofs_verify_and_their_changes_are_refused() {
    let cases = drill_cases();
    let count = |r| cases.iter().filter(|c| c.relation == r).count();
    assert_eq!(
        (
            count(Relation::Register),
            count(Relation::Send),
            count(Relation::ConvertBack)
        ),
        (3, 1, 1)
    );
    for case in &cases {
        let step = &case.step;
        assert!(
            (case.check)(&case.proof, &case.context),
            "{step}: the proof"
        );
        // It decodes and encodes to the same bytes.
        let decoded = Proof::decode(case.relation, &case.proof).unwrap();
        assert_eq!(decoded.encode(), case.proof, "{step}: the codec");
        let mut wrong = case.context;
        wrong[0] ^= 0x01;
        assert!(
            !(case.check)(&case.proof, &wrong),
            "{step}: a wrong context"
        );
        for (what, ctx) in &case.near_contexts {
            assert!(!(case.check)(&case.proof, ctx), "{step}: {what}");
        }
        for (what, check) in &case.changed {
            assert!(!check(&case.proof, &case.context), "{step}: {what}");
        }
        let flips = drill_flips(case.proof.len());
        for &at in &flips {
            let mut p = case.proof.clone();
            p[at] ^= 0x10;
            assert!(
                !(case.check)(&p, &case.context),
                "{step}: byte {at} flipped"
            );
        }
        let mut short = case.proof.clone();
        short.pop();
        assert!(!(case.check)(&short, &case.context), "{step}: a byte short");
        let mut long = case.proof.clone();
        long.push(0);
        assert!(!(case.check)(&long, &case.context), "{step}: a byte more");
        println!(
            "alphanet {step} ({:?}, {} bytes): verified; refused: {} flips, a wrong context, \
             {} near contexts, {} changed statements, truncated, extended",
            case.relation,
            case.proof.len(),
            flips.len(),
            case.near_contexts.len(),
            case.changed.len()
        );
    }
}
