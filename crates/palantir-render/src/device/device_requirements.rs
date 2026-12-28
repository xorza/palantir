//! What Palantir needs from the device it draws on.

use crate::device::error::DeviceRequirementsError;

/// Size of the immediate (push-constant) region every shader declares in `prelude.wgsl`: the
/// viewport `pipeline::viewport_push` pushes after every pipeline bind. A device granting fewer
/// bytes cannot run Palantir.
pub(crate) const IMMEDIATES_BYTES: u32 = 16;

/// The features and limits to ask an adapter for so the returned device can run Palantir's
/// pipelines.
///
/// Published because an embedding application owns its device and Palantir's needs are one
/// contributor to its request. [`negotiate`](Self::negotiate) returns what to fold into a
/// `DeviceDescriptor`; every shipped host uses it.
#[derive(Clone, Debug)]
pub struct DeviceRequirements {
    /// Palantir's own, required and preferred, plus the optional ones the adapter has. Union with
    /// the caller's before requesting.
    pub features: wgpu::Features,
    /// Resolved against the adapter, so requestable as they stand. Only what Palantir's pipelines
    /// consume; a caller drawing its own work raises them with `or_better_values_from`.
    pub limits: wgpu::Limits,
}

impl DeviceRequirements {
    /// Features no configuration runs without: immediate data, which the viewport rides in, and
    /// dual-source blending, through which an app's effect weighs what is under it
    /// (`src·One + dst·Src1`), so one pipeline gives over, add, multiply and screen. Lavapipe,
    /// NVIDIA's and V3D's Vulkan drivers, Metal from MSL 1.2 and GL with
    /// `ARB_blend_func_extended` offer it (`docs/research/2026-11-08-custom-shaders.md`).
    pub const REQUIRED_FEATURES: wgpu::Features =
        wgpu::Features::IMMEDIATES.union(wgpu::Features::DUAL_SOURCE_BLENDING);

    /// Features taken where the adapter has them: rows packed in a copy between a buffer and a
    /// texture, which spares the staging the 256-byte row pitch (`CopyPitch`).
    const PREFERRED_FEATURES: wgpu::Features = wgpu::Features::UNRESTRICTED_BYTES_PER_ROW;

    /// Backend capabilities no configuration runs without: storage buffers in fragment shaders,
    /// which read the rounded clips, the backdrops and an effect's parameters from them, and which
    /// OpenGL ES 3.0 and a plain OpenGL 3.3 lack. A driver can claim one its device then refuses,
    /// so a host's device request still tries the next adapter when a device fails.
    pub const REQUIRED_DOWNLEVEL: wgpu::DownlevelFlags = wgpu::DownlevelFlags::FRAGMENT_STORAGE;

