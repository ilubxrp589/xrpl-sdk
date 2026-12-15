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

// ---------------------------------------------------------------------------
// The C: a test-only build of Lether's verifiers and provers behind a small
// stdin driver, named by `LATTICE_VERIFY_ORACLE`. Its protocol
// (little-endian):
//   'G' rel seed:u64 variant:u8 -> ok:u8 [ctx:32 statement len:u32 proof]
//   'V' rel ctx:32 statement len:u32 proof -> verdict:u8
//   'T' rel iters:u32 ctx:32 statement len:u32 proof -> ns:u64 verdict:u8
//   'Q' -> exit
// rel: 1 send, 2 refresh, 3 convertback, 4 clawback, 5 register. The
// statement is the polynomials of Lether's wrapper, each coefficient a u64
// in [0, q): send key(25) keys(75) c(28) parts(3) dec(28 + 1); refresh
// key(25) keys(50) c(28) parts(2) dec(28 + 1); convertback and clawback
// key(25) dec(28 + 1) msg(1); register key(25). Variants of 'G': 0 random,
// 1 amount 0, 2 amount 1, 3 the largest values (2^32 - 1), 4 counters near
// t (22 or 23 adds), 5 a zero balance and amount 0.

const ORACLE_RELATIONS: [(u8, Relation); 5] = [
    (1, Relation::Send),
    (2, Relation::Refresh),
    (3, Relation::ConvertBack),
    (4, Relation::Clawback),
    (5, Relation::Register),
];

fn oracle_polys(id: u8) -> usize {
    match id {
        1 => 25 + 75 + 28 + 3 + 28 + 1,
        2 => 25 + 50 + 28 + 2 + 28 + 1,
        3 | 4 => 25 + 28 + 1 + 1,
        _ => 25,
    }
}

/// One statement, context and proof in the oracle's layout.
#[derive(Clone)]
struct OracleCase {
    id: u8,
    ctx: [u8; 32],
    polys: Vec<Poly>,
    proof: Vec<u8>,
}

impl OracleCase {
    fn key(&self, at: usize) -> PublicKey {
        PublicKey {
            b: core::array::from_fn(|i| self.polys[at + i]),
        }
    }
    fn ciphertext(&self, at: usize) -> Ciphertext {
        Ciphertext {
            u: core::array::from_fn(|i| self.polys[at + i]),
            v: self.polys[at + KEY_RANK],
        }
    }
    fn encryption(&self, at: usize, parts: usize) -> Encryption {
        Encryption {
            c: core::array::from_fn(|i| self.polys[at + i]),
            parts: self.polys[at + KEY_RANK..at + KEY_RANK + parts].to_vec(),
        }
    }
    /// The amount of a convertback's message (its bits, in coefficients
    /// 0..32).
    fn amount(&self) -> u32 {
        let m = &self.polys[54];
        assert!(m[32..].iter().all(|&c| c == 0) && m.iter().all(|&c| c < 2));
        (0..32).fold(0u32, |a, j| a | (u32::try_from(m[j]).unwrap() << j))
    }
    fn set_amount(&mut self, amount: u32) {
        self.polys[54] = core::array::from_fn(|j| {
            if j < 32 {
                u64::from((amount >> j) & 1)
            } else {
                0
            }
        });
    }
    /// The Rust verdict, with the inputs xrpld's wrapper would get.
    fn rust(&self, v: &Verifier) -> bool {
        let (p, c) = (&self.proof, &self.ctx);
        match self.id {
            1 => {
                assert!(self.polys[..25] == self.polys[25..50], "key = keys[0]");
                v.send(
                    p,
                    c,
                    &self.key(25),
                    &self.key(50),
                    &self.key(75),
                    &self.ciphertext(131),
                    &self.encryption(100, SEND_PARTS),
                )
            }
            2 => {
                assert!(self.polys[..25] == self.polys[25..50], "key = keys[0]");
                v.refresh(
                    p,
                    c,
                    &self.key(25),
                    &self.key(50),
                    &self.ciphertext(105),
                    &self.encryption(75, REFRESH_PARTS),
                )
            }
            3 => v.convert_back(p, c, &self.key(0), &self.ciphertext(25), self.amount()),
            4 => v.clawback(p, c, &self.key(0), &self.ciphertext(25), &self.polys[54]),
            _ => v.register(p, c, &self.key(0)),
        }
    }
    fn statement_bytes(&self) -> Vec<u8> {
        self.polys
            .iter()
            .flatten()
            .flat_map(|c| c.to_le_bytes())
            .collect()
    }
}

struct Oracle {
    child: std::process::Child,
}

