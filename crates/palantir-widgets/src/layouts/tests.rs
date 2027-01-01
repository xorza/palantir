use crate::domain;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::stack::Stack;
use crate::layouts::wrap_stack::WrapStack;
use crate::tests_kit::panics;

/// The gaps of the layouts are lengths, of any size.
#[test]
fn a_gap_is_a_length() {
    let gaps: [fn(f32); 5] = [
        |gap| _ = Stack::row().gap(gap),
        |gap| _ = WrapStack::row().gap(gap),
        |gap| _ = WrapStack::row().line_gap(gap),
        |gap| _ = GridLayout::new().gap(gap),
        |gap| _ = GridLayout::new().line_gap(gap),
    ];
    for set in gaps {
        set(0.0);
        set(1e6);
        for gap in [-1.0, f32::NAN, f32::INFINITY] {
            panics::assert_with(domain::LENGTH_RULE, || set(gap));
        }
    }
}
