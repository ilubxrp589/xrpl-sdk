/*
 * Falcon-512 key functions that PQClean's API (api.h) does not offer: a key
 * pair from a seed, and the public key of a secret key.
 *
 * A port of include/xrpl/protocol/detail/falcon.h of XRPLF/rippled, branch
 * xrplf/falcon @f8b9b53bea (the same blob in xrplf/alphanet-uov-falcon
 * @8b755aec22 and in the alphanet build 3d9b1abff8). Changes: the functions
 * carry a halcyon_ prefix, so that they cannot clash with xrpld's own copies
 * in one program.
 *
 * Copyright (c) 2011, Arthur Britto, David Schwartz, Jed McCaleb, Vinnie
 * Falco, Bob Way, Eric Lombrozo, Nikolaos D. Bougalis, Howard Hinnant.
 * Copyright (c) 2012-present, the XRP Ledger developers.
 *
 * Permission to use, copy, modify, and distribute this software for any
 * purpose with or without fee is hereby granted, provided that the above
 * copyright notice and this permission notice appear in all copies.
 *
 * THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
 * WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
 * MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
 * ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
 * WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
 * ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
 * OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
 *
 * SPDX-License-Identifier: ISC
 */
#ifndef HALCYON_XRPL_FALCON_KEYS_H
#define HALCYON_XRPL_FALCON_KEYS_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Size in bytes of a Falcon-512 public key: the header byte 0x09 and h. */
#define XRPL_FALCON_PUBLIC_KEY_BYTES 897

/* Size in bytes of a Falcon-512 secret key: the header byte 0x59, f, g and F. */
#define XRPL_FALCON_SECRET_KEY_BYTES 1281

/*
 * Size in bytes of a padded Falcon-512 signature: the header byte 0x39, the
 * 40-byte nonce and the compressed s2 padded with zero bytes.
 */
#define XRPL_FALCON_SIGNATURE_BYTES 666

/*
 * Generate a Falcon-512 key pair from a seed (xrpl_falcon_keypair_from_seed).
 *
 * The keygen seed is the first 48 bytes of SHAKE256 of the seed bytes.
 * Falcon's key generation then runs on it as PQClean's crypto_sign_keypair
 * runs on the 48 bytes it draws from randombytes, so a Falcon library that
 * takes that 48-byte seed gives the same key pair, and the same seed always
 * gives the same key pair.
 *
 * pk receives XRPL_FALCON_PUBLIC_KEY_BYTES bytes, sk
 * XRPL_FALCON_SECRET_KEY_BYTES bytes. Returns 0 on success, -1 if a key does
 * not encode.
 */
int halcyon_xrpl_falcon_keypair_from_seed(uint8_t *pk, uint8_t *sk, const uint8_t *seed,
                                          size_t seedLen);

/*
 * Compute the public key of a Falcon-512 secret key
 * (xrpl_falcon_public_from_secret).
 *
 * The secret key must decode completely, the G that f G - g F = q gives
 * modulo q must have coefficients in [-127, 127], and f must be invertible
 * modulo q, so that h = g / f mod q exists. The equation is not checked over
 * the integers.
 *
 * pk receives XRPL_FALCON_PUBLIC_KEY_BYTES bytes; sk is
 * XRPL_FALCON_SECRET_KEY_BYTES bytes. Returns 0 on success, -1 if sk is not
 * a Falcon-512 secret key.
 */
int halcyon_xrpl_falcon_public_from_secret(uint8_t *pk, const uint8_t *sk);

#ifdef __cplusplus
}
#endif

#endif
