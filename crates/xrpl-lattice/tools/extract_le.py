"""One-time extraction from XRPLF/lether c2-xrpld @e873392 (read-only clone).

usage: python3 -I extract_le.py <lether clone> <out dir>

Writes:
  pp.rs                 the public matrix A of xrpld/lether-pp.c as a Rust table
  lether_demo_q43.json  golden inputs/outputs of LE's Sage demo data (keygen, encryption)
and prints the checks it made (A equal in every *-q43/data.h; pk = A^T s + e; the
encryption of convert-q43 equal to its c_ and ct_, as LE's selftest-encrypt.c checks).
"""
import hashlib, json, os, re, subprocess, sys

le, out = sys.argv[1], sys.argv[2]
Q = 8796093022933
D, M, N = 64, 28, 25


def arrays(path):
    text = open(path).read()
    found = {}
    for m in re.finditer(r"static int64_t (\w+)\[\] = \{(.*?)\};", text, re.S):
        found[m.group(1)] = [int(v) for v in re.findall(r"-?\d+", m.group(2))]
    return text, found


def sha(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


def blob(rel):
    return subprocess.check_output(["git", "-C", le, "rev-parse", "HEAD:" + rel]).decode().strip()


def pack(coeffs):
    """64 coefficients in [0, q) per polynomial, 44 bits each, LSB first."""
    assert len(coeffs) % D == 0
    outb = bytearray()
    for p in range(len(coeffs) // D):
        acc, bits = 0, 0
        for c in coeffs[p * D:(p + 1) * D]:
            assert 0 <= c < Q
            acc |= c << bits
            bits += 44
            while bits >= 8:
                outb.append(acc & 0xFF)
                acc >>= 8
                bits -= 8
        assert bits == 0
    return bytes(outb)


def modq(v):
    return v % Q


def mul_acc(acc, a, b):
    for i in range(D):
        for j in range(D):
            if i + j < D:
                acc[i + j] += a[i] * b[j]
            else:
                acc[i + j - D] -= a[i] * b[j]


commit = subprocess.check_output(["git", "-C", le, "rev-parse", "HEAD"]).decode().strip()
pp_rel = "xrpld/lether-pp.c"
_, pp = arrays(os.path.join(le, pp_rel))
text = open(os.path.join(le, pp_rel)).read()
m = re.search(r"const int64_t lether_pp_A\[LETHER_M \* LETHER_N \* LETHER_D\] = \{(.*?)\};", text, re.S)
A = [int(v) for v in re.findall(r"-?\d+", m.group(1))]
assert len(A) == M * N * D, len(A)
assert all(-Q // 2 <= a <= Q // 2 for a in A)
a_le = b"".join(a.to_bytes(8, "little", signed=True) for a in A)
print("A", len(A), "values; sha256(lether-pp.c)", sha(os.path.join(le, pp_rel)),
      "; sha256 of A as LE int64", hashlib.sha256(a_le).hexdigest())
for rel in ["demos/send-n3-q43", "demos/refresh-q43", "demos/convertback-q43", "demos/clawback-q43",
            "demos/register-q43", "demos/convert-q43"]:
    _, arr = arrays(os.path.join(le, rel, "data.h"))
    print("A_ of", rel, "equal:", arr.get("A_") == A)

# pp.rs
lines = [
    "// @generated from XRPLF/lether c2-xrpld @" + commit[:10] + " xrpld/lether-pp.c (git blob "
    + blob(pp_rel) + ",",
    "// sha256 " + sha(os.path.join(le, pp_rel)) + ") by the extraction script named in UPSTREAM.md:",
    "// do not edit. lether-pp.c is itself generated (xrpld/gen-pp.py) from the A_ of",
    "// demos/send-n3-q43/data.h, which every relation's data.h at log q 43 shares.",
    "// Copyright (c) 2022-2024 IBM; MIT (see LICENSE-MIT).",
    "",
    "/// The public matrix A of the mmPKE: `M` x `N` polynomials ([`KEY_RANK`] x",
    "/// [`RANDOMNESS_RANK`]), row-major, each [`DEGREE`] centred coefficients",
    "/// (in [-(q-1)/2, (q-1)/2]); `lether_pp_A` of `xrpld/lether-pp.c`.",
    "///",
    "/// [`KEY_RANK`]: crate::params::KEY_RANK",
    "/// [`RANDOMNESS_RANK`]: crate::params::RANDOMNESS_RANK",
    "/// [`DEGREE`]: crate::params::DEGREE",
    "#[rustfmt::skip]",
    "pub(crate) static A: [i64; 44_800] = [",
]
for i in range(0, len(A), 8):
    lines.append("    " + ", ".join(str(v) for v in A[i:i + 8]) + ",")
lines.append("];")
open(os.path.join(out, "pp.rs"), "w").write("\n".join(lines) + "\n")

# Keygen golden: demos/register-q43/data.h, pk_ = A^T sks_ + ske_.
reg_rel = "demos/register-q43/data.h"
_, reg = arrays(os.path.join(le, reg_rel))
s, e, pk = reg["sks_"], reg["ske_"], reg["pk_"]
assert len(s) == M * D and len(e) == N * D and len(pk) == N * D, (len(s), len(e), len(pk))
assert set(s) <= {0, 1} and set(e) <= {0, 1}, (set(s), set(e))
mine = []
for i in range(N):
    acc = list(e[i * D:(i + 1) * D])
    for j in range(M):
        mul_acc(acc, A[(j * N + i) * D:(j * N + i + 1) * D], s[j * D:(j + 1) * D])
    mine += [modq(v) for v in acc]
print("register-q43: pk_ = A^T sks_ + ske_ (mod q):", mine == [modq(v) for v in pk])

# Encryption golden: demos/convert-q43/data.h, as xrpld/selftest-encrypt.c.
conv_rel = "demos/convert-q43/data.h"
ctext, conv = arrays(os.path.join(le, conv_rel))
nparts = int(re.search(r"#define CONV_N (\d+)", ctext).group(1))
delta = int(re.search(r"#define CONV_DELTA (\d+)LL", ctext).group(1))
B, r, eu, y, c, ct, msg = (conv[k] for k in ["B_", "r_", "eu_", "y_", "c_", "ct_", "amount_bits_"])
assert len(B) == nparts * N * D and len(r) == N * D and len(eu) == M * D and len(y) == nparts * D
assert len(c) == M * D and len(ct) == nparts * D and len(msg) == D, len(msg)


def centre(x):
    v = x % Q
    return v - Q if v > Q // 2 else v


cc, vv = [], []
for i in range(M):
    acc = list(eu[i * D:(i + 1) * D])
    for j in range(N):
        mul_acc(acc, A[(i * N + j) * D:(i * N + j + 1) * D], r[j * D:(j + 1) * D])
    cc += [modq(v) for v in acc]
for p in range(nparts):
    acc = [y[p * D + k] + delta * centre(msg[k]) for k in range(D)]
    for j in range(N):
        key = [centre(v) for v in B[(p * N + j) * D:(p * N + j + 1) * D]]
        mul_acc(acc, key, r[j * D:(j + 1) * D])
    vv += [modq(v) for v in acc]
print("convert-q43: c_ and ct_ = encrypt(B_, r_, eu_, y_, amount_bits_):",
      cc == [modq(v) for v in c], vv == [modq(v) for v in ct], "delta", delta, "parts", nparts)
print("ranges: r", min(r), max(r), "eu", min(eu), max(eu), "y", min(y), max(y), "msg", sorted(set(msg)),
      "B centred", min(B) < 0)

golden = {
    "source": "XRPLF/lether c2-xrpld @" + commit + " (MIT, Copyright (c) 2022-2024 IBM)",
    "note": "LE's demo data, written by its Sage scripts (c2-rel-data.sage): public test "
            "witnesses of the repository, not keys of any account. Polynomials are packed as "
            "xrpld's byte form (64 coefficients of 44 bits, LSB first, each reduced to [0, q)).",
    "register": {
        "file": reg_rel, "blob": blob(reg_rel), "sha256": sha(os.path.join(le, reg_rel)),
        "what": "pk_ = A^T sks_ + ske_ with sks_ and ske_ binary",
        "s_bits": "".join(str(b) for b in s),
        "e_bits": "".join(str(b) for b in e),
        "public_key": pack([modq(v) for v in pk]).hex().upper(),
    },
    "convert": {
        "file": conv_rel, "blob": blob(conv_rel), "sha256": sha(os.path.join(le, conv_rel)),
        "what": "lether_encrypt(B_, CONV_N, r_, eu_, y_, amount_bits_) = (c_, ct_), "
                "as xrpld/selftest-encrypt.c checks",
        "parts": nparts,
        "keys": pack([modq(v) for v in B]).hex().upper(),
        "r": r, "eu": eu, "y": y, "message": msg,
        "c": pack([modq(v) for v in c]).hex().upper(),
        "v": pack([modq(v) for v in ct]).hex().upper(),
    },
    "a_sha256_le_int64": hashlib.sha256(a_le).hexdigest(),
    "pp_file": pp_rel, "pp_blob": blob(pp_rel), "pp_sha256": sha(os.path.join(le, pp_rel)),
}
json.dump(golden, open(os.path.join(out, "lether_demo_q43.json"), "w"), indent=1)
print("wrote", os.path.join(out, "pp.rs"), os.path.join(out, "lether_demo_q43.json"))
