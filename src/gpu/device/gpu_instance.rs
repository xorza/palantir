//! The wgpu instance a device is searched on, OpenGL's opened only where nothing else serves.

use crate::gpu::error::GpuRequestError;
use std::fmt::Debug;

/// A wgpu instance and the search it was opened for.
#[derive(Debug)]
pub(crate) struct GpuInstance {
    raw: wgpu::Instance,
    search: GpuSearch,
}

/// One try at a device, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GpuSearch {
    /// Every backend but OpenGL, whose instance alone costs a hidden window on Windows and a
    /// driver's start, and no CPU adapter, as OpenGL on a GPU draws faster than Vulkan on the CPU.
    WithoutGl,
    /// Every backend and adapter.
    Everything,
}

impl GpuSearch {
    /// Runs `open` for each search, on the backends it opens of those `asked` for, until one opens
    /// something, `None` leaving it to the next; with none, the last failure, whose search holds
    /// what the first one tried too. The first is left out where it has no backend, or OpenGL is
    /// not among them. The last opens what was asked as it stands, so wgpu's error tells a backend
    /// not `compiled` in from one not asked for.
    fn run<T, E: Debug>(
        asked: wgpu::Backends,
        compiled: wgpu::Backends,
        mut open: impl FnMut(Self, wgpu::Backends) -> Result<Option<T>, E>,
    ) -> Result<T, E> {
        let offered = asked & compiled;
        let rest = offered.difference(wgpu::Backends::GL);
        if offered.contains(wgpu::Backends::GL) && !rest.is_empty() {
            match open(Self::WithoutGl, rest) {
                Ok(Some(opened)) => return Ok(opened),
                Ok(None) => log::info!("{rest:?} has only a CPU adapter, trying OpenGL"),
                Err(why) => log::info!("{rest:?} has no gpu device, trying OpenGL: {why:?}"),
            }
        }
        open(Self::Everything, asked).map(|opened| {
            opened.expect("the last search takes every adapter, so it opens one or says why not")
        })
    }

    fn takes(self, device_type: wgpu::DeviceType) -> bool {
        match self {
            Self::WithoutGl => device_type != wgpu::DeviceType::Cpu,
            Self::Everything => true,
        }
    }
}

impl GpuInstance {
    /// Runs `open` on the instance of each [`GpuSearch`], as [`GpuSearch::run`] orders them. The
    /// instance is built from the environment, so `WGPU_BACKEND` selects a backend. Without a
    /// display handle, GLES falls back to `EGL_MESA_platform_surfaceless`, which suits the
    /// offscreen and bench hosts.
    pub(crate) fn headless<T, E>(open: impl FnMut(Self) -> Result<Option<T>, E>) -> Result<T, E>
    where
        E: From<GpuRequestError> + Debug,
    {
        Self::search(
            wgpu::InstanceDescriptor::new_without_display_handle_from_env,
            open,
        )
    }

    /// [`Self::headless`] for a windowed host, on instances that carry the `display` its windows
    /// live on. GLES picks its EGL display from the handle; without it the adapter comes from a
    /// surfaceless display and is rejected as incompatible with the window's surface. Other
    /// backends ignore it.
    #[cfg(feature = "winit")]
    #[expect(
        clippy::absolute_paths,
        reason = "gated on `winit`, so it names the path inline instead of a cfg'd import"
    )]
    pub(crate) fn windowed<D, T, E>(
        display: &D,
        open: impl FnMut(Self) -> Result<Option<T>, E>,
    ) -> Result<T, E>
    where
        D: wgpu::rwh::HasDisplayHandle + Clone + Debug + Send + Sync + 'static,
        E: From<GpuRequestError> + Debug,
    {
        Self::search(
            || {
                wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(
                    display.clone(),
                ))
            },
            open,
        )
    }

    fn search<T, E>(
        descriptor: impl Fn() -> wgpu::InstanceDescriptor,
        mut open: impl FnMut(Self) -> Result<Option<T>, E>,
    ) -> Result<T, E>
    where
        E: From<GpuRequestError> + Debug,
    {
        let compiled = wgpu::Instance::enabled_backend_features();
        if compiled.is_empty() {
            return Err(GpuRequestError::NoBackend.into());
        }
        GpuSearch::run(descriptor().backends, compiled, |search, backends| {
            open(Self {
                raw: wgpu::Instance::new(wgpu::InstanceDescriptor {
                    backends,
                    ..descriptor()
                }),
                search,
            })
        })
    }

    pub(crate) const fn raw(&self) -> &wgpu::Instance {
        &self.raw
    }

    /// Whether the search this instance is for takes an adapter of `device_type`.
    pub(crate) fn takes(&self, device_type: wgpu::DeviceType) -> bool {
        self.search.takes(device_type)
    }

    #[cfg(feature = "winit")]
    pub(crate) fn into_raw(self) -> wgpu::Instance {
        self.raw
    }
}