impl Oracle {
    fn start() -> Option<Self> {
        let path = std::env::var_os("LATTICE_VERIFY_ORACLE")?;
        let child = std::process::Command::new(path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("start the oracle");
        Some(Self { child })
    }
    fn write(&mut self, bytes: &[u8]) {
        use std::io::Write;
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(bytes).unwrap();
        stdin.flush().unwrap();
    }
    fn read(&mut self, n: usize) -> Vec<u8> {
        use std::io::Read;
        let mut out = vec![0u8; n];
        self.child
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut out)
            .unwrap();
        out
    }
    fn generate(&mut self, id: u8, seed: u64, variant: u8) -> Option<OracleCase> {
        let mut msg = vec![b'G', id];
        msg.extend_from_slice(&seed.to_le_bytes());
        msg.push(variant);
        self.write(&msg);
        if self.read(1)[0] == 0 {
            return None;
        }
        let ctx: [u8; 32] = self.read(32).try_into().unwrap();
        let raw = self.read(oracle_polys(id) * DEGREE * 8);
        let polys = raw
            .chunks_exact(DEGREE * 8)
            .map(|p| {
                core::array::from_fn(|i| {
                    u64::from_le_bytes(p[i * 8..i * 8 + 8].try_into().unwrap())
                })
            })
            .collect();
        let len = u32::from_le_bytes(self.read(4).try_into().unwrap()) as usize;
        let proof = self.read(len);
        Some(OracleCase {
            id,
            ctx,
            polys,
            proof,
        })
    }
    fn case_bytes(case: &OracleCase) -> Vec<u8> {
        let mut msg = case.ctx.to_vec();
        msg.extend(case.statement_bytes());
        msg.extend_from_slice(&u32::try_from(case.proof.len()).unwrap().to_le_bytes());
        msg.extend_from_slice(&case.proof);
        msg
    }
    fn verify(&mut self, case: &OracleCase) -> bool {
        let mut msg = vec![b'V', case.id];
        msg.extend(Self::case_bytes(case));
        self.write(&msg);
        self.read(1)[0] == 1
    }
    /// Nanoseconds per verification over `iters`, and the verdict.
    fn time(&mut self, case: &OracleCase, iters: u32) -> (f64, bool) {
        let mut msg = vec![b'T', case.id];
        msg.extend_from_slice(&iters.to_le_bytes());
        msg.extend(Self::case_bytes(case));
        self.write(&msg);
        let ns = u64::from_le_bytes(self.read(8).try_into().unwrap());
        (ns as f64 / f64::from(iters), self.read(1)[0] == 1)
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        use std::io::Write;
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = stdin.write_all(b"Q");
            let _ = stdin.flush();
        }
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

/// splitmix64.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn below(state: &mut u64, n: usize) -> usize {
    usize::try_from(next(state) % u64::try_from(n).unwrap()).unwrap()
}

/// Add `by` to a random coefficient of one of `polys`, modulo q.
fn bump_in(case: &mut OracleCase, polys: core::ops::Range<usize>, by: u64, rng: &mut u64) {
    let at = polys.start + below(rng, polys.len());
    let i = below(rng, DEGREE);
    bump(&mut case.polys[at][i], by);
}

