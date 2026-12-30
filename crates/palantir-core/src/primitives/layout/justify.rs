//! How a stack distributes the space its children did not use.

/// Main-axis distribution of leftover space, as CSS `justify-content`; a `Sizing::fill` child along the main axis consumes the leftover first.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Justify {
    /// Pack to the start. Default.
    #[default]
    Start,
    /// Pack to the center.
    Center,
    /// Pack to the end.
    End,
    /// Equal gaps between siblings; with fewer than 2 visible children, `Start`.
    SpaceBetween,
    /// Equal padding around each child: half at each edge, full between siblings.
    SpaceAround,
}

impl Justify {
    /// Each at the place of its discriminant.
    pub(crate) const ALL: [Self; 5] = [
        Self::Start,
        Self::Center,
        Self::End,
        Self::SpaceBetween,
        Self::SpaceAround,
    ];
}

const _: () = {
    let mut at = 0;
    while at < Justify::ALL.len() {
        assert!(Justify::ALL[at] as usize == at);
        at += 1;
    }
};