#[cfg(test)]
mod tests {
    use crate::common::executor;
    use crate::gpu::device::gpu_instance::GpuSearch::{Everything, WithoutGl};
    use crate::gpu::device::gpu_instance::{GpuInstance, GpuSearch};
    use crate::gpu::error::GpuRequestError;
    use wgpu::{Backends, DeviceType};

    const VULKAN_GL: Backends = Backends::VULKAN.union(Backends::GL);

    /// What [`GpuSearch::run`] opened, and what it answered, where each search answers its item of
    /// `answers`.
    fn run(
        asked: Backends,
        compiled: Backends,
        answers: [Result<Option<u8>, &'static str>; 2],
    ) -> (Vec<(GpuSearch, Backends)>, Result<u8, &'static str>) {
        let mut opened = Vec::new();
        let answer = GpuSearch::run(asked, compiled, |search, backends| {
            opened.push((search, backends));
            answers[usize::from(search == Everything)]
        });
        (opened, answer)
    }

    /// OpenGL opens after every other backend, only where they opened nothing, and the answer is
    /// the last search's.
    #[test]
    fn open_gl_opens_only_where_no_other_backend_has_a_device() {
        let first = (WithoutGl, Backends::VULKAN);
        let last = (Everything, VULKAN_GL);
        for (answers, opened, answer) in [
            ([Ok(Some(1)), Ok(Some(2))], vec![first], Ok(1)),
            ([Ok(None), Ok(Some(2))], vec![first, last], Ok(2)),
            ([Err("a"), Ok(Some(2))], vec![first, last], Ok(2)),
            ([Err("a"), Err("b")], vec![first, last], Err("b")),
            ([Ok(None), Err("b")], vec![first, last], Err("b")),
        ] {
            assert_eq!(
                run(VULKAN_GL, VULKAN_GL, answers),
                (opened, answer),
                "{answers:?}"
            );
        }
    }

    /// One search serves where OpenGL is not offered or nothing else is, and it opens what was
    /// asked, a backend this build has not among it.
    #[test]
    fn a_set_with_nothing_to_put_off_is_searched_once() {
        for (asked, compiled) in [
            (Backends::VULKAN, VULKAN_GL),
            (Backends::GL, VULKAN_GL),
            (Backends::DX12, VULKAN_GL),
            (Backends::DX12 | Backends::GL, VULKAN_GL),
            (Backends::all(), Backends::METAL),
            (Backends::empty(), VULKAN_GL),
        ] {
            assert_eq!(
                run(asked, compiled, [Ok(Some(1)), Ok(Some(2))]),
                (vec![(Everything, asked)], Ok(2)),
                "{asked:?} of {compiled:?}"
            );
        }
    }

    /// A CPU adapter waits for the search that offers OpenGL on a GPU too.
    #[test]
    fn a_cpu_adapter_waits_for_the_last_search() {
        for kind in [
            DeviceType::DiscreteGpu,
            DeviceType::IntegratedGpu,
            DeviceType::VirtualGpu,
            DeviceType::Other,
            DeviceType::Cpu,
        ] {
            assert_eq!(
                [WithoutGl, Everything].map(|search| search.takes(kind)),
                [kind != DeviceType::Cpu, true],
                "{kind:?}"
            );
        }
    }

    /// The instance opens the backends of its descriptor, and a failure comes back as it was. No
    /// driver opens, as no backend is asked for.
    #[test]
    fn a_search_runs_on_an_instance_of_its_backends() {
        let descriptor = || wgpu::InstanceDescriptor {
            backends: Backends::empty(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        };
        let mut searches = Vec::new();
        let failed = GpuInstance::search(descriptor, |instance| {
            searches.push(instance.search);
            let surfaceless = instance
                .raw()
                .request_adapter(&wgpu::RequestAdapterOptions::default());
            executor::block_on(surfaceless)
                .map(Some)
                .map_err(GpuRequestError::from)
        });
        assert!(matches!(
            failed,
            Err(GpuRequestError::RequestAdapter { .. })
        ));
        assert_eq!(searches, [Everything]);
    }
}
