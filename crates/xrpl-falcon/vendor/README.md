# Vendored: PQClean Falcon-512, padded signatures, "clean" code

`pqclean_falcon-padded-512_clean/` is copied unchanged from liboqs:

| | |
|---|---|
| Repository | <https://github.com/open-quantum-safe/liboqs> |
| Tag | `0.16.0` |
| Commit | `5a1a854b0dc9f2141bdc771c555ee60c37950183` |
| Directory | `src/sig/falcon/pqclean_falcon-padded-512_clean/` |
| Last change to the directory | `7e5dbaf2e8` (2024-03-06, liboqs #1710 "Support Falcon PADDED format") |
| Upstream | PQClean `1eacfdafc1`, Falcon spec-version 20211101 (`docs/algorithms/sig/falcon.yml`) |
| Licence | MIT, "Copyright (c) 2017-2019 Falcon Project", by Thomas Pornin (`LICENSE` here, kept as it is, with the Falcon team's patent statement) |

This is the commit and directory XRPLF's `xrpld` compiles for its `falcon`
key type: `cmake/deps/liboqs.cmake:3-17, 32-44` of XRPLF/rippled
`xrplf/falcon` @`f8b9b53bea`, identical in `xrplf/alphanet-uov-falcon`
@`8b755aec22` and in the AlphaNet build `3d9b1abff8`. Like `xrpld`, this
crate builds the nine `.c` files below and nothing else of liboqs: not
liboqs's `pqclean_shims` or `oqsconfig.h`, not the AVX2 or AArch64 sets
(which use the hardware's floating point). `fips202.h` and `randombytes.h`
come from `../csrc/shims` instead.

## Files

`SHA256SUMS` lists the SHA-256 of each file (`sha256sum -c SHA256SUMS` in
this directory); `tests/vendored.rs` checks the same values on every test
run. The git blob IDs are those of the liboqs tree at the commit above.

| File | Git blob | SHA-256 | Built |
|---|---|---|---|
| `api.h` | `47c131469ca83144605762b2e6cc435ec8f618de` | `65369cf11a9fe625ac6a62c84cb33a8852f888b353af7d59286cb067a76fba1b` | header |
| `codec.c` | `2105122ec60394b82b30343f73c693bbe8dd1343` | `8c3c3aa53b00baa8a745f34f89bca5068d2fcdb650bb74e84621f850f5869765` | yes |
| `common.c` | `74e88e9039983b138f8e3a56a8e4ce6f77a32cf1` | `33cabbc6a9bf9f6d6317d2a18eae33e78a301150e05eae057a14638c3e2e9e9d` | yes |
| `fft.c` | `011fbe11d1bddfb2f645ef9448fed5654421f1ff` | `fb101df89f537ede4a66e4c14b37961024a522ca0c5180b2c222ab61ffb602ac` | yes |
| `fpr.c` | `82ff1df4623b9aaeb0a47c4f0c294ca5be34b18e` | `7e3d9cccd9c579d844fd32fcb84fdfbdb3d7c78fa6ecb64be095d7fddff04031` | yes |
| `fpr.h` | `beab1ab66c9372e9a8d60817aa12e372e4eff449` | `6d4ffddd5036b74a2f724f90a31a86a43c607916f39bb650f64090e013e2864f` | header |
| `inner.h` | `361f062638d73d56ffa152c44fa8e5d2fca70de1` | `8023d7f0d63d655e084d0ccba956ea738ef00176ffa06f999cd478ffbb33bbb3` | header |
| `keygen.c` | `f556877cca0b6208fa528ad82c5071a5fe948609` | `e9e4763247b99167a4b5be785702a9bc7e9319083772ea361ca76a1e5a4af47c` | yes |
| `LICENSE` | `18592ab7151db7e83c53f798dad5fd790321b3d4` | `22da67750d11d64e523e0f8eff2327ffc74784a0987c0e54588859fccd68e6b9` | |
| `pqclean.c` | `7edf6a87452296160b2f5344451935eb5727e386` | `1e5d690e95379d7b3091fad3eab154987160a2c5f06203db877fce761969edea` | yes |
| `rng.c` | `ccce5e886c5603a777d5950c957c06873de9601f` | `36aadfb0381fbfedf0dbea364678b1634133e2062a6309b085d0bb54964a0bf9` | yes |
| `sign.c` | `5e37a4613b2cfdfb8c5219538a9cba48729085ce` | `9e6c8805733482f0b77dda1d5cd103cc916cabf93ffa144aba90345befc0ba3e` | yes |
| `vrfy.c` | `5bcc2b52b59591d5b17a246863ca8e94c5258c78` | `d5f0383f62babf0c6f5db0967f608711cdef9984c2d869f6744eed71e7e2535f` | yes |

## How it was fetched

```sh
git init liboqs && cd liboqs
git remote add origin https://github.com/open-quantum-safe/liboqs.git
git config core.sparseCheckout true
echo 'src/sig/falcon/pqclean_falcon-padded-512_clean/' > .git/info/sparse-checkout
git fetch --depth 1 --filter=blob:none origin 5a1a854b0dc9f2141bdc771c555ee60c37950183
git checkout FETCH_HEAD
git hash-object src/sig/falcon/pqclean_falcon-padded-512_clean/*   # the blob IDs above
```

## To move the pin

Moving the pin is a supply-chain decision, as it is for `xrpld`
(`liboqs.cmake:3-6`). Fetch the new commit as above, replace the directory
as a whole, regenerate `SHA256SUMS`, update the table here and the hashes in
`tests/vendored.rs`, and run every test: the known-answer test
(`tests/kat.rs`, which checks liboqs's own pinned hash) and `xrpld`'s seeded
vector must still pass, or the bytes changed.
