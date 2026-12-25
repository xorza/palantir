use crate::common::hash::*;

#[test]
fn pod_slice_matches_write_of_bytes_and_chunks_by_word() {
    #[repr(C)]
    #[derive(Debug, Clone, Copy, bytemuck::NoUninit)]
    struct Pair {
        a: u32,
        b: u32,
    }
    let pairs = [
        Pair {
            a: 0x1234_5678,
            b: 0x9abc_def0,
        },
        Pair { a: 1, b: 2 },
    ];
    let mut bulk = Hasher::new();
    bulk.pod_slice(&pairs);
    let mut bytes = Hasher::new();
    bytes.write(bytemuck::cast_slice(&pairs));
    assert_eq!(bulk.finish(), bytes.finish(), "case: &[Pair]");

    // `FxHasher::write` consumes `usize` chunks, so one 16-byte write differs from two 8-byte
    // writes: bulk and per-element hashing are not interchangeable.
    let mut per_element = Hasher::new();
    for p in &pairs {
        per_element.write(bytemuck::bytes_of(p));
    }
    assert_ne!(
        per_element.finish(),
        bulk.finish(),
        "if these ever coincide the chunking contract changed — \
         re-read pod_slice's docs before relying on either form",
    );
}

#[test]
fn pod_slice_length_is_not_folded_in() {
    // `pod_slice` hashes bytes only, so splits of one byte run collide; callers hashing a
    // variable-length column write the length.
    let a: [u32; 2] = [0x1111_1111, 0x2222_2222];
    let b: [u16; 4] = [0x1111, 0x1111, 0x2222, 0x2222];
    let mut ha = Hasher::new();
    ha.pod_slice(&a);
    let mut hb = Hasher::new();
    hb.pod_slice(&b);
    assert_eq!(
        ha.finish(),
        hb.finish(),
        "same bytes must hash the same regardless of element split",
    );
}

/// Each writer leaves a trace of a leading zero: no write, one zero and two zeros hash apart.
#[test]
fn a_leading_zero_leaves_a_trace() {
    type Write = fn(&mut Hasher);
    let writers: [(&str, Write); 6] = [
        ("u8", |h| h.write_u8(0)),
        ("u16", |h| h.write_u16(0)),
        ("u32", |h| h.write_u32(0)),
        ("u64", |h| h.write_u64(0)),
        ("u128", |h| h.write_u128(0)),
        ("usize", |h| h.write_usize(0)),
    ];
    for (label, write) in writers {
        let hash = |writes: usize| {
            let mut h = Hasher::new();
            for _ in 0..writes {
                write(&mut h);
            }
            h.finish()
        };
        assert_ne!(hash(0), hash(1), "{label}: none against one");
        assert_ne!(hash(1), hash(2), "{label}: one against two");
    }
}

/// Two words that each flip a sign bit hash apart from the two before, whichever lanes flip: the
/// high `f32`, as `y` negated at two points, both, as two points turned half round, and each of
/// four `f16`. A word whose flips come down to its top bit alone adds `2^63` times an odd number,
/// which is `2^63`, and two such cancel.
#[test]
fn two_words_of_flipped_signs_do_not_cancel() {
    type Write = fn(&mut Hasher, u64);
    let writers: [(&str, Write); 4] = [
        ("u64", |h, word| h.write_u64(word)),
        ("u128, low half", |h, word| h.write_u128(u128::from(word))),
        ("u128, high half", |h, word| {
            h.write_u128(u128::from(word) << 64);
        }),
        ("usize", |h, word| h.write_usize(word as usize)),
    ];
    for (label, write) in writers {
        let hash = |words: [u64; 2]| {
            let mut h = Hasher::new();
            for word in words {
                write(&mut h, word);
            }
            h.finish()
        };
        for signs in [1 << 63, (1 << 63) | (1 << 31), 0x8000_8000_8000_8000] {
            assert_ne!(
                hash([1, 2]),
                hash([1 | signs, 2 | signs]),
                "{label}: {signs:#018x}"
            );
        }
    }
}
