//! What a hue drag costs: one field texture, filled on every hue-moving frame. Answers whether
//! the default divisor of 4 fits a frame (see
//! [`ColorField::texel_size`](palantir_widgets::ColorField::texel_size)). Okhsv solves the gamut
//! cusp once per field; HSV is six comparisons and three multiplies. A 208 × 160 field at scale 1.5
//! is 312 × 240 physical, reduced by the divisor.

use criterion::Criterion;
use glam::UVec2;
use palantir_core::{ColorModel, Image};
use palantir_render::bench::backends::Backend;
use palantir_render::bench::kind::{Kind, Scale};
use palantir_widgets::internals::fill;
use std::hint::black_box;

const PHYSICAL: UVec2 = UVec2::new(312, 240);

const fn size_at(divisor: u32) -> UVec2 {
    UVec2::new(PHYSICAL.x / divisor, PHYSICAL.y / divisor)
}

/// `atomic/color_field/cpu/fill/<model>/divisor_<n>`: one field texture filled, at the
/// default divisor and at a texel per pixel.
pub(crate) fn atomic(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "color_field", Scale::Frame);
    for model in ColorModel::ALL {
        let name = format!("{model:?}").to_lowercase();
        // The default divisor, and a texel per pixel as the worst a caller can set.
        for divisor in [1u32, 4] {
            let case = format!("fill/{name}/divisor_{divisor}");
            group.bench_function(Backend::Cpu.case(&case), |b| {
                let mut image = Image::blank(size_at(divisor));
                b.iter(|| {
                    fill(&mut image, black_box(model), black_box(0.6));
                    image.texels().len()
                });
            });
        }
    }
    group.finish();
}
