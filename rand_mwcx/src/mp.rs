// Copyright 2026 Developers of the Rand project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

//! Minimal modular arithmetic on multiple-precision natural numbers, used by
//! the jump functions.
//!
//! Numbers are little-endian arrays of `N` `u64` words. Multiplication
//! modulo *m* uses Montgomery's method: it computes *a* · *b* / *R* mod *m*,
//! where *R* = 2^(64 · `N`), and a number is in Montgomery form when it is
//! multiplied by *R* modulo *m*. The modulus *m* must be odd, and
//! *R* / 2 < *m* < *R*. This code was inspired by the CUDA implementation of
//! these generators in NVIDIA's CCCL, for which Rory Mitchell suggested the
//! method.

/// Return whether `a` ≥ `b`.
fn ge<const N: usize>(a: &[u64; N], b: &[u64; N]) -> bool {
    a.iter().rev().ge(b.iter().rev())
}

/// Return bit `i` of the little-endian integer held in `x`.
fn bit(x: &[u64], i: usize) -> bool {
    (x[i / 64] >> (i % 64)) & 1 != 0
}

/// Return the number of bits of the little-endian integer held in `x` (zero
/// for zero).
fn bit_len(x: &[u64]) -> usize {
    x.iter()
        .rposition(|&w| w != 0)
        .map_or(0, |i| 64 * (i + 1) - x[i].leading_zeros() as usize)
}

/// Return whether 0 < `s` < `m`, that is, whether `s` is a valid state of an
/// MWC generator with modulus `m`.
pub(crate) fn is_valid<const N: usize>(s: &[u64; N], m: &[u64; N]) -> bool {
    s.iter().any(|&w| w != 0) && !ge(s, m)
}

/// Return `a` · `b` / *R* mod `m` (Montgomery multiplication), assuming
/// `b < m`.
pub(crate) fn mont_mul<const N: usize>(a: &[u64; N], b: &[u64; N], m: &[u64; N]) -> [u64; N] {
    debug_assert!(m[0] & 1 == 1 && m[N - 1] >> 63 == 1 && !ge(b, m));
    // −m⁻¹ mod 2⁶⁴ by Newton's method: m[0] is its own inverse modulo 8,
    // and each iteration doubles the number of correct bits.
    let mut inv = m[0];
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u64.wrapping_sub(m[0].wrapping_mul(inv)));
    }
    let minv = inv.wrapping_neg();

    // The value of t, which has one more word, is always smaller than 2m.
    let mut t = [0u64; N];
    let mut top = 0u64;
    for &ai in a {
        // t = (t + ai · b + u · m) / 2⁶⁴, where u makes the division exact
        let u = t[0].wrapping_add(ai.wrapping_mul(b[0])).wrapping_mul(minv);
        let (mut cb, mut cm) = (0u128, 0u128);
        for j in 0..N {
            cb += t[j] as u128 + ai as u128 * b[j] as u128;
            cm += (cb as u64) as u128 + u as u128 * m[j] as u128;
            if j != 0 {
                t[j - 1] = cm as u64;
            }
            cb >>= 64;
            cm >>= 64;
        }
        let s = cb + cm + top as u128;
        t[N - 1] = s as u64;
        top = (s >> 64) as u64;
    }

    // One subtraction suffices; if t does not fit N words, the subtraction
    // wraps around to the correct result.
    if top != 0 || ge(&t, m) {
        let mut borrow = false;
        for (t, &m) in t.iter_mut().zip(m) {
            let (d, b0) = t.overflowing_sub(m);
            let (d, b1) = d.overflowing_sub(borrow as u64);
            *t = d;
            borrow = b0 | b1;
        }
    }
    t
}

