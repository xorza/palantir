//! The wgpu instance a device is searched on, OpenGL's opened only where nothing else serves.

use crate::gpu::device::device_floor::DeviceFloor;
use crate::gpu::error::GpuRequestError;
use std::fmt::Debug;

/// A wgpu instance and the least device its search takes.
#[derive(Debug)]
pub(crate) struct GpuInstance {
    raw: wgpu::Instance,
    floor: DeviceFloor,
}

/// Runs `open` on the backends of those `asked` for but OpenGL, whose instance alone costs a hidden
/// window on Windows and a driver's start; then, where that opened nothing, on every one at
/// `floor`. The first takes no CPU adapter, as OpenGL on a GPU draws faster than Vulkan on the CPU,
/// and is left out where it has no backend, or OpenGL is not among them. The last opens what was
/// asked as it stands, so wgpu's error tells a backend not `compiled` in from one not asked for.
///
/// `open` answers `None` where its floor leaves every adapter there is, and so does this under
/// [`DeviceFloor::Gpu`]. Refused: an error of its own for that, which no app could receive, as a
/// host's last attempt takes any device. A failure is the last search's, which tried what the first
/// one did too.
fn search<T, E: Debug>(
    floor: DeviceFloor,
    asked: wgpu::Backends,
    compiled: wgpu::Backends,
    mut open: impl FnMut(DeviceFloor, wgpu::Backends) -> Result<Option<T>, E>,
) -> Result<Option<T>, E> {
    let offered = asked & compiled;
    let rest = offered.difference(wgpu::Backends::GL);
    if offered.contains(wgpu::Backends::GL) && !rest.is_empty() {
        match open(DeviceFloor::Gpu, rest) {
            Ok(Some(opened)) => return Ok(Some(opened)),
            Ok(None) => log::info!("{rest:?} has only a CPU adapter, trying OpenGL"),
            Err(why) => log::info!("{rest:?} has no gpu device, trying OpenGL: {why:?}"),
        }
    }
    open(floor, asked)
}

impl GpuInstance {
    /// Runs `open` on the instance of each [`search`], for any device there is. The instance is
    /// built from the environment, so `WGPU_BACKEND` selects a backend. Without a
    /// display handle, GLES falls back to `EGL_MESA_platform_surfaceless`, which suits the
    /// offscreen and bench hosts.
    pub(crate) fn headless<T, E>(open: impl FnMut(Self) -> Result<Option<T>, E>) -> Result<T, E>
    where
        E: From<GpuRequestError> + Debug,
    {
        let opened = Self::search(
            wgpu::InstanceDescriptor::new_without_display_handle_from_env,
            DeviceFloor::Any,
            open,
        )?;
        Ok(opened.expect("a search for any device opens one or says why not"))
    }

    /// [`Self::headless`] for a windowed host, down to `floor`, on instances that carry the
    /// `display` its windows live on. GLES picks its EGL display from the handle; without it the
    /// adapter comes from a surfaceless display and is rejected as incompatible with the window's
    /// surface. Other backends ignore it.
    #[cfg(feature = "winit")]
    #[expect(
        clippy::absolute_paths,
        reason = "gated on `winit`, so it names the path inline instead of a cfg'd import"
    )]
    pub(crate) fn windowed<D, T, E>(
        display: &D,
        floor: DeviceFloor,
        open: impl FnMut(Self) -> Result<Option<T>, E>,
    ) -> Result<Option<T>, E>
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
            floor,
            open,
        )
    }

    fn search<T, E>(
        descriptor: impl Fn() -> wgpu::InstanceDescriptor,
        floor: DeviceFloor,
        mut open: impl FnMut(Self) -> Result<Option<T>, E>,
    ) -> Result<Option<T>, E>
    where
        E: From<GpuRequestError> + Debug,
    {
        let compiled = wgpu::Instance::enabled_backend_features();
        if compiled.is_empty() {
            return Err(GpuRequestError::NoBackend.into());
        }
        search(floor, descriptor().backends, compiled, |floor, backends| {
            open(Self {
                raw: wgpu::Instance::new(wgpu::InstanceDescriptor {
                    backends,
                    ..descriptor()
                }),
                floor,
            })
        })
    }

    pub(crate) const fn raw(&self) -> &wgpu::Instance {
        &self.raw
    }

    /// Whether the search this instance is for takes an adapter of `device_type`.
    pub(crate) fn takes(&self, device_type: wgpu::DeviceType) -> bool {
        self.floor.takes(device_type)
    }

    #[cfg(feature = "winit")]
    pub(crate) fn into_raw(self) -> wgpu::Instance {
        self.raw
    }
}

