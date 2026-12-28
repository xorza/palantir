//! Whether a device compiles several pipelines at once.

use palantir_core::parts::thread;

/// How a device builds a run of pipelines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PipelineBuilds {
    /// On as many threads as the machine runs at once: Metal and Vulkan.
    SideBySide,
    /// One after another. OpenGL has one context, which wgpu hands from thread to thread under a
    /// lock whose wait times out, after 1 s on Windows, and panics: less than a run of cold
    /// compiles may take. Direct3D 12's FXC frees cached blobs across threads.
    InTurn,
}

impl PipelineBuilds {
    pub(crate) const fn of(info: &wgpu::AdapterInfo) -> Self {
        match info.backend {
            wgpu::Backend::Metal | wgpu::Backend::Vulkan => Self::SideBySide,
            _ => Self::InTurn,
        }
    }

    /// What `build` makes of each of `asks`, in their order.
    pub(crate) fn run<T: Sync, R: Send>(
        self,
        asks: &[T],
        build: impl Fn(&T) -> R + Sync,
    ) -> Vec<R> {
        match self {
            Self::SideBySide => thread::map_each("palantir-build", asks, build),
            Self::InTurn => asks.iter().map(build).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::device::pipeline_builds::PipelineBuilds;

    /// Only the backends that compile on several threads safely do: OpenGL and Direct3D 12 build
    /// one after another.
    #[test]
    fn a_backend_builds_side_by_side_where_it_is_safe() {
        for (backend, builds) in [
            (wgpu::Backend::Metal, PipelineBuilds::SideBySide),
            (wgpu::Backend::Vulkan, PipelineBuilds::SideBySide),
            (wgpu::Backend::Gl, PipelineBuilds::InTurn),
            (wgpu::Backend::Dx12, PipelineBuilds::InTurn),
        ] {
            let info = wgpu::AdapterInfo::new(wgpu::DeviceType::Other, backend);
            assert_eq!(PipelineBuilds::of(&info), builds, "{backend:?}");
        }
    }
}
