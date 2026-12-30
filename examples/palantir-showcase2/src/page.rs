//! [`Page`]: the name of a page.

/// A page of the tour, in the rail's order.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Page {
    Home,
    Settings,
    Develop,
    Telemetry,
    Patchbay,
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
    Motion,
    Drag,
    Focus,
    Windows,
    Background,
    CustomWidget,
    CustomPanel,
    Gallery,
    Theme,
    Frames,
    Testing,
    Checks,
}

impl Page {
    pub const ALL: [Self; 39] = [
        Self::Home,
        Self::Settings,
        Self::Develop,
        Self::Telemetry,
        Self::Patchbay,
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
        Self::Motion,
        Self::Drag,
        Self::Focus,
        Self::Windows,
        Self::Background,
        Self::CustomWidget,
        Self::CustomPanel,
        Self::Gallery,
        Self::Theme,
        Self::Frames,
        Self::Testing,
        Self::Checks,
    ];
}

/// `ALL` holds each page once, in its order.
const _: () = {
    let mut idx = 0;
    while idx < Page::ALL.len() {
        assert!(Page::ALL[idx] as usize == idx);
        idx += 1;
    }
    assert!(Page::ALL.len() == Page::Checks as usize + 1);
};
