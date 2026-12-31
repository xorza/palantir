//! The hash of a text while the app compiles. A trait's methods do not run there, so this is
//! `rustc-hash`'s own arithmetic over again, for each pointer width it has. A test holds the two
//! equal, so a version of the crate that hashes otherwise fails it.

use crate::common::hash::SEED;

/// What [`Hasher`](crate::common::hash::Hasher) finishes with once `text` is hashed into it.
pub(crate) const fn finish(text: &str) -> u64 {
    // `str` writes its bytes, then one byte no text holds.
    let state = add_word(SEED, bytes(text.as_bytes()));
    let state = add(state, 0xff);
    #[cfg(target_pointer_width = "64")]
    let state = state.rotate_left(26);
    #[cfg(not(target_pointer_width = "64"))]
    let state = state.rotate_left(15) ^ state;
    state as u64
}

const fn add(state: usize, word: usize) -> usize {
    #[cfg(target_pointer_width = "64")]
    const K: usize = 0xf135_7aea_2e62_a9c5;
    #[cfg(not(target_pointer_width = "64"))]
    const K: usize = 0x93d7_65dd;
    state.wrapping_add(word).wrapping_mul(K)
}

const fn add_word(state: usize, word: u64) -> usize {
    let state = add(state, word as usize);
    #[cfg(not(target_pointer_width = "64"))]
    let state = add(state, (word >> 32) as usize);
    state
}

const fn bytes(all: &[u8]) -> u64 {
    let (mut a, mut b) = (0x243f_6a88_85a3_08d3, 0x1319_8a2e_0370_7344);
    if let (Some(first), Some(last)) = (all.first_chunk::<8>(), all.last_chunk::<8>()) {
        let mut rest = all;
        // A last block of 16 bytes is the tail's alone.
        while rest.len() > 16
            && let Some((low, after)) = rest.split_first_chunk()
            && let Some((high, after)) = after.split_first_chunk()
        {
            let mixed = mix(
                a ^ u64::from_le_bytes(*low),
                0xa409_3822_299f_31d0 ^ u64::from_le_bytes(*high),
            );
            (a, b) = (b, mixed);
            rest = after;
        }
        let first = match all.last_chunk::<16>() {
            Some(tail) => tail.first_chunk().expect("8 of 16 bytes"),
            None => first,
        };
        a ^= u64::from_le_bytes(*first);
        b ^= u64::from_le_bytes(*last);
    } else if let (Some(first), Some(last)) = (all.first_chunk::<4>(), all.last_chunk::<4>()) {
        a ^= u32::from_le_bytes(*first) as u64;
        b ^= u32::from_le_bytes(*last) as u64;
    } else if let (Some(&first), Some(&last)) = (all.first(), all.last()) {
        a ^= first as u64;
        b ^= ((last as u64) << 8) | all[all.len() / 2] as u64;
    }
    mix(a, b) ^ all.len() as u64
}

const fn mix(x: u64, y: u64) -> u64 {
    const WIDE_MUL: bool = cfg!(any(
        all(
            target_pointer_width = "64",
            not(any(target_arch = "sparc64", target_arch = "wasm64")),
        ),
        target_arch = "aarch64",
        target_arch = "x86_64",
        all(target_family = "wasm", target_feature = "wide-arithmetic"),
    ));
    if WIDE_MUL {
        let full = (x as u128).wrapping_mul(y as u128);
        full as u64 ^ (full >> 64) as u64
    } else {
        let low_high = (x as u32 as u64).wrapping_mul(y >> 32);
        let high_low = (x >> 32).wrapping_mul(y as u32 as u64);
        low_high ^ high_low.rotate_right(32)
    }
}
