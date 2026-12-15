"""One-time extraction of xrpld's lattice test vectors at 5f17c29.

usage: python3 -I extract_x.py <dir with the four .cpp files> <out.json>

Each vector is kept as xrpld has it (base64, as one string), with the file it
came from, that file's git blob at 5f17c29, the size the file's comment
declares, and the sha256 of the base64 text. The split sizes are checked here
and again by the crate's tests.
"""
import base64, hashlib, json, re, sys

src, out = sys.argv[1], sys.argv[2]
X = "5f17c293ab9a84bf7057388e1e1af7321a7593e3"
FILES = {
    "src/tests/libxrpl/protocol/LatticeConfidentialVectors1.cpp": "5efcc3a67337222727abd0ea985999db5037906a",
    "src/tests/libxrpl/protocol/LatticeConfidentialVectors2.cpp": "17484e47338acef9ec0379a25a14199dbe4694e3",
    "src/test/app/ConfidentialTransferLatticeVectors.cpp": "0c1854cdcdbaea583ebceb0a0b0869e5f319e0c4",
}
KEY, CT, POLY = 8800, 10208, 352
LAYOUT = {  # the parts before the proof, in order (LatticeConfidentialVectors.h, ConfidentialTransferLatticeVectors.h)
    "kSendVector": [["sender", KEY], ["destination", KEY], ["issuer", KEY], ["spending", CT], ["send", (28 + 3) * POLY]],
    "kRefreshVector": [["holder", KEY], ["issuer", KEY], ["balance", CT], ["refresh", (28 + 2) * POLY]],
    "kConvertBackVector": [["holder", KEY], ["spending", CT], ["amount_u32_le", 4]],
    "kClawbackVector": [["issuer", KEY], ["mirror", CT], ["message_poly", POLY]],
    "kRegisterVector": [["key", KEY]],
    "kRegisterSmallKeyErrorVector": [["key", KEY]],
    "kRegisterLargeKeyErrorVector": [["key", KEY]],
    "kIssuerSmallKeyErrorVector": [["context", 32], ["key", KEY]],
    "kIssuerLargeKeyErrorVector": [["context", 32], ["key", KEY]],
    "kHolderSmallKeyErrorVector": [["context", 32], ["key", KEY]],
    "kHolderLargeKeyErrorVector": [["context", 32], ["key", KEY]],
}
vectors = []
for path, blob in FILES.items():
    text = open(src + "/" + path.replace("/", "_")).read()
    for m in re.finditer(r"// (\d+) bytes\nstd::string_view const (k\w+) =\n((?:\s*\"[^\"]*\"\n?)+);", text):
        declared, name, body = int(m.group(1)), m.group(2), m.group(3)
        b64 = "".join(re.findall(r"\"([^\"]*)\"", body))
        raw = base64.b64decode(b64, validate=True)
        parts = LAYOUT[name]
        head = sum(size for _, size in parts)
        vectors.append({
            "name": name, "file": path, "file_blob": blob, "declared_bytes": declared,
            "decoded_bytes": len(raw), "parts": parts, "proof_bytes": len(raw) - head,
            "base64_sha256": hashlib.sha256(b64.encode()).hexdigest(), "base64": b64,
        })
        print(name, declared, len(raw), "proof", len(raw) - head, "MATCH" if declared == len(raw) else "MISMATCH")
assert len(vectors) == 11, len(vectors)
json.dump({
    "source": "XRPLF xrpld " + X + " (AlphaNet's build 3.5.0-alphanet.3+5f17c29)",
    "license": "the xrpld repository's licence (ISC); the vectors were written by XRPLF/lether's xrpld/gen-vectors.py (MIT)",
    "context": "every proof of the protocol vectors is bound to the context bytes 0xC2 ^ i (i = 0..31); "
               "the ConfidentialTransferLattice suite's vectors carry their own context first",
    "vectors": vectors,
}, open(out, "w"), indent=1)
print("wrote", out, len(vectors))
