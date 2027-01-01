//! How many texels a color widget computes for a box.

use glam::UVec2;

use palantir_core::Size;
use palantir_core::widget::Recorder;

/// Smallest texture either axis is built at: two texels still interpolate.
const MIN_TEXELS: u32 = 2;

/// Default texel size: how far below display resolution a surface is built; see
/// [`ColorField::texel_size`](crate::ColorField::texel_size) for the measurement behind four.
pub(crate) const TEXEL_SIZE: u32 = 4;

pub(crate) const MAX_TEXEL_SIZE: u32 = 16;

/// Texel dimensions for a box of `size` logical px at one texel per `texel_size` physical px, no
/// finer than the window shows it. Total over every input (NaN, negative, absurd): it lands on the
/// floor or the window's.
#[expect(
    clippy::cast_sign_loss,
    reason = "the saturating cast is the clamp: a negative or NaN size lands on zero, then on the floor"
)]
pub(crate) fn texture_size(size: Size, texel_size: u32, ui: &Recorder) -> UVec2 {
    let display = ui.display();
    let (scale, window) = (display.scale_factor(), display.logical_size());
    let axis = |logical: f32, shown: f32| {
        // Not `min`, which takes the window for a NaN size; NaN must land on the floor.
        let logical = if logical > shown { shown } else { logical };
        let texels = (logical * scale / texel_size as f32).ceil();
        (texels as u32).max(MIN_TEXELS)
    };
    UVec2::new(axis(size.w, window.w), axis(size.h, window.h))
}

#[cfg(test)]
mod tests {
    use crate::tests_kit::harness_kit::{self, HarnessKit as _};
    use crate::widgets::texel_grid::texture_size;
    use glam::UVec2;
    use palantir_core::{Size, SystemScale};

    /// An 800 × 600 physical window at texel size 4 holds at most ⌈800 / 4⌉ × ⌈600 / 4⌉ = 200 × 150
    /// texels at scale 1, and at scale 2 its 400 × 300 logical px are ⌈400 · 2 / 4⌉ × ⌈300 · 2 / 4⌉,
    /// the same 200 × 150. A surface inside the window keeps its own size, ⌈10 · 2 / 4⌉ = 5; NaN and
    /// a negative size land on the floor of 2.
    #[test]
    fn a_surface_is_no_finer_than_the_window_shows_it() {
        for scale in [1.0, 2.0] {
            let mut h = harness_kit::mono(UVec2::new(800, 600));
            h.set_system_scale(SystemScale::new(scale).unwrap());
            for huge in [1e6, 1e30, f32::INFINITY] {
                assert_eq!(
                    h.record_value(|ui| texture_size(Size::new(huge, huge), 4, ui)),
                    UVec2::new(200, 150),
                    "{huge} at scale {scale}"
                );
            }
        }
        let mut h = harness_kit::mono(UVec2::new(800, 600));
        h.set_system_scale(SystemScale::new(2.0).unwrap());
        assert_eq!(
            h.record_value(|ui| texture_size(Size::new(10.0, 1e30), 4, ui)),
            UVec2::new(5, 150)
        );
        assert_eq!(
            h.record_value(|ui| texture_size(Size::new(f32::NAN, -3.0), 4, ui)),
            UVec2::new(2, 2)
        );
    }
}
