/*
 * The incremental SHAKE256 API that PQClean's Falcon code calls: inner.h maps
 * inner_shake256_init / _inject / _flip / _extract / _ctx_release onto
 * shake256_inc_init / _absorb / _finalize / _squeeze / _ctx_release.
 *
 * These are implemented in Rust (src/lib.rs, on the RustCrypto `shake`
 * crate), as xrpld implements them on OpenSSL's EVP SHAKE256
 * (cmake/deps/falcon_shims/fips202.{h,c} of XRPLF/rippled xrplf/falcon
 * @f8b9b53bea). The output is plain SHAKE256 (FIPS 202) either way.
 *
 * The functions carry a halcyon_xrpl_falcon_ prefix so that they cannot
 * clash with another copy of PQClean's common fips202.c (or xrpld's shim)
 * linked into the same program; the macros below give PQClean the names it
 * expects.
 *
 * A context is one heap object owned by Rust: init allocates it, absorb
 * before finalize, squeeze any number of times after it, release frees it.
 *
 * SPDX-License-Identifier: Apache-2.0
 */
#ifndef HALCYON_XRPL_FALCON_FIPS202_H
#define HALCYON_XRPL_FALCON_FIPS202_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct
{
    void *ctx;
} shake256incctx;

void halcyon_xrpl_falcon_shake256_inc_init(shake256incctx *state);
void halcyon_xrpl_falcon_shake256_inc_absorb(shake256incctx *state, const uint8_t *input,
                                             size_t inlen);
void halcyon_xrpl_falcon_shake256_inc_finalize(shake256incctx *state);
void halcyon_xrpl_falcon_shake256_inc_squeeze(uint8_t *output, size_t outlen,
                                              shake256incctx *state);
void halcyon_xrpl_falcon_shake256_inc_ctx_release(shake256incctx *state);

#ifdef __cplusplus
}
#endif

#define shake256_inc_init halcyon_xrpl_falcon_shake256_inc_init
#define shake256_inc_absorb halcyon_xrpl_falcon_shake256_inc_absorb
#define shake256_inc_finalize halcyon_xrpl_falcon_shake256_inc_finalize
#define shake256_inc_squeeze halcyon_xrpl_falcon_shake256_inc_squeeze
#define shake256_inc_ctx_release halcyon_xrpl_falcon_shake256_inc_ctx_release

#endif