/// The mutated cases of one honest case: the proof's bytes, the context and
/// the statement.
fn oracle_mutations(
    case: &OracleCase,
    other: Option<&OracleCase>,
    rng: &mut u64,
) -> Vec<(&'static str, OracleCase)> {
    let mut out: Vec<(&'static str, OracleCase)> = Vec::new();
    let with_proof = |p: Vec<u8>| OracleCase {
        proof: p,
        ..case.clone()
    };
    let len = case.proof.len();
    for k in 0..16 {
        let mut p = case.proof.clone();
        p[k * (len - 1) / 15] ^= 0x10;
        out.push(("a byte flipped (spread)", with_proof(p)));
    }
    for _ in 0..8 {
        let mut p = case.proof.clone();
        let at = below(rng, len);
        p[at] ^= 1 << below(rng, 8);
        out.push(("a bit flipped (random)", with_proof(p)));
    }
    for bit in [0x01u8, 0x80] {
        let mut p = case.proof.clone();
        p[len - 1] ^= bit;
        out.push(("the last byte changed", with_proof(p)));
    }
    out.push(("one byte short", with_proof(case.proof[..len - 1].to_vec())));
    out.push(("half the proof", with_proof(case.proof[..len / 2].to_vec())));
    out.push(("empty", with_proof(Vec::new())));
    for extra in [0x00u8, 0x01, 0x55] {
        let mut p = case.proof.clone();
        p.push(extra);
        out.push(("one byte more", with_proof(p)));
    }
    {
        let mut p = case.proof.clone();
        p.resize(MAX_PROOF_BYTES + 1, 0x55);
        out.push(("over the maximum", with_proof(p)));
    }
    {
        let mut p = case.proof.clone();
        let a = below(rng, len / 64 - 1) * 32;
        let b = a + 32 + below(rng, (len - a - 64) / 32) * 32;
        let (x, y) = (p[a..a + 32].to_vec(), p[b..b + 32].to_vec());
        p[a..a + 32].copy_from_slice(&y);
        p[b..b + 32].copy_from_slice(&x);
        out.push(("two 32-byte blocks swapped", with_proof(p)));
    }
    if let Some(o) = other {
        out.push(("another statement's proof", with_proof(o.proof.clone())));
    }
    for (byte, bit) in [(0usize, 0x01u8), (31, 0x80)] {
        let mut c = case.clone();
        c.ctx[byte] ^= bit;
        out.push(("a wrong context", c));
    }
    let mut stmt = |name: &'static str, f: &dyn Fn(&mut OracleCase, &mut u64)| {
        let mut c = case.clone();
        f(&mut c, rng);
        out.push((name, c));
    };
    match case.id {
        1 | 2 => {
            let parts = if case.id == 1 { 3 } else { 2 };
            let (keys, cs, ps, dec) = (
                25,
                25 + 25 * parts,
                25 + 25 * parts + 28,
                25 + 25 * parts + 28 + parts,
            );
            stmt("the prover's key", &|c, r| {
                bump_in(c, keys..keys + 25, 1, r);
                let k: Vec<Poly> = c.polys[keys..keys + 25].to_vec();
                c.polys[..25].copy_from_slice(&k);
            });
            stmt("another key", &|c, r| bump_in(c, keys + 25..cs, 1, r));
            stmt("c", &|c, r| bump_in(c, cs..ps, 1, r));
            stmt("c by Δ", &|c, r| bump_in(c, cs..ps, DELTA, r));
            for part in 0..parts {
                stmt("a part", &|c, r| bump_in(c, ps + part..ps + part + 1, 1, r));
            }
            stmt("a part by Δ", &|c, r| bump_in(c, ps..ps + 1, DELTA, r));
            stmt("the last two parts swapped", &|c, _| {
                c.polys.swap(ps + parts - 2, ps + parts - 1)
            });
            stmt("the last two keys swapped", &|c, _| {
                for i in 0..25 {
                    c.polys
                        .swap(keys + 25 * (parts - 2) + i, keys + 25 * (parts - 1) + i);
                }
                let k: Vec<Poly> = c.polys[keys..keys + 25].to_vec();
                c.polys[..25].copy_from_slice(&k);
            });
            stmt("the balance's u", &|c, r| bump_in(c, dec..dec + 28, 1, r));
            stmt("the balance's v", &|c, r| {
                bump_in(c, dec + 28..dec + 29, 1, r)
            });
            stmt("the balance's v by Δ", &|c, r| {
                bump_in(c, dec + 28..dec + 29, DELTA, r)
            });
            stmt("the balance's v by -1", &|c, r| {
                bump_in(c, dec + 28..dec + 29, Q - 1, r)
            });
        }
        3 | 4 => {
            stmt("the key", &|c, r| bump_in(c, 0..25, 1, r));
            stmt("the key by Δ", &|c, r| bump_in(c, 0..25, DELTA, r));
            stmt("the balance's u", &|c, r| bump_in(c, 25..53, 1, r));
            stmt("the balance's v", &|c, r| bump_in(c, 53..54, 1, r));
            stmt("the balance's v by Δ", &|c, r| {
                bump_in(c, 53..54, DELTA, r)
            });
            stmt("the balance's v by -Δ", &|c, r| {
                bump_in(c, 53..54, Q - DELTA, r)
            });
            if case.id == 3 {
                let a = case.amount();
                for (name, b) in [
                    ("amount + 1", a.wrapping_add(1)),
                    ("amount - 1", a.wrapping_sub(1)),
                    ("amount, top bit", a ^ 0x8000_0000),
                ] {
                    stmt(name, &|c, _| c.set_amount(b));
                }
            } else {
                stmt("the message + 1", &|c, r| bump_in(c, 54..55, 1, r));
                stmt("the message - 1", &|c, r| bump_in(c, 54..55, Q - 1, r));
                stmt("the message, its first coefficient + 1", &|c, _| {
                    bump(&mut c.polys[54][0], 1)
                });
            }
        }
        _ => {
            stmt("the key", &|c, r| bump_in(c, 0..25, 1, r));
            stmt("the key by -1", &|c, r| bump_in(c, 0..25, Q - 1, r));
            stmt("the key by Δ", &|c, r| bump_in(c, 0..25, DELTA, r));
            stmt("a key coefficient 0", &|c, r| {
                let (a, i) = (below(r, 25), below(r, DEGREE));
                c.polys[a][i] = 0;
            });
        }
    }
    out
}

