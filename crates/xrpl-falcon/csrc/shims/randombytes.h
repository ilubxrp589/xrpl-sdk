/*
 * PQClean's Falcon code draws its random bytes from randombytes()
 * (pqclean.c): 48 bytes for a key generation seed (crypto_sign_keypair), and,
 * for each signature, a 40-byte nonce and then a 48-byte sampler seed
 * (do_sign). It ignores the return value.
 *
 * Here randombytes is a Rust function (src/lib.rs) that hands out, in order,
 * the bytes the Rust caller injected for the call in progress: fresh bytes
 * from the operating system for an ordinary signature, given bytes for a test
 * vector. xrpld's shim (cmake/deps/falcon_shims/randombytes.h of XRPLF/rippled
 * xrplf/falcon @f8b9b53bea) maps it to xrpl_falcon_randombytes, which fills
 * from xrpld's cryptoPrng(); the prefix here keeps the two apart in one
 * program.
 *
 * SPDX-License-Identifier: Apache-2.0
 */
#ifndef HALCYON_XRPL_FALCON_RANDOMBYTES_H
#define HALCYON_XRPL_FALCON_RANDOMBYTES_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void halcyon_xrpl_falcon_randombytes(uint8_t *output, size_t n);

#ifdef __cplusplus
}
#endif

#define randombytes halcyon_xrpl_falcon_randombytes

#endif
