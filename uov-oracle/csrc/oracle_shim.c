// SPDX-License-Identifier: Apache-2.0
// The test oracle's entry points into pqov fac2ec1 (OV-Ip, pkc, reference
// code): plain names for pqov's namespaced functions, and a randombytes()
// that hands ov_sign the salt the test chose, so a signature is reproducible.
// Compiled with the same definitions as the pqov sources (_OV256_119_45,
// _OV_PKC), which ov.h and utils_randombytes.h turn into the namespaced names
// (pqov_uov_Ip_pkc_ref_...). Not thread safe: the Rust side holds a lock.

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#include "params.h"
#include "ov_keypair.h"
#include "ov.h"
#include "utils_randombytes.h"

static unsigned char oracle_random[64];
static size_t oracle_random_len = 0;

// pqov's randombytes(): ov_sign draws exactly one 16-byte salt from it, and
// key generation from a seed never calls it. Any other request is a bug in
// the test, so it aborts.
void randombytes(unsigned char *x, unsigned long long xlen) {
    if (xlen != oracle_random_len) {
        __builtin_trap();
    }
    memcpy(x, oracle_random, (size_t)xlen);
    oracle_random_len = 0;
}

int oracle_cpk_bytes(void) { return (int)sizeof(cpk_t); }
int oracle_sk_bytes(void) { return (int)sizeof(sk_t); }
int oracle_pk_bytes(void) { return (int)sizeof(pk_t); }
int oracle_signature_bytes(void) { return OV_SIGNATUREBYTES; }

int oracle_keypair(uint8_t *cpk, uint8_t *sk, const uint8_t *seed) {
    return generate_keypair_pkc((cpk_t *)cpk, (sk_t *)sk, seed);
}

int oracle_expand_sk(uint8_t *sk, const uint8_t *seed) {
    return expand_sk((sk_t *)sk, seed);
}

int oracle_expand_pk(uint8_t *pk, const uint8_t *cpk) {
    return expand_pk((pk_t *)pk, (const cpk_t *)cpk);
}

int oracle_sign(uint8_t *signature, const uint8_t *sk, const uint8_t *message, size_t mlen,
                const uint8_t *salt) {
    memcpy(oracle_random, salt, _SALT_BYTE);
    oracle_random_len = _SALT_BYTE;
    int r = ov_sign(signature, (const sk_t *)sk, message, mlen);
    oracle_random_len = 0;
    return r;
}

int oracle_verify(const uint8_t *message, size_t mlen, const uint8_t *signature,
                  const uint8_t *cpk) {
    return ov_expand_and_verify(message, mlen, signature, (const cpk_t *)cpk);
}
