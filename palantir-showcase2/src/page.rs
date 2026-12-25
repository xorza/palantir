//! [`Page`]: the name of a page.

/// A page of the tour, in the rail's order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Page {
    Controls,
    Colors,
    Tabs,
    Dock,
    CustomWidget,
    Overlays,
    TextInput,
    FocusRing,
    Sizing,
    Containers,
    Text,
    Clip,
    Scroll,
    Shapes,
    Strokes,
    Gradients,
    Shadows,
    Materials,
    Effects,
    Icons,
    Images,
    Motion,
    GpuView,
    Windows,
}

impl Page {
    pub const ALL: [Self; 24] = [
        Self::Controls,
        Self::Colors,
        Self::Tabs,
        Self::Dock,
        Self::CustomWidget,
        Self::Overlays,
        Self::TextInput,
        Self::FocusRing,
        Self::Sizing,
        Self::Containers,
        Self::Text,
        Self::Clip,
        Self::Scroll,
        Self::Shapes,
        Self::Strokes,
        Self::Gradients,
        Self::Shadows,
        Self::Materials,
        Self::Effects,
        Self::Icons,
        Self::Images,
        Self::Motion,
        Self::GpuView,
        Self::Windows,
    ];
}

/// `ALL` holds each page once, in its order.
const _: () = {
    let mut idx = 0;
    while idx < Page::ALL.len() {
        assert!(Page::ALL[idx] as usize == idx);
        idx += 1;
    }
    assert!(Page::ALL.len() == Page::Windows as usize + 1);
};
