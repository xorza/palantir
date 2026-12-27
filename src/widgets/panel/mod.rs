//! The container widget: every stack, wrap and canvas layout.

use std::rc::Rc;

use crate::primitives::layout::axis::Axis;
use crate::primitives::paint::chrome::Chrome;
use crate::ui::recorder::Recording;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::widget::Widget;

/// The container widget: an h-, v- or z-stack chosen by constructor, with optional chrome
/// ([`Self::chrome`]) and clip. Both default to `None`; `theme.panel_chrome` and
/// `theme.panel_clip` supply fallbacks.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Panel {
    widget: Widget,
    chrome: Option<Chrome>,
}

impl Panel {
    const fn auto(widget: Widget) -> Self {
        Self {
            widget,
            chrome: None,
        }
    }

    /// Records the panel and its `body`.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<R> {
        let theme = Rc::clone(ui.recorder().theme());
        let widget = self.widget.default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        widget.show(ui, chrome, body)
    }

    /// Children left to right on one line.
    #[track_caller]
    pub fn hstack() -> Self {
        Self::auto(Widget::hstack())
    }

    /// Children top to bottom in one column.
    #[track_caller]
    pub fn vstack() -> Self {
        Self::auto(Widget::vstack())
    }

    /// Children in one line along `axis`, for a direction picked at run time.
    #[track_caller]
    pub fn stack(axis: Axis) -> Self {
        Self::auto(Widget::stack(axis))
    }

    /// HStack that wraps to a new row when the next child won't fit. `.gap(g)`
    /// spaces siblings, `.line_gap(g)` rows. Main-axis `Sizing::fill` is treated as `Hug`.
    #[track_caller]
    pub fn wrap_hstack() -> Self {
        Self::auto(Widget::wrap_hstack())
    }

    /// VStack that wraps into new columns; `wrap_hstack` with axes swapped.
    #[track_caller]
    pub fn wrap_vstack() -> Self {
        Self::auto(Widget::wrap_vstack())
    }

    /// A wrapping stack along `axis`, for a direction picked at run time.
    #[track_caller]
    pub fn wrap_stack(axis: Axis) -> Self {
        Self::auto(Widget::wrap_stack(axis))
    }

    /// Layered children at the parent's inner top-left; the last paints on top.
    #[track_caller]
    pub fn zstack() -> Self {
        Self::auto(Widget::zstack())
    }

    /// Children at their `.at(Vec2)`; hugs the bounding box of the placed children.
    #[track_caller]
    pub fn canvas() -> Self {
        Self::auto(Widget::canvas())
    }
}

impl Panel {
    /// Paints `chrome`. Unset, the theme's `panel_chrome` fills in; [`Chrome::NONE`] suppresses
    /// that.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub const fn chrome(mut self, chrome: Chrome) -> Self {
        chrome.validate();
        self.chrome = Some(chrome);
        self
    }
}

impl Configure for Panel {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
