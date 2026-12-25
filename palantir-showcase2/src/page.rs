//! [`Page`]: the name of a page.

/// A page of the tour, in the rail's order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Page {
    Sizing,
    Containers,
    Text,
    Scroll,
    Clip,
    Buttons,
    Choices,
    Values,
    TextField,
    Color,
    Overlays,
    Tabs,
    Dock,
    Shapes,
    Strokes,
    Gradients,
    Shadows,
    Images,
    Icons,
    Materials,
    Shaders,
    GpuView,
    Controls,
    CustomWidget,
    FocusRing,
    Motion,
    Windows,
}

impl Page {
    pub const ALL: [Self; 27] = [
        Self::Sizing,
        Self::Containers,
        Self::Text,
        Self::Scroll,
        Self::Clip,
        Self::Buttons,
        Self::Choices,
        Self::Values,
        Self::TextField,
        Self::Color,
        Self::Overlays,
        Self::Tabs,
        Self::Dock,
        Self::Shapes,
        Self::Strokes,
        Self::Gradients,
        Self::Shadows,
        Self::Images,
        Self::Icons,
        Self::Materials,
        Self::Shaders,
        Self::GpuView,
        Self::Controls,
        Self::CustomWidget,
        Self::FocusRing,
        Self::Motion,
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
