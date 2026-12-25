//! [`DeviceFloor`]: the least device a search may settle on.

/// The least device a search may settle on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeviceFloor {
    /// One that draws on a GPU: a CPU adapter is left alone.
    Gpu,
    /// Any there is.
    Any,
}

impl DeviceFloor {
    /// Whether an adapter of `device_type` stands on this floor.
    pub(crate) fn takes(self, device_type: wgpu::DeviceType) -> bool {
        match self {
            Self::Gpu => device_type != wgpu::DeviceType::Cpu,
            Self::Any => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::device::device_floor::DeviceFloor;
    use wgpu::DeviceType;

    #[test]
    fn a_gpu_floor_leaves_a_cpu_adapter_alone() {
        for kind in [
            DeviceType::DiscreteGpu,
            DeviceType::IntegratedGpu,
            DeviceType::VirtualGpu,
            DeviceType::Other,
            DeviceType::Cpu,
        ] {
            assert_eq!(
                [DeviceFloor::Gpu, DeviceFloor::Any].map(|floor| floor.takes(kind)),
                [kind != DeviceType::Cpu, true],
                "{kind:?}"
            );
        }
    }
}
