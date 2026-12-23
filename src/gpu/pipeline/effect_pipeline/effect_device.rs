//! [`EffectDevice`]: the layouts and the instance layout every effect's pipeline builds over, and
//! the build of one.

use std::array;
use std::mem::offset_of;

use crate::effect::MAX_IMAGE_SLOTS;
#[cfg(doc)]
use crate::effect::contract::{BACKDROPS_GROUP, IMAGES_GROUP, WORDS_GROUP};
use crate::effect::contract::{HALO_OVERRIDE, TRIANGLE_OVERRIDE};
use crate::effect::effect_module::EffectModule;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::shape_template;
use crate::gpu::resource::pipeline_recipe::{self, PipelineRecipe, vertex_attr};
use crate::gpu::resource::texture_binding::{self, TextureBinding};
use crate::primitives::effect::effect_kind::KindId;
use crate::primitives::identity::effect_id::EffectId;
use crate::renderer::render_buffer::effect_draw_row::{EffectInstance, EffectKey};
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::template_cover::TemplateCover;

/// The layouts every effect's pipeline builds over: the frame group (with the gradient rows a
/// material's box reads), the images at [`IMAGES_GROUP`], a backdrop effect's results at
/// [`BACKDROPS_GROUP`], the parameter words at [`WORDS_GROUP`], and the immediates.
#[derive(Debug)]
pub(crate) struct EffectDevice {
    pub(crate) group: wgpu::BindGroupLayout,
    /// A color effect's layout, at each count of image slots from 0.
    color: [wgpu::PipelineLayout; MAX_IMAGE_SLOTS as usize + 1],
    /// A backdrop effect's layout, at each count of image slots from 0.
    backdrop: [wgpu::PipelineLayout; MAX_IMAGE_SLOTS as usize + 1],
}

impl EffectDevice {
    pub(crate) fn new(gpu: &Gpu, binding: &TextureBinding) -> Self {
        let group = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("palantir.effect.bind_group_layout"),
                entries: &[texture_binding::storage_entry(0)],
            });
        let images = |slots: usize| match u8::try_from(slots).unwrap() {
            0 => None,
            slots => Some(binding.images_layout(slots)),
        };
        let color = array::from_fn(|slots| {
            gpu.pipeline_layout(
                "palantir.effect.pipeline_layout",
                &[
                    Some(binding.frame_layout()),
                    images(slots),
                    None,
                    Some(&group),
                ],
            )
        });
        let backdrop = array::from_fn(|slots| {
            gpu.pipeline_layout(
                "palantir.effect.backdrop.pipeline_layout",
                &[
                    Some(binding.frame_layout()),
                    images(slots),
                    Some(binding.backdrop_layout()),
                    Some(&group),
                ],
            )
        });
        Self {
            group,
            color,
            backdrop,
        }
    }

    fn pipeline(&self, module: &EffectModule) -> &wgpu::PipelineLayout {
        let layouts = match module.kind {
            KindId::Color => &self.color,
            KindId::Backdrop => &self.backdrop,
        };
        &layouts[usize::from(module.image_slots)]
    }

    /// `module`'s text compiled once per effect, as the forms differ only in override constants.
    pub(crate) fn shader(gpu: &Gpu, effect: EffectId, module: &EffectModule) -> wgpu::ShaderModule {
        gpu.device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("palantir.effect.{}", effect.0)),
                source: wgpu::ShaderSource::Wgsl(module.text.as_str().into()),
            })
    }

    /// Builds the halves of `variant` that `target` names and it lacks, its one stage pinned to
    /// its form. A backdrop effect also draws a material's box and dithers the result before an
    /// 8-bit sRGB target stores it.
    ///
    /// # Panics
    ///
    /// For a [`ShapeForm::Rect`], as an effect draws its shape's template.
    pub(crate) fn ensure(&self, gpu: &Gpu, variant: &mut ClipVariant, target: EffectTarget<'_>) {
        let EffectTarget {
            module,
            shader,
            key:
                EffectKey {
                    effect,
                    form,
                    cover,
                },
            format,
            halves,
        } = target;
        assert!(
            form != ShapeForm::Rect,
            "an effect draws its shape's template"
        );
        assert!(
            module.kind == KindId::Color || cover == TemplateCover::Whole,
            "a halo is a color effect's"
        );
        if halves.iter().all(|&clipping| variant.is_built(clipping)) {
            return;
        }
        let pinned = |on: bool| f64::from(u8::from(on));
        let shape = [
            (TRIANGLE_OVERRIDE, pinned(form == ShapeForm::Triangle)),
            (HALO_OVERRIDE, pinned(cover == TemplateCover::Rim)),
        ];
        let backdrop = [
            shape[0],
            shape[1],
            (
                "PALANTIR_DITHER_SRGB8",
                pinned(format.has_srgb_suffix() && format.target_pixel_byte_cost() == Some(4)),
            ),
        ];
        // Only the material path, which a backdrop effect alone holds, declares the dither.
        let constants: &[(&str, f64)] = match module.kind {
            KindId::Color => &shape,
            KindId::Backdrop => &backdrop,
        };
        let label = format!("palantir.effect.{}.{form:?}.{cover:?}", effect.0);
        let recipe = PipelineRecipe {
            vertex_entry: "palantir_vs",
            fragment_entry: "palantir_fs",
            vertex_buffers: &[Some(INSTANCE_LAYOUT)],
            topology: wgpu::PrimitiveTopology::TriangleList,
            blend: Some(BLEND),
            constants,
            ..PipelineRecipe::color(&label, shader, self.pipeline(module), format)
        };
        for &clipping in halves {
            variant.ensure(gpu, clipping, &recipe);
        }
    }
}

