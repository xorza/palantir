use crate::common::content_hash::ContentHash;
use crate::common::hash;
use crate::primitives::identity::widget_id::WidgetId;
use std::collections;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU64;
use std::panic;

#[track_caller]
fn id_and_location() -> (WidgetId, &'static panic::Location<'static>) {
    (WidgetId::auto(), panic::Location::caller())
}

#[test]
fn auto_hashes_its_location() {
    let (id, l) = id_and_location();
    let mut hasher = hash::Hasher::new();
    hasher.write(l.file().as_bytes());
    hasher.write_u64(u64::from(l.line()) | (u64::from(l.column()) << 32));
    // `finalize` goes through the function under test, so this cross-checks only the hashing half.
    assert_eq!(id, WidgetId::finalize(hasher.finish()));
    assert_eq!(WidgetId::from_location(l), id);

    let repeated: Vec<WidgetId> = (0..2).map(|_| id_and_location().0).collect();
    assert_eq!(repeated[0], repeated[1]);
    assert_ne!(repeated[0], id);
}

/// A name's id is the hash of its text, for a text of each length: past 16 bytes the hash takes
/// blocks, so 200 bytes see each length of a tail, after an odd count of blocks and an even one.
#[test]
fn a_name_is_the_hash_of_its_text() {
    const FIXED: WidgetId = WidgetId::named("first_light::process::view");
    assert_eq!(FIXED, WidgetId::from_hash("first_light::process::view"));
    let text: String = ('!'..='~').cycle().take(200).collect();
    for len in 0..=text.len() {
        let name = &text[..len];
        assert_eq!(WidgetId::named(name), WidgetId::from_hash(name), "{len}");
    }
    for name in ["é", "名前", "a longer name, with an é past the first block"] {
        assert_eq!(WidgetId::named(name), WidgetId::from_hash(name), "{name}");
    }
}

/// `as_hash` carries the id's exact bits, so an order by it is the order of the bits, and `Hash` feeds
/// a hasher the word that `write_u64` feeds it, which a tree hash and a child id both read.
#[test]
fn as_hash_carries_the_bits_of_the_id() {
    assert_eq!(WidgetId::of_bits(7).as_hash(), ContentHash::from_u64(7));
    assert!(WidgetId::of_bits(1).as_hash() < WidgetId::of_bits(2).as_hash());
    assert!(WidgetId::of_bits(2).as_hash() < WidgetId::VIEWPORT.as_hash());
    assert_eq!(WidgetId::VIEWPORT.as_hash().as_u64(), u64::MAX);

    let mut fed = hash::Hasher::new();
    WidgetId::of_bits(7).hash(&mut fed);
    let mut written = hash::Hasher::new();
    written.write_u64(7);
    assert_eq!(fed.finish(), written.finish());
}

/// A key that starts with a zero, as an enum's first variant hashes, is not the key without it.
#[test]
fn a_leading_zero_in_a_key_names_another_id() {
    assert_ne!(WidgetId::from_hash((0u32, 5u32)), WidgetId::from_hash(5u32));
    assert_ne!(WidgetId::from_hash((0u32, 0u32)), WidgetId::from_hash(0u32));
    assert_ne!(WidgetId::from_hash(0u32), WidgetId::from_hash(()));
}

/// Ids from sequential inputs must spread across the low bits, each
/// `WidgetIdMap`'s bucket index. Asserted statistically: `n` ids into `n`
/// buckets occupy about `n(1 - 1/e)` ≈ 2589 of 4096, while the pre-finalizer
/// mixes scored 1192-2143, so 2400 separates them. All four derivation shapes
/// are covered; `from_hash(i).with("label")` was the worst.
#[test]
fn finalize_avalanches_sequential_ids() {
    const N: usize = 4096;
    const MASK: u64 = N as u64 - 1;
    const FLOOR: usize = 2400;

    let parent = WidgetId::from_hash("row-parent");
    let cases: [(&str, Vec<WidgetId>); 4] = [
        ("from_hash(i)", (0..N).map(WidgetId::from_hash).collect()),
        ("parent.with(i)", (0..N).map(|i| parent.with(i)).collect()),
        (
            "from_hash(i).with(part)",
            (0..N)
                .map(|i| WidgetId::from_hash(i).with("label"))
                .collect(),
        ),
        (
            "parent.with(i).with(part)",
            (0..N).map(|i| parent.with(i).with(0)).collect(),
        ),
    ];
    for (label, ids) in cases {
        let buckets: collections::HashSet<u64> = ids.iter().map(|id| id.0.get() & MASK).collect();
        assert!(
            buckets.len() >= FLOOR,
            "{label}: {N} ids landed in {} of {N} low-bit buckets, under \
                 the {FLOOR} floor — sequential ids have regained a constant \
                 stride in the bits hashbrown buckets on, and every \
                 WidgetIdMap is now clustering",
            buckets.len(),
        );
    }
}

/// `finalize` must be a bijection, or two inputs fold into one `WidgetId`.
/// Checked by a large sweep with no duplicate, and by inverting the mix
/// (xor-shifts and odd multiplies) to round-trip.
#[test]
fn finalize_is_a_bijection_that_avoids_zero() {
    // Inverts splitmix64's finalizer: odd multiplies by modular inverse, `x ^= x >> s` by re-folding.
    fn unxorshift(y: u64, shift: u32) -> u64 {
        let mut x = y;
        for _ in 0..=(64 / shift) {
            x = y ^ (x >> shift);
        }
        x
    }
    const INVERSE_A: u64 = 0x96de_1b17_3f11_9089; // inverse of 0xbf58476d1ce4e5b9
    const INVERSE_B: u64 = 0x3196_42b2_d24d_8ec3; // inverse of 0x94d049bb133111eb
    assert_eq!(0xbf58_476d_1ce4_e5b9u64.wrapping_mul(INVERSE_A), 1);
    assert_eq!(0x94d0_49bb_1331_11ebu64.wrapping_mul(INVERSE_B), 1);

    let raws: collections::HashSet<u64> = (0..200_000u64)
        .flat_map(|i| [i, i << 32, i.wrapping_mul(0x9e37_79b9_7f4a_7c15)])
        .collect();
    let mut images = collections::HashSet::with_capacity(raws.len());
    #[expect(clippy::iter_over_hash_type, reason = "each id is checked alone")]
    for &raw in &raws {
        let id = WidgetId::finalize(raw);
        if raw != 0 {
            // The round-trip proves no folding; `raw == 0` is displaced by the zero-guard and has no preimage.
            let mut x = unxorshift(id.0.get(), 31);
            x = x.wrapping_mul(INVERSE_B);
            x = unxorshift(x, 27);
            x = x.wrapping_mul(INVERSE_A);
            assert_eq!(unxorshift(x, 30), raw, "finalize is not invertible");
        }
        images.insert(id.0);
    }
    assert_eq!(
        images.len(),
        raws.len(),
        "finalize folded two distinct ids together",
    );
    // Zero is displaced to 1 since `u64::MAX` is `WidgetId::VIEWPORT`: the only
    // place injectivity is given up, a 1-in-2^64 collision.
    assert_eq!(WidgetId::finalize(0), WidgetId(NonZeroU64::MIN));
}
