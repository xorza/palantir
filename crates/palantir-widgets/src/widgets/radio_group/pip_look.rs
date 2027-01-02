//! [`PipLook`]: how a group of round pips draws and lays out its options.

use crate::domain;
use crate::widgets::radio_group::radio_theme::RadioTheme;
use crate::widgets::valid;
use palantir_core::Align;

/// How a [`RadioLook::Pip`](crate::RadioLook::Pip) group draws its options, in a stack along its
/// axis:
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::{PipLook, RadioGroup, RadioLook};
/// # fn demo(ui: &mut Ui<()>, pages: &u32) {
/// RadioGroup::new(pages)
///     .look(RadioLook::Pip(PipLook::default().with_gap(8.0)))
///     .show(ui, |ui, options| {
///         options.option(1).label("One").show(ui);
///         options.option(2).label("Two").show(ui);
///     });
/// # }
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct PipLook<'a> {
    pub(super) style: Option<&'a RadioTheme>,
    pub(super) gap: f32,
    pub(super) child_align: Align,
}

impl<'a> PipLook<'a> {
    /// Per-instance override of [`WidgetsTheme::radio`](crate::WidgetsTheme::radio).
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    #[must_use]
    pub fn with_style(mut self, style: &'a RadioTheme) -> Self {
        self.style = valid::style(style);
        self
    }

    /// Space between the options. Default none.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    #[must_use]
    pub const fn with_gap(mut self, gap: f32) -> Self {
        self.gap = domain::length(gap);
        self
    }

    /// Where an option stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    #[must_use]
    pub fn with_child_align(mut self, align: impl Into<Align>) -> Self {
        self.child_align = align.into();
        self
    }
}
