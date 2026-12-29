use crate::device::gpu::{self, FilledBuffer};
use crate::device::gpu_wait::GpuWait;
use crate::gpu::resource::map_state::MapState;
use crate::gpu::test_gpu::isolated_headless_test_gpu;
use palantir_core::parts::thread as threads;
use palantir_core::suite_internals::panic_probe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

fn invalid_buffer(device: &wgpu::Device) {
    let _ = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("palantir.test.invalid"),
        size: 3,
        usage: wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: true,
    });
}

/// A compute pipeline with an empty entry point, for a build that compiles a shader. A healthy
/// device reads healthy and still panics on a validation error, as wgpu's default handler
/// does. Once lost, it reads lost, the same error goes unreported, and `wait`, `poll`
/// and a wait for one submit return at once.
#[test]
fn a_lost_device_reads_lost_and_reports_nothing() {
    let gpu = isolated_headless_test_gpu();
    assert!(!gpu.is_lost());
    panic_probe::assert_panics_with("wgpu error", || invalid_buffer(&gpu.device));
    let submit = gpu.queue.submit([]).expect("a healthy device submits");
    gpu.lose();
    assert!(gpu.is_lost());
    invalid_buffer(&gpu.device);
    gpu.wait();
    gpu::poll(&gpu);
    assert_eq!(gpu.handles().wait_for(submit), GpuWait::DeviceLost);
}

/// The error of a refused call comes back and ends nothing: a texture of no width, which wgpu
/// refuses. A call that raises none gives `None`, and so does the refused one on a lost device.
#[test]
fn a_refusal_comes_back_and_a_lost_device_has_none() {
    let gpu = isolated_headless_test_gpu();
    let empty_texture = || {
        let _ = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("palantir.test.empty"),
            size: wgpu::Extent3d {
                width: 0,
                height: 4,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
    };
    let refusal = gpu.refusal_of(empty_texture);
    assert!(
        matches!(refusal, Some(wgpu::Error::Validation { .. })),
        "{refusal:?}"
    );
    assert!(!gpu.is_lost());
    assert!(gpu.refusal_of(|| ()).is_none());
    gpu.lose();
    assert!(gpu.refusal_of(empty_texture).is_none());
}

/// A predicate that never holds, a map no one started, ends the wait at its bound (20 ms here)
/// as timed out; one that holds ends it done.
#[test]
fn a_wait_for_what_never_lands_times_out() {
    let gpu = isolated_headless_test_gpu();
    let bound = Duration::from_millis(20);
    assert_eq!(gpu.wait_until_within(&|| false, bound), GpuWait::TimedOut);
    assert_eq!(gpu.wait_until_within(&|| true, bound), GpuWait::Done);
}

/// `wait_until` returns once a copy's map callback ran, though four other threads poll the
/// device all along and collect callbacks themselves. Each callback sleeps 1 ms before it
/// records, so one a poller runs lands after the wait's own work-done callback: a wait that
/// trusted the order missed two maps in three, so it passes all twelve rounds at odds of
/// (1/3)^12 ≈ 1.9e-6.
#[test]
fn wait_until_waits_for_a_map_another_thread_runs() {
    const ROUNDS: u32 = 12;
    let gpu = isolated_headless_test_gpu();
    let polling = Arc::new(AtomicBool::new(true));
    let pollers: Vec<_> = (0..4)
        .map(|_| {
            let gpu = gpu.handles();
            let polling = Arc::clone(&polling);
            threads::spawn("test-poller", move || {
                while polling.load(Ordering::Acquire) {
                    gpu::poll(&gpu);
                    thread::yield_now();
                }
            })
        })
        .collect();
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("palantir.test.mapped"),
        size: 4,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    for round in 0..ROUNDS {
        let bytes = round.to_le_bytes();
        gpu.queue.write_buffer(&buffer, 0, &bytes);
        gpu::poll(&gpu);
        let mapped = Arc::new(AtomicBool::new(false));
        let landed = Arc::clone(&mapped);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                thread::sleep(Duration::from_millis(1));
                landed.store(result.is_ok(), Ordering::Release);
            });
        assert_eq!(
            gpu::wait_until(&gpu, &|| mapped.load(Ordering::Acquire)),
            GpuWait::Done,
            "round {round}"
        );
        assert_eq!(&*buffer.slice(..).get_mapped_range().unwrap(), &bytes);
        buffer.unmap();
    }
    polling.store(false, Ordering::Release);
    for poller in pollers {
        poller.join().unwrap();
    }
}

/// A healthy device's filled buffer holds its parts one after another at its start, an empty
/// one adding nothing, padded to whole `COPY_BUFFER_ALIGNMENT` units; a lost device's comes
/// back unfilled and the call returns, where an `expect` on the mapped range panics.
#[test]
fn a_filled_buffer_holds_its_bytes_and_a_lost_device_returns_one_unfilled() {
    let spec = FilledBuffer {
        label: "palantir.test.filled",
        size: 12,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
    };
    let gpu = isolated_headless_test_gpu();
    let healthy = gpu.create_filled_buffer(spec, &[&[1, 2, 3, 4, 5, 6], &[], &[7, 8, 9]]);
    let map = MapState::new();
    map.map_read(&healthy);
    assert_eq!(gpu::wait_until(&gpu, &|| !map.is_pending()), GpuWait::Done);
    assert!(map.is_mapped());
    assert_eq!(
        &*healthy.slice(..).get_mapped_range().unwrap(),
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0]
    );
    gpu.lose();
    let lost = gpu.create_filled_buffer(spec, &[&[1, 2, 3, 4]]);
    assert_eq!(lost.size(), spec.size);
}