/// Return `base`ⁿ, where `base < m` and the result are in Montgomery form,
/// and *n* is the little-endian integer held in `exp`.
pub(crate) fn mont_pow<const N: usize>(base: &[u64; N], exp: &[u64], m: &[u64; N]) -> [u64; N] {
    debug_assert!(!ge(base, m));
    // One in Montgomery form is R mod m = R − m (there is no carry, as m is
    // odd)
    let mut r = m.map(|w| !w);
    r[0] += 1;
    let mut b = *base;
    // Right-to-left square-and-multiply
    let bits = bit_len(exp);
    for i in 0..bits {
        if bit(exp, i) {
            r = mont_mul(&r, &b, m);
        }
        if i + 1 < bits {
            b = mont_mul(&b, &b, m);
        }
    }
    r
}

/// Return `base`^(`c` · 2^`e`), where `base < m` and the result are in
/// Montgomery form.
pub(crate) fn mont_pow_ce<const N: usize>(
    base: &[u64; N],
    c: u64,
    e: u32,
    m: &[u64; N],
) -> [u64; N] {
    debug_assert!(!ge(base, m));
    let mut r = mont_pow(base, &[c], m);
    for _ in 0..e {
        r = mont_mul(&r, &r, m);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    // The prime m = 2¹²⁸ − 159, which spans two words; R mod m = 159.
    const M: [u64; 2] = [u64::MAX - 158, u64::MAX];
    const M128: u128 = u128::MAX - 158;
    const ONE: [u64; 2] = [159, 0];

    fn words(x: u128) -> [u64; 2] {
        [x as u64, (x >> 64) as u64]
    }

    // (a · b) mod m computed by Russian-peasant multiplication on u128; the
    // sums are reduced without overflowing.
    fn mul_mod(a: u128, b: u128) -> u128 {
        let add = |x: u128, y: u128| {
            if x >= M128 - y { x - (M128 - y) } else { x + y }
        };
        let (mut r, mut t, mut k) = (0, a % M128, b);
        while k != 0 {
            if k & 1 != 0 {
                r = add(r, t);
            }
            t = add(t, t);
            k >>= 1;
        }
        r
    }

    // The Montgomery form of a.
    fn mont(a: u128) -> [u64; 2] {
        words(mul_mod(a, 159))
    }

    #[test]
    fn mont_mul_matches_u128() {
        for &(a, b) in &[
            (0u128, 5u128),
            (1, 1),
            (1, M128 - 1),
            (M128 - 1, M128 - 1),
            (M128 - 1, 1 << 127),
            (
                0x0123456789abcdef_fedcba9876543210,
                0x0f1e2d3c4b5a6978_8796a5b4c3d2e1f0,
            ),
            (u128::MAX / 3, u128::MAX / 5),
        ] {
            let p = mul_mod(a, b);
            // One factor in Montgomery form gives the product
            assert_eq!(mont_mul(&mont(a), &words(b), &M), words(p));
            assert_eq!(mont_mul(&words(a), &mont(b), &M), words(p));
            // Both factors in Montgomery form give the product in Montgomery form
            assert_eq!(mont_mul(&mont(a), &mont(b), &M), mont(p));
        }
    }

    #[test]
    fn mont_mul_unreduced_factor() {
        // The first factor need not be smaller than m: R − 1 = 158 mod m.
        assert_eq!(mont_mul(&[u64::MAX; 2], &ONE, &M), [158, 0]);
    }

    #[test]
    #[cfg_attr(miri, ignore)] // Miri is too slow
    fn mont_pow_fermat() {
        // a^(m − 1) = 1 mod m for the prime m.
        let exp = [M[0] - 1, M[1]];
        assert_eq!(mont_pow(&mont(3), &exp, &M), ONE);
        assert_eq!(mont_pow(&mont(2), &[0], &M), ONE);
        // 2¹²⁷ and 2¹²⁸ = 159 mod m.
        assert_eq!(mont_pow_ce(&mont(2), 127, 0, &M), mont(1 << 127));
        assert_eq!(mont_pow_ce(&mont(2), 1, 7, &M), mont(159));
        // 3^(5 · 2⁷) = 3⁶⁴⁰
        assert_eq!(
            mont_pow_ce(&mont(3), 5, 7, &M),
            mont_pow(&mont(3), &[640], &M)
        );
    }
}
