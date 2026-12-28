//! The host layer between the OS/GPU and the [`Ui`](palantir_core::Ui) recorder.
//!
//! [`HostCore`](host_core::HostCore) bundles [`UiResources`](palantir_core::parts::UiResources)
//! and the CPU frontend ([`HostCpu`](host_cpu::HostCpu)) with the GPU backend
//! ([`HostDevice`](host_device::HostDevice)); each window's
//! [`WindowFrames`](window_frames::WindowFrames) runs through it. [`winit`],
//! [`offscreen`] and [`harness`] are the three hosts; each owns its time and hands it to each
//! frame. Recorder vocabulary lives at the crate root so the `Ui` API doesn't depend on the host.

#[cfg(feature = "system-clipboard")]
mod arboard_clipboard;
pub(crate) mod harness;
mod headless_window;
mod host_core;
mod host_cpu;
mod host_device;
mod host_options;
pub(crate) mod offscreen;
mod realtime_clock;
mod system_preferences;
mod wake_signal;
pub(crate) mod window_frames;
#[cfg(feature = "winit")]
pub(crate) mod winit;