#[derive(Default)]
struct Tally {
    seeds: u32,
    honest: u32,
    mutated: u32,
    agree: u32,
    c_accepts: u32,
    rust_accepts: u32,
    reencoded: u32,
    decoded: u32,
}

#[test]
fn the_c_agrees() {
    let Some(mut c) = Oracle::start() else {
        println!("LATTICE_VERIFY_ORACLE is not set: the C differential is skipped");
        return;
    };
    let cases: u32 = std::env::var("LATTICE_VERIFY_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(50);
    // A run can be split: one relation (its oracle id), from a seed.
    let only: Option<u8> = std::env::var("LATTICE_VERIFY_RELATION")
        .ok()
        .and_then(|s| s.parse().ok());
    let from: u64 = std::env::var("LATTICE_VERIFY_FROM")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let v = Verifier::new();
    let mut disagreements = Vec::new();
    for (id, relation) in ORACLE_RELATIONS {
        if only.is_some_and(|o| o != id) {
            continue;
        }
        let mut t = Tally::default();
        let mut rng = 0x4C33_u64 ^ u64::from(id) ^ (from << 8);
        let mut prev: Option<OracleCase> = None;
        let mut seed = from;
        while t.honest < cases {
            let variant = u8::try_from(seed % 6).unwrap();
            seed += 1;
            t.seeds += 1;
            let Some(case) = c.generate(id, seed, variant) else {
                continue;
            };
            t.honest += 1;
            assert!(
                c.verify(&case),
                "{relation:?} seed {seed}: the C's own proof"
            );
            assert!(
                case.rust(&v),
                "{relation:?} seed {seed} variant {variant}: an honest proof"
            );
            let decoded = Proof::decode(relation, &case.proof).unwrap();
            assert_eq!(
                decoded.encode(),
                case.proof,
                "{relation:?} seed {seed}: the codec"
            );
            for (what, m) in oracle_mutations(&case, prev.as_ref(), &mut rng) {
                t.mutated += 1;
                let (cv, rv) = (c.verify(&m), m.rust(&v));
                t.c_accepts += u32::from(cv);
                t.rust_accepts += u32::from(rv);
                if cv == rv {
                    t.agree += 1;
                } else {
                    disagreements.push(format!(
                        "{relation:?} seed {seed} variant {variant}: {what}: C {cv}, Rust {rv}"
                    ));
                }
                if let Some(p) = Proof::decode(relation, &m.proof) {
                    t.decoded += 1;
                    t.reencoded += u32::from(p.encode() == m.proof);
                }
            }
            prev = Some(case);
        }
        println!(
            "the C and Rust, {relation:?} (seeds from {from}): {} honest proofs (from {} seeds) \
             verify in both; \
             {} mutated cases, {} same verdict, accepted by C {} / Rust {}; \
             {} mutated proofs decode, {} encode back to the same bytes",
            t.honest,
            t.seeds,
            t.mutated,
            t.agree,
            t.c_accepts,
            t.rust_accepts,
            t.decoded,
            t.reencoded
        );
        assert_eq!(
            t.decoded, t.reencoded,
            "{relation:?}: a proof that decodes encodes back"
        );
    }
    assert!(disagreements.is_empty(), "{disagreements:#?}");
}

#[test]
#[ignore = "timing: run in release with LATTICE_VERIFY_ORACLE"]
fn timing() {
    let Some(mut c) = Oracle::start() else {
        println!("LATTICE_VERIFY_ORACLE is not set: the timing is skipped");
        return;
    };
    let iters: u32 = std::env::var("LATTICE_VERIFY_ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let v = Verifier::new();
    for (id, relation) in ORACLE_RELATIONS {
        let case = (1..).find_map(|seed| c.generate(id, seed, 0)).unwrap();
        let start = std::time::Instant::now();
        assert!(case.rust(&v));
        let first = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..iters {
            assert!(case.rust(&v));
        }
        let rust = start.elapsed().as_secs_f64() * 1e3 / f64::from(iters);
        let (ns, ok) = c.time(&case, iters);
        assert!(ok);
        println!(
            "timing {relation:?} ({} proof bytes, {iters} runs): Rust {rust:.2} ms, C {:.2} ms \
             (Rust's first, with its tables: {:.2} ms)",
            case.proof.len(),
            ns / 1e6,
            first.as_secs_f64() * 1e3
        );
    }
}
