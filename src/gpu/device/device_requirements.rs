//! What Palantir needs from the device it draws on.

use crate::gpu::error::DeviceRequirementsError;

/// Size of the immediate (push-constant) region every shader declares in `prelude.wgsl`: the
/// viewport `pipeline::viewport_push` pushes after every pipeline bind, which a compile-time
/// assert there holds to this. A device granting fewer bytes cannot run Palantir.
pub(crate) const IMMEDIATES_BYTES: u32 = 16;

/// The features and limits to ask an adapter for so the returned device can run
/// Palantir's pipelines.
///
/// Published because an embedding application owns its device and Palantir's
/// needs are one contributor to its request. [`negotiate`](Self::negotiate)
/// returns what to fold into a `DeviceDescriptor`; every shipped host uses it,
/// so the requirement is stated once.
#[derive(Clone, Debug)]
pub struct DeviceRequirements {
    /// Palantir's own, required and preferred, plus the optional ones the adapter has.
    /// Union with the caller's before requesting.
    pub features: wgpu::Features,
    /// Resolved against the adapter, so requestable as they stand. Only what
    /// Palantir's pipelines consume; a caller drawing its own work raises them with
    /// `or_better_values_from`.
    pub limits: wgpu::Limits,
}

impl DeviceRequirements {
    /// Features no configuration runs without: immediate data, which the viewport rides in, and
    /// dual-source blending, through which an app's effect weighs what is under it
    /// (`src·One + dst·Src1`), so one pipeline gives over, add, multiply and screen. Lavapipe,
    /// NVIDIA's and V3D's Vulkan drivers, Metal from MSL 1.2 and GL with
    /// `ARB_blend_func_extended` all offer it (`.notes/research/2026-11-08-custom-shaders.md`).
    pub const REQUIRED_FEATURES: wgpu::Features =
        wgpu::Features::IMMEDIATES.union(wgpu::Features::DUAL_SOURCE_BLENDING);

    /// Features Palantir takes where the adapter has them and does without elsewhere: rows packed
    /// in a copy between a buffer and a texture, which spares the staging the 256-byte row pitch
    /// pads a glyph's few bytes to (`CopyPitch`).
    pub(crate) const PREFERRED_FEATURES: wgpu::Features =
        wgpu::Features::UNRESTRICTED_BYTES_PER_ROW;

    /// Backend capabilities no configuration runs without: compute shaders, which Palantir's
    /// compute pipelines and wgpu's own indirect-draw validation run, and which OpenGL ES 3.0
    /// and a plain OpenGL 3.3 lack. An adapter whose backend lacks one opens no device that runs
    /// Palantir. A driver can claim one its device then refuses, so a host's device request still
    /// tries the next adapter when a device fails.
    pub const REQUIRED_DOWNLEVEL: wgpu::DownlevelFlags = wgpu::DownlevelFlags::COMPUTE_SHADERS;

