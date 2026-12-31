//! The checkerboard a translucent color is read against.

use glam::{UVec2, Vec2};

use crate::domain;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use palantir_core::widget::{Recorder, TexelSurface};
use palantir_core::{ImageFilter, ImagePaint, Recording, RectShape, RgbaF32, SrgbaU8};

/// The light ground with dark squares drawn over it, behind translucent color.
///
/// One type so the chip, preview and alpha bar share a cell size.
#[derive(Debug)]
pub(crate) struct Checkerboard {
    light: RgbaF32,
    dark: RgbaF32,
    cell: f32,
}

/// The key of a `Ui`'s one mask image: two texels a side, opaque where a square is dark. One mask
/// tinted dark serves every theme's colors and cell sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mask;

impl Mask {
    const SIDE: UVec2 = UVec2::splat(2);
    const TEXELS: [SrgbaU8; 4] = {
        let (dark, clear) = (SrgbaU8::hex(0xffffff), SrgbaU8::hexa(0));
        [dark, clear, clear, dark]
    };
}

impl Checkerboard {
    pub(crate) const fn new(theme: &ColorPickerTheme) -> Self {
        Self {
            light: theme.checker_light,
            dark: theme.checker_dark,
            cell: domain::length_at_least(theme.checker_cell, 1.0),
        }
    }

    /// Paint the pattern over `shape`, its squares counted from the shape's top left: two shapes
    /// at any size.
    pub(crate) fn paint(&self, ui: &mut Recorder, shape: RectShape) {
        let mask = ui.with_singleton::<TexelSurface<Mask>, _>(|ui, mask| {
            mask.fill(ui, Mask::SIDE, Mask, |_, image| {
                image.texels_mut().copy_from_slice(&Mask::TEXELS);
            })
            .clone()
        });
        ui.add_shape(shape, self.light);
        ui.add_shape(
            shape,
            ImagePaint::new(mask)
                .tile_size(Vec2::splat(2.0 * self.cell))
                .min_filter(ImageFilter::Nearest)
                .mag_filter(ImageFilter::Nearest)
                .tint(self.dark),
        );
    }
}
