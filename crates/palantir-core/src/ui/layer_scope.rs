//! [`LayerScope`], the builder [`Recording::layer`] hands out.

use glam::Vec2;

use crate::primitives::geometry::size::Size;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::placement::Placement;
use crate::primitives::math::domain::{self, vec2};
use crate::scene::layer::Layer;
use crate::ui::recorder::Recording;

/// A side layer being configured, terminated by [`Self::show`]. With neither [`Self::at`] nor
/// [`Self::anchor`], the body sits at the surface origin with the whole surface available.
#[derive(Debug)]
#[must_use = "a layer records nothing until `show`"]
pub struct LayerScope<'a, U> {
    ui: &'a mut U,
    layer: Layer,
    placement: Placement,
}

impl<'a, U: Recording> LayerScope<'a, U> {
    pub(super) fn new(ui: &'a mut U, layer: Layer) -> Self {
        Self {
            ui,
            layer,
            placement: Placement::default(),
        }
    }

    /// Pins the body's top-left at `p`, even if it overflows the surface; [`Self::anchor`]
    /// instead flips or shifts the body to fit.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `p` are [offsets](crate::widget::domain::is_offset).
    #[track_caller]
    pub fn at(mut self, p: impl Into<Vec2>) -> Self {
        self.placement = self.placement.with_fixed(vec2::offset(p.into()));
        self
    }

    /// Resolves the origin from the body's measured size against `anchor`.
    pub const fn anchor(mut self, anchor: Anchor) -> Self {
        self.placement = self.placement.with_anchored(anchor);
        self
    }

    /// Caps the available extent at `s`, never past the room the origin leaves.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [extents](crate::widget::domain::is_extent).
    #[track_caller]
    pub fn max_size(mut self, s: impl Into<Size>) -> Self {
        let s = s.into();
        domain::extent(s.w);
        domain::extent(s.h);
        self.placement = self.placement.with_max_size(s);
        self
    }

    /// Records `body` into the layer and returns its value; an `input_scope` declared inside the
    /// body must be read from inside it.
    pub fn show<R>(self, body: impl FnOnce(&mut U) -> R) -> R {
        let Self {
            ui,
            layer,
            placement,
        } = self;
        ui.recorder().parts.forest.push_layer(layer, placement);
        let result = body(ui);
        ui.recorder().parts.forest.pop_layer();
        result
    }
}