    /// The four features `collect_gpu_stats` asks for, as the one set that
    /// instruments the GPU timeline.
    ///
    /// Each degrades on its own: [`Self::negotiate`] intersects them with the
    /// adapter, and `WgpuBackend::new` tests each bit the device granted
    /// (`Device::features`) to decide how much attribution to offer, so a bit
    /// no caller asked for reads as absent.
    pub const GPU_STATS_FEATURES: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY
        .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES)
        .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        .union(wgpu::Features::PIPELINE_STATISTICS_QUERY);

    /// What to request from `adapter`, given `optional` features the caller would take if
    /// available. Optional features, and those Palantir prefers, are intersected with the
    /// adapter's, so each degrades alone; those in [`REQUIRED_FEATURES`](Self::REQUIRED_FEATURES)
    /// are mandatory and their absence is an error.
    pub fn negotiate(
        adapter: &wgpu::Adapter,
        optional: wgpu::Features,
    ) -> Result<Self, DeviceRequirementsError> {
        Self::downlevel_against(adapter.get_downlevel_capabilities().flags)?;
        Self::against(adapter.features(), &adapter.limits(), optional)
    }

    /// Whether a backend with `available` capabilities runs Palantir ([`Self::REQUIRED_DOWNLEVEL`]).
    /// Apart from [`Self::against`], as a device made elsewhere reports no capabilities.
    pub(crate) const fn downlevel_against(
        available: wgpu::DownlevelFlags,
    ) -> Result<(), DeviceRequirementsError> {
        let missing = Self::REQUIRED_DOWNLEVEL.difference(available);
        if missing.is_empty() {
            Ok(())
        } else {
            Err(DeviceRequirementsError::Downlevel { missing })
        }
    }

    /// The negotiation itself, against a capability pair rather than an adapter,
    /// so it is answerable without a GPU, and the one statement of what Palantir needs:
    /// its mandatory features, then every limit its pipelines consume, the immediate-region
    /// bytes the viewport rides in among them.
    pub(crate) fn against(
        available: wgpu::Features,
        ceiling: &wgpu::Limits,
        optional: wgpu::Features,
    ) -> Result<Self, DeviceRequirementsError> {
        let missing = Self::REQUIRED_FEATURES.difference(available);
        if !missing.is_empty() {
            return Err(DeviceRequirementsError::Features { missing });
        }

        // The GLES-3 baseline rather than `Limits::default()`, which demands 16
        // inter-stage variables where `curve_pipeline/shader.wgsl`, the busiest shader,
        // declares 10; a Raspberry Pi's V3D reports 15. The pipelines clear the rest of
        // the baseline with room to spare.
        //
        // Resolution comes from the adapter: the swapchain, `GpuView` targets and
        // atlases are capped by `max_texture_dimension_2d`, and the baseline's 2048
        // would cap the window.
        let limits = wgpu::Limits {
            max_immediate_size: IMMEDIATES_BYTES,
            ..wgpu::Limits::downlevel_defaults().using_resolution(ceiling.clone())
        };

        let mut unmet = None;
        limits.check_limits_with_fail_fn(ceiling, true, |name, required, available| {
            unmet = Some(DeviceRequirementsError::Limit {
                name,
                required,
                available,
            });
        });
        if let Some(unmet) = unmet {
            return Err(unmet);
        }

        Ok(Self {
            features: Self::REQUIRED_FEATURES | (available & (optional | Self::PREFERRED_FEATURES)),
            limits,
        })
    }

    /// Whether a device already in hand can run Palantir, for hosts built on a
    /// caller-supplied device: the negotiation against what the device was made with, so a
    /// device requested with lower limits than Palantir's pipelines consume fails here, not in
    /// wgpu's validation of the first pipeline.
    pub(crate) fn met_by(device: &wgpu::Device) -> Result<(), DeviceRequirementsError> {
        Self::against(device.features(), &device.limits(), wgpu::Features::empty()).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use wgpu::{Features, Limits};

    use crate::gpu::device::device_requirements::DeviceRequirements;
    use crate::gpu::device::device_requirements::IMMEDIATES_BYTES;
    use crate::gpu::error::DeviceRequirementsError;

    #[test]
    fn negotiation_holds_the_hard_line_and_lets_the_rest_degrade() {
        let ceiling = Limits {
            max_immediate_size: IMMEDIATES_BYTES,
            ..Limits::default()
        };
        let available = DeviceRequirements::REQUIRED_FEATURES | Features::TIMESTAMP_QUERY;
        let optional = Features::TIMESTAMP_QUERY | Features::PIPELINE_STATISTICS_QUERY;

        // Only the optional features the adapter has come along.
        let requirements = DeviceRequirements::against(available, &ceiling, optional).unwrap();
        assert_eq!(
            requirements.features,
            DeviceRequirements::REQUIRED_FEATURES | Features::TIMESTAMP_QUERY
        );
        assert_eq!(requirements.limits.max_immediate_size, IMMEDIATES_BYTES);
        // A preferred feature comes along where the adapter has it, asked for or not.
        let packing = DeviceRequirements::against(
            available | Features::UNRESTRICTED_BYTES_PER_ROW,
            &ceiling,
            Features::empty(),
        )
        .unwrap();
        assert_eq!(
            packing.features,
            DeviceRequirements::REQUIRED_FEATURES | Features::UNRESTRICTED_BYTES_PER_ROW
        );

        let missing = DeviceRequirements::against(
            Features::TIMESTAMP_QUERY | Features::DUAL_SOURCE_BLENDING,
            &ceiling,
            optional,
        )
        .unwrap_err();
        assert_eq!(
            missing,
            DeviceRequirementsError::Features {
                missing: Features::IMMEDIATES
            },
            "the feature that is absent, not the one the adapter has"
        );
        assert_eq!(
            missing.to_string(),
            "graphics device is missing IMMEDIATES, which Palantir requires"
        );
        let no_dual_source =
            DeviceRequirements::against(Features::IMMEDIATES, &ceiling, optional).unwrap_err();
        assert_eq!(
            no_dual_source,
            DeviceRequirementsError::Features {
                missing: Features::DUAL_SOURCE_BLENDING
            }
        );
        assert_eq!(
            no_dual_source.to_string(),
            "graphics device is missing DUAL_SOURCE_BLENDING, which Palantir requires"
        );

        let mut short = ceiling;
        short.max_immediate_size = IMMEDIATES_BYTES - 1;
        let unmet = DeviceRequirements::against(
            DeviceRequirements::REQUIRED_FEATURES,
            &short,
            Features::empty(),
        )
        .unwrap_err();
        assert_eq!(
            unmet,
            DeviceRequirementsError::Limit {
                name: "max_immediate_size",
                required: 16,
                available: 15,
            }
        );
        assert_eq!(
            unmet.to_string(),
            "graphics device limit max_immediate_size is 15, but Palantir requires 16"
        );
    }

    /// A device made with WebGL2's limits has the features but no storage buffers, where the
    /// backdrop composite binds two: the negotiation refuses it by the first limit the sweep
    /// misses, the GLES-3 baseline's 4 dynamic storage buffers, so a host built on such a device
    /// fails before wgpu validates a pipeline.
    #[test]
    fn a_device_under_the_pipelines_limits_is_refused() {
        let ceiling = Limits {
            max_immediate_size: IMMEDIATES_BYTES,
            ..Limits::downlevel_webgl2_defaults()
        };
        let unmet = DeviceRequirements::against(
            DeviceRequirements::REQUIRED_FEATURES,
            &ceiling,
            Features::empty(),
        )
        .unwrap_err();
        assert_eq!(
            unmet,
            DeviceRequirementsError::Limit {
                name: "max_dynamic_storage_buffers_per_pipeline_layout",
                required: 4,
                available: 0,
            }
        );
    }

    #[test]
    fn an_adapter_under_wgpu_defaults_still_negotiates() {
        // A Raspberry Pi's V3D: one inter-stage variable and 512 texture pixels short
        // of `Limits::default()`.
        let ceiling = Limits {
            max_texture_dimension_1d: 7680,
            max_texture_dimension_2d: 7680,
            max_texture_dimension_3d: 7680,
            max_inter_stage_shader_variables: 15,
            max_immediate_size: 256,
            ..Limits::default()
        };
        assert!(
            !Limits::default().check_limits(&ceiling),
            "fixture no longer stands for an adapter the wgpu defaults fail on"
        );

        let requirements = DeviceRequirements::against(
            DeviceRequirements::REQUIRED_FEATURES,
            &ceiling,
            Features::empty(),
        )
        .unwrap();

        assert!(requirements.limits.check_limits(&ceiling));
        assert_eq!(requirements.limits.max_inter_stage_shader_variables, 15);
        assert_eq!(requirements.limits.max_immediate_size, IMMEDIATES_BYTES);
        assert_eq!(requirements.limits.max_texture_dimension_2d, 7680);
        assert_eq!(requirements.limits.max_texture_dimension_3d, 7680);
    }

    /// A backend runs Palantir only with compute shaders: one without them is refused, naming
    /// what it lacks, and one with them and more passes.
    #[test]
    fn a_backend_without_compute_shaders_is_refused() {
        use wgpu::DownlevelFlags;
        assert_eq!(
            DeviceRequirements::downlevel_against(DownlevelFlags::empty()),
            Err(DeviceRequirementsError::Downlevel {
                missing: DownlevelFlags::COMPUTE_SHADERS
            })
        );
        assert_eq!(
            DeviceRequirements::downlevel_against(
                DownlevelFlags::COMPUTE_SHADERS | DownlevelFlags::INDIRECT_EXECUTION
            ),
            Ok(())
        );
        assert_eq!(
            DeviceRequirementsError::Downlevel {
                missing: DownlevelFlags::COMPUTE_SHADERS
            }
            .to_string(),
            "graphics backend lacks COMPUTE_SHADERS, which Palantir requires"
        );
    }
}