#[cfg(test)]
mod tests {
    use crate::common::executor;
    use crate::gpu::device::device_floor::DeviceFloor::{self, Any, Gpu};
    use crate::gpu::device::gpu_instance::{self, GpuInstance};
    use crate::gpu::error::GpuRequestError;
    use wgpu::{Backends, DeviceType};

    const VULKAN_GL: Backends = Backends::VULKAN.union(Backends::GL);

    type Answer = Result<Option<u8>, &'static str>;

    /// What [`gpu_instance::search`] opened, and what it answered, where each search answers its
    /// item of `answers`: the first without OpenGL, the last with all that was asked.
    fn run(
        floor: DeviceFloor,
        asked: Backends,
        compiled: Backends,
        answers: [Answer; 2],
    ) -> (Vec<(DeviceFloor, Backends)>, Answer) {
        let mut opened = Vec::new();
        let answer = gpu_instance::search(floor, asked, compiled, |floor, backends| {
            opened.push((floor, backends));
            answers[usize::from(backends == asked)]
        });
        (opened, answer)
    }

    /// OpenGL opens after every other backend, only where they opened nothing, at the floor the
    /// caller set, and the answer is the last search's.
    #[test]
    fn open_gl_opens_only_where_no_other_backend_has_a_device() {
        for floor in [Any, Gpu] {
            let first = (Gpu, Backends::VULKAN);
            let last = (floor, VULKAN_GL);
            for (answers, opened, answer) in [
                ([Ok(Some(1)), Ok(Some(2))], vec![first], Ok(Some(1))),
                ([Ok(None), Ok(Some(2))], vec![first, last], Ok(Some(2))),
                ([Err("a"), Ok(Some(2))], vec![first, last], Ok(Some(2))),
                ([Err("a"), Err("b")], vec![first, last], Err("b")),
                ([Ok(None), Err("b")], vec![first, last], Err("b")),
                ([Err("a"), Ok(None)], vec![first, last], Ok(None)),
            ] {
                assert_eq!(
                    run(floor, VULKAN_GL, VULKAN_GL, answers),
                    (opened, answer),
                    "{floor:?}, {answers:?}"
                );
            }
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
                run(Any, asked, compiled, [Ok(Some(1)), Ok(Some(2))]),
                (vec![(Any, asked)], Ok(Some(2))),
                "{asked:?} of {compiled:?}"
            );
        }
    }

    /// A machine with a CPU adapter alone, on Vulkan: the search with OpenGL opens it for any
    /// device, and nothing opens for a GPU one.
    #[test]
    fn a_cpu_adapter_alone_opens_for_any_device() {
        for (floor, answer) in [(Any, Some(VULKAN_GL)), (Gpu, None)] {
            let opened: Result<_, &str> =
                gpu_instance::search(floor, VULKAN_GL, VULKAN_GL, |floor, backends| {
                    Ok(floor.takes(DeviceType::Cpu).then_some(backends))
                });
            assert_eq!(opened, Ok(answer), "{floor:?}");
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
        let failed = GpuInstance::search(descriptor, Gpu, |instance| {
            searches.push(instance.floor);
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
        assert_eq!(searches, [Gpu]);
    }
}