/// `src·One + dst·Src1` on every channel: the effect's `color` plus what is under it weighted by
/// its `under`, giving over, add, multiply and screen through one pipeline, with the coverage
/// applied exactly as the blend is linear in it. Refused: a pipeline per blend mode (Godot's
/// render modes); source-over alone, which sends multiply and screen through a copy, as wgpu
/// has no framebuffer fetch (wgpu#10148).
const BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::Src1,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::Src1,
        operation: wgpu::BlendOperation::Add,
    },
};

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 12] = {
    let h = shape_template::HEADER_ATTRS;
    let at = shape_template::HEADER_LOCATIONS;
    [
        h[0],
        h[1],
        h[2],
        h[3],
        h[4],
        h[5],
        vertex_attr(
            at,
            wgpu::VertexFormat::Float32x3,
            offset_of!(EffectInstance, time),
        ),
        vertex_attr(
            at + 1,
            wgpu::VertexFormat::Uint32,
            offset_of!(EffectInstance, params),
        ),
        vertex_attr(
            at + 2,
            wgpu::VertexFormat::Uint32,
            offset_of!(EffectInstance, backdrop_idx),
        ),
        vertex_attr(
            at + 3,
            wgpu::VertexFormat::Uint32,
            offset_of!(EffectInstance, flags),
        ),
        vertex_attr(
            at + 4,
            wgpu::VertexFormat::Float32,
            offset_of!(EffectInstance, border_width),
        ),
        vertex_attr(
            at + 5,
            wgpu::VertexFormat::Float32,
            offset_of!(EffectInstance, reach),
        ),
    ]
};

const _: () = {
    assert!(offset_of!(EffectInstance, header) == 0);
    assert!(
        offset_of!(EffectInstance, opacity) == offset_of!(EffectInstance, time) + size_of::<f32>()
    );
    assert!(
        offset_of!(EffectInstance, scale) == offset_of!(EffectInstance, opacity) + size_of::<f32>()
    );
};

const INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<EffectInstance>(),
    wgpu::VertexStepMode::Instance,
    &INSTANCE_ATTRS,
);

/// What one of an effect's pipelines is built for: the effect and form `key` names, from `module`
/// through its compiled `shader`, against `format`, the halves of its [`ClipVariant`] `halves`
/// names.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectTarget<'a> {
    pub(crate) module: &'a EffectModule,
    pub(crate) shader: &'a wgpu::ShaderModule,
    pub(crate) key: EffectKey,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) halves: &'a [Clipping],
}

#[cfg(test)]
mod tests {
    use crate::effect::contract::{self, ContractSpec, ParamsLayout};
    use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
    use crate::gpu::pipeline::effect_pipeline::effect_device::{EffectDevice, EffectTarget};
    use crate::gpu::resource::texture_binding::TextureBinding;
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::internals::panic_probe;
    use crate::primitives::effect::effect_kind::KindId;
    use crate::primitives::identity::effect_id::EffectId;
    use crate::renderer::render_buffer::effect_draw_row::EffectKey;
    use crate::renderer::render_buffer::shape_form::ShapeForm;
    use crate::renderer::render_buffer::template_cover::TemplateCover;

    /// A color and a backdrop effect each build the halves of a box and of a triangle a target
    /// names, clipless first; a rect's one quad is refused. A backdrop effect's halo is refused.
    #[test]
    fn an_effect_builds_the_half_its_target_names() {
        let gpu = headless_test_gpu();
        let device = EffectDevice::new(&gpu, &TextureBinding::new(&gpu));
        let spec = |kind| ContractSpec {
            kind,
            params: ParamsLayout {
                fields: &[],
                size: 0,
            },
            image_slots: 0,
        };
        for kind in [KindId::Color, KindId::Backdrop] {
            let module = contract::check(
                "fn effect(input: EffectInput) -> EffectOutput {
                    return effect_over(vec4<f32>(1.0));
                }",
                spec(kind),
            )
            .unwrap();
            let shader = EffectDevice::shader(&gpu, EffectId(0), &module);
            let covered = |form, cover, halves| EffectTarget {
                module: &module,
                shader: &shader,
                key: EffectKey {
                    effect: EffectId(0),
                    form,
                    cover,
                },
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                halves,
            };
            let target = |form, halves| covered(form, TemplateCover::Whole, halves);
            for form in [ShapeForm::Box, ShapeForm::Triangle] {
                let mut variant = ClipVariant::NONE;
                device.ensure(&gpu, &mut variant, target(form, &[Clipping::Off]));
                assert!(variant.is_built(Clipping::Off), "{kind:?} {form:?}");
                assert!(!variant.is_built(Clipping::On), "{kind:?} {form:?}");
                device.ensure(
                    &gpu,
                    &mut variant,
                    target(form, &[Clipping::Off, Clipping::On]),
                );
                assert!(variant.is_built(Clipping::On), "{kind:?} {form:?}");
            }
            panic_probe::assert_panics_with("an effect draws its shape's template", || {
                let mut rect = ClipVariant::NONE;
                device.ensure(&gpu, &mut rect, target(ShapeForm::Rect, &[Clipping::Off]));
            });
            let mut halo = ClipVariant::NONE;
            let rim = covered(ShapeForm::Box, TemplateCover::Rim, &[Clipping::Off]);
            match kind {
                KindId::Color => {
                    device.ensure(&gpu, &mut halo, rim);
                    assert!(halo.is_built(Clipping::Off), "a color effect's halo");
                }
                KindId::Backdrop => {
                    panic_probe::assert_panics_with("a halo is a color effect's", || {
                        device.ensure(&gpu, &mut halo, rim);
                    });
                }
            }
        }
    }
}
