use crate::common::hash::word::Word;

/// Built at compile time: every method is a `const fn`.
const PACKED: u64 = Word::new().u16(0xbeef).bit(true).get();

#[test]
fn fields_fill_from_the_low_bits_up() {
    assert_eq!(PACKED, 0x1_beef);
    // 0x12 in bits 0..8, 0x3456 in 8..24, 0x789a_bcde in 24..56.
    assert_eq!(
        Word::new().u8(0x12).u16(0x3456).u32(0x789a_bcde).get(),
        0x0078_9abc_de34_5612
    );
    // Lane 0 low: swapping the lanes swaps the halves.
    assert_eq!(Word::new().u32(1).u32(2).get(), 0x0000_0002_0000_0001);
    assert_eq!(Word::new().u32(2).u32(1).get(), 0x0000_0001_0000_0002);
    // Bits 0, 1, 2, 3..11: 1, 0, 1, 0xff.
    assert_eq!(
        Word::new().bit(true).bit(false).bit(true).u8(0xff).get(),
        0b111_1111_1101
    );
    assert_eq!(Word::new().get(), 0);
    // The last field may end at bit 64 and keeps its top bit.
    assert_eq!(
        Word::new().u32(0).u16(0).u8(0).u8(0x80).get(),
        0x8000_0000_0000_0000
    );
    assert_eq!(Word::new().u32(u32::MAX).u32(u32::MAX).get(), u64::MAX);
}

#[test]
fn the_narrow_widths_pack_too() {
    // 0xbab_cdef in bits 0..28, 0b10 in 28..30, then a set bit at 30.
    assert_eq!(
        Word::new().u28(0xbab_cdef).u2(0b10).bit(true).get(),
        0x6bab_cdef
    );
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the value overruns its field")]
fn a_value_wider_than_its_field_panics_in_debug() {
    let _ = Word::new().u2(0b100);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the fields overrun the word")]
fn a_field_past_the_word_panics_in_debug() {
    let _ = Word::new().u32(0).u32(0).bit(false);
}