    /// The four features `collect_gpu_stats` asks for, the one set that instruments the GPU
    /// timeline. Each degrades on its own: [`Self::negotiate`] intersects them with the adapter,
    /// and `WgpuBackend::new` tests each granted bit to decide how much attribution to offer.
    pub const GPU_STATS_FEATURES: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY
        .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES)
        .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        .union(wgpu::Features::PIPELINE_STATISTICS_QUERY);

    /// What to request from `adapter`, given `optional` features the caller would take if
    /// available. Optional and preferred features are intersected with the adapter's, so each
    /// degrades alone; those in [`REQUIRED_FEATURES`](Self::REQUIRED_FEATURES) are mandatory and
    /// their absence is an error.
    pub fn negotiate(
        adapter: &wgpu::Adapter,
        optional: wgpu::Features,
    ) -> Result<Self, DeviceRequirementsError> {
        Self::downlevel_against(adapter.get_downlevel_capabilities().flags)?;
        Self::against(adapter.features(), &adapter.limits(), optional)
    }

    /// Whether a backend with `available` capabilities runs Palantir
    /// ([`Self::REQUIRED_DOWNLEVEL`]). Apart from [`Self::against`], as a device made elsewhere
    /// reports no capabilities.
    const fn downlevel_against(
        available: wgpu::DownlevelFlags,
    ) -> Result<(), DeviceRequirementsError> {
        let missing = Self::REQUIRED_DOWNLEVEL.difference(available);
        if missing.is_empty() {
            Ok(())
        } else {
            Err(DeviceRequirementsError::Downlevel { missing })
        }
    }

    /// The negotiation against a capability pair rather than an adapter, so it is answerable
    /// without a GPU: the one statement of what Palantir needs, its mandatory features and every
    /// limit its pipelines consume.
    pub(crate) fn against(
        available: wgpu::Features,
        ceiling: &wgpu::Limits,
        optional: wgpu::Features,
    ) -> Result<Self, DeviceRequirementsError> {
        let missing = Self::REQUIRED_FEATURES.difference(available);
        if !missing.is_empty() {
            return Err(DeviceRequirementsError::Features { missing });
        }

        // The GLES-3 baseline rather than `Limits::default()`, which demands 16 inter-stage
        // variables where `curve_pipeline/shader.wgsl`, the busiest shader, declares 10; a
        // Raspberry Pi's V3D reports 15.
        //
        // Resolution comes from the adapter: the swapchain, `GpuView` targets and atlases are
        // capped by `max_texture_dimension_2d`, and the baseline's 2048 would cap the window. So
        // does the buffer size, as a read-back holds a whole target: the baseline's 256 MiB end at
        // 64 Mpx of 4-byte texels.
        //
        // The compute limits are the baseline's as far as the adapter has them, as Palantir runs no
        // compute shader, and an app that paints on its device may.
        let baseline = wgpu::Limits::downlevel_defaults();
        let had = baseline.clone().or_worse_values_from(ceiling);
        let limits = wgpu::Limits {
            max_immediate_size: IMMEDIATES_BYTES,
            max_compute_workgroup_storage_size: had.max_compute_workgroup_storage_size,
            max_compute_invocations_per_workgroup: had.max_compute_invocations_per_workgroup,
            max_compute_workgroup_size_x: had.max_compute_workgroup_size_x,
            max_compute_workgroup_size_y: had.max_compute_workgroup_size_y,
            max_compute_workgroup_size_z: had.max_compute_workgroup_size_z,
            max_compute_workgroups_per_dimension: had.max_compute_workgroups_per_dimension,
            max_buffer_size: ceiling.max_buffer_size.max(baseline.max_buffer_size),
            ..baseline.using_resolution(ceiling.clone())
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

    /// Whether a device already in hand can run Palantir, for hosts built on a caller-supplied
    /// device: a device requested with lower limits than the pipelines consume fails here, not in
    /// wgpu's validation of the first pipeline.
    #[doc(hidden)]
    pub fn met_by(device: &wgpu::Device) -> Result<(), DeviceRequirementsError> {
        Self::against(device.features(), &device.limits(), wgpu::Features::empty()).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use wgpu::{Features, Limits};

    use crate::device::device_requirements::DeviceRequirements;
    use crate::device::device_requirements::IMMEDIATES_BYTES;
    use crate::device::error::DeviceRequirementsError;

    #[test]
    fn negotiation_holds_the_hard_line_and_lets_the_rest_degrade() {
        let ceiling = Limits {
            max_immediate_size: IMMEDIATES_BYTES,
            ..Limits::default()
        };
        let available = DeviceRequirements::REQUIRED_FEATURES | Features::TIMESTAMP_QUERY;
        let optional = Features::TIMESTAMP_QUERY | Features::PIPELINE_STATISTICS_QUERY;

        let requirements = DeviceRequirements::against(available, &ceiling, optional).unwrap();
        assert_eq!(
            requirements.features,
            DeviceRequirements::REQUIRED_FEATURES | Features::TIMESTAMP_QUERY
        );
        assert_eq!(requirements.limits.max_immediate_size, IMMEDIATES_BYTES);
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
    /// misses, the GLES-3 baseline's 4 dynamic storage buffers.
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

    /// The device takes the adapter's buffer size, which bounds what one read-back holds, and an
    /// adapter under the baseline's 256 MiB is refused.
    #[test]
    fn the_buffer_size_is_the_adapters() {
        let negotiated = |mib: u64| {
            let ceiling = Limits {
                max_immediate_size: IMMEDIATES_BYTES,
                max_buffer_size: mib << 20,
                ..Limits::default()
            };
            DeviceRequirements::against(
                DeviceRequirements::REQUIRED_FEATURES,
                &ceiling,
                Features::empty(),
            )
            .map(|requirements| requirements.limits.max_buffer_size)
        };
        assert_eq!(negotiated(1024), Ok(1024 << 20));
        assert_eq!(negotiated(256), Ok(256 << 20));
        assert_eq!(
            negotiated(128),
            Err(DeviceRequirementsError::Limit {
                name: "max_buffer_size",
                required: 256 << 20,
                available: 128 << 20,
            })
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

    /// An adapter with no compute shaders negotiates, for a device with none, as OpenGL 4.0 with
    /// `ARB_shader_storage_buffer_object` is; one with them keeps the baseline's.
    #[test]
    fn compute_is_taken_where_the_adapter_has_it() {
        let ceiling = Limits {
            max_immediate_size: IMMEDIATES_BYTES,
            ..Limits::default()
        };
        let no_compute = Limits {
            max_compute_workgroup_storage_size: 0,
            max_compute_invocations_per_workgroup: 0,
            max_compute_workgroup_size_x: 0,
            max_compute_workgroup_size_y: 0,
            max_compute_workgroup_size_z: 0,
            max_compute_workgroups_per_dimension: 0,
            ..ceiling
        };
        let compute = |ceiling: &Limits| {
            let limits = DeviceRequirements::against(
                DeviceRequirements::REQUIRED_FEATURES,
                ceiling,
                Features::empty(),
            )
            .unwrap()
            .limits;
            [
                limits.max_compute_workgroup_storage_size,
                limits.max_compute_invocations_per_workgroup,
                limits.max_compute_workgroup_size_x,
                limits.max_compute_workgroup_size_y,
                limits.max_compute_workgroup_size_z,
                limits.max_compute_workgroups_per_dimension,
            ]
        };
        assert_eq!(compute(&ceiling), [16352, 256, 256, 256, 64, 65535]);
        assert_eq!(compute(&no_compute), [0; 6]);
    }

    /// A backend runs Palantir only with storage buffers in fragment shaders: one without them is
    /// refused, naming what it lacks, and one with them passes, compute shaders or not.
    #[test]
    fn a_backend_without_fragment_storage_is_refused() {
        use wgpu::DownlevelFlags;
        assert_eq!(
            DeviceRequirements::downlevel_against(DownlevelFlags::COMPUTE_SHADERS),
            Err(DeviceRequirementsError::Downlevel {
                missing: DownlevelFlags::FRAGMENT_STORAGE
            })
        );
        assert_eq!(
            DeviceRequirements::downlevel_against(
                DownlevelFlags::FRAGMENT_STORAGE | DownlevelFlags::INDIRECT_EXECUTION
            ),
            Ok(())
        );
        assert_eq!(
            DeviceRequirementsError::Downlevel {
                missing: DownlevelFlags::FRAGMENT_STORAGE
            }
            .to_string(),
            "graphics backend lacks FRAGMENT_STORAGE, which Palantir requires"
        );
    }
}
