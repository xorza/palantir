use crate::device::device_requirements::DeviceRequirements;
use crate::device::gpu;
use crate::device::gpu_wait::GpuWait;
use crate::gpu::frame::gpu_timings::query_tracer::{
    BACKDROP_IDX, COPY_OUT_IDX, FrameRecord, LAG_FRAMES, MAX_TIMESTAMPS, Publisher, QUERY_COUNT,
    QueryTracer, SlotState, maps_landed,
};
use crate::gpu::frame::gpu_timings::{BackdropPhase, Mark};
use crate::gpu::frame::main_segment::MainSegment;
use crate::gpu::resource::map_state::MapState;
use crate::gpu::test_gpu;
use palantir_core::BatchKind;
use palantir_core::parts::{BackdropTimes, GpuSample};
use std::sync::atomic::Ordering::Acquire;
use std::time::Duration;

impl QueryTracer {
    /// Whether every callback the tracer asked the queue for has landed: each submitted
    /// frame's work-done and each resolving slot's maps. A slot `finish` closed and no submit
    /// sent yet asked for none. Another thread's poll can run them after a wait on the device
    /// returns, so a test waits for this through `gpu::wait_until`.
    fn callbacks_landed(&self) -> bool {
        self.slots
            .iter()
            .enumerate()
            .all(|(at, slot)| match slot.state {
                SlotState::Submitted => self.submitted == Some(at) || slot.done.load(Acquire),
                SlotState::Resolving => slot.timestamps.map().is_idle() || slot.maps_landed(),
                SlotState::Free | SlotState::Writing => true,
            })
    }
}

fn timestamp_bytes(ticks: &[u64]) -> Vec<u8> {
    ticks.iter().flat_map(|t| t.to_le_bytes()).collect()
}

fn publisher(period_ns: f32, sink: &mut GpuSample) -> Publisher<'_> {
    Publisher { period_ns, sink }
}

#[test]
fn per_kind_publish_distinguishes_absent_zero_and_blank() {
    let mut sink = GpuSample::default();

    // Frame 1: timestamps [1000, 1001, 3001, 5001] at 0.5 ns/tick: pass floor(4001 * 0.5) = 2000,
    // quads floor(1 * 0.5) = 0, shadows 1000, text 1000 ns.
    publisher(0.5, &mut sink).timestamps(
        &timestamp_bytes(&[1000, 1001, 3001, 5001]),
        &[
            Some(BatchKind::Quads),
            Some(BatchKind::Shadows),
            Some(BatchKind::Text),
        ],
        4,
    );
    assert_eq!(sink.pass, Some(Duration::from_micros(2)));
    assert_eq!(sink.kinds[BatchKind::Quads as usize], Some(Duration::ZERO));
    assert_eq!(
        sink.kinds[BatchKind::Shadows as usize],
        Some(Duration::from_micros(1))
    );
    assert_eq!(
        sink.kinds[BatchKind::Text as usize],
        Some(Duration::from_micros(1))
    );
    assert_eq!(sink.kinds[BatchKind::Mesh as usize], None);

    // Frame 2: begin/end only: pass 14000 - 10000 = 4000 ns; per-kind slots clear to None.
    publisher(1.0, &mut sink).timestamps(&timestamp_bytes(&[10_000, 14_000]), &[], 2);
    assert_eq!(sink.pass, Some(Duration::from_micros(4)));
    for kind in BatchKind::ALL {
        assert_eq!(
            sink.kinds[kind as usize],
            None,
            "{} stale after blank measured frame",
            kind.label(),
        );
    }

    // Frame 3: two passes of quads around a break of 500 ns: pass 700, quads 100 + 100 = 200 ns,
    // the break in no category.
    publisher(1.0, &mut sink).timestamps(
        &timestamp_bytes(&[0, 100, 600, 700]),
        &[Some(BatchKind::Quads), None, Some(BatchKind::Quads)],
        4,
    );
    assert_eq!(sink.pass, Some(Duration::from_nanos(700)));
    assert_eq!(
        sink.kinds[BatchKind::Quads as usize],
        Some(Duration::from_nanos(200))
    );
    assert_eq!(sink.kinds[BatchKind::Setup as usize], None);
}

/// A copying frame publishes its copy-out from the timestamps at `COPY_OUT_IDX`; a later frame
/// that copied nothing clears it. Ticks 7000 to 7600 at 0.5 ns/tick: `floor(600 * 0.5)` = 300 ns.
#[test]
fn copy_out_publishes_its_two_timestamps_or_clears() {
    let mut sink = GpuSample::default();
    let mut ticks = vec![0; QUERY_COUNT as usize];
    ticks[COPY_OUT_IDX as usize] = 7_000;
    ticks[COPY_OUT_IDX as usize + 1] = 7_600;
    let bytes = timestamp_bytes(&ticks);
    let period_ns = 0.5;
    publisher(period_ns, &mut sink).copy_out(&bytes, true);
    assert_eq!(sink.copy_out, Some(Duration::from_nanos(300)));
    publisher(period_ns, &mut sink).copy_out(&bytes, false);
    assert_eq!(sink.copy_out, None, "a frame with no copy clears it");
}

/// Two breaks' captures and blurs publish as sums of their spans, at 1 ns/tick: captures
/// `(110 − 100) + (230 − 200)` = 40 ns, blurs `(150 − 110) + (290 − 230)` = 100 ns; a frame
/// with none clears both.
#[test]
fn backdrops_publish_their_sums_or_clear() {
    let mut sink = GpuSample::default();
    let mut ticks = vec![0; QUERY_COUNT as usize];
    let base = BACKDROP_IDX as usize;
    ticks[base..base + 6].copy_from_slice(&[100, 110, 150, 200, 230, 290]);
    let bytes = timestamp_bytes(&ticks);
    let period_ns = 1.0;
    publisher(period_ns, &mut sink).backdrops(&bytes, Some(2));
    assert_eq!(
        sink.backdrops,
        BackdropTimes {
            captures: Some(Duration::from_nanos(40)),
            blurs: Some(Duration::from_nanos(100)),
        }
    );
    for untimed in [Some(0), None] {
        sink.backdrops.captures = Some(Duration::ZERO);
        publisher(period_ns, &mut sink).backdrops(&bytes, untimed);
        assert_eq!(sink.backdrops, BackdropTimes::default());
    }
}

/// A frame's breaks publish their times up to the eight its queries hold; a ninth writes no
/// timestamp and leaves the frame none to publish. Skipped on an adapter without encoder
/// timestamps.
#[test]
fn a_ninth_break_publishes_no_backdrop_times() {
    let gpu = test_gpu::headless_test_gpu();
    let features = gpu.device.features() & DeviceRequirements::GPU_STATS_FEATURES;
    if !features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
        return;
    }
    let mut tracer = QueryTracer::new(&gpu, gpu.queue.get_timestamp_period(), features);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for at in 0..9 {
        for phase in [
            BackdropPhase::CaptureStart,
            BackdropPhase::BlurStart,
            BackdropPhase::BlurEnd,
        ] {
            tracer.encoder_mark(&mut encoder, Mark::Backdrop { at, phase });
        }
        let timed = (at < 8).then_some(at as u32 + 1);
        assert_eq!(tracer.cursor.record.backdrop_breaks(), timed);
    }
}

/// Sixteen passes fill the statistics queries; a seventeenth leaves the frame no sums.
#[test]
fn a_seventeenth_pass_publishes_no_statistics() {
    for (passes, sums) in [(16, Some(16)), (17, None)] {
        let mut record = FrameRecord::new();
        record.stats_passes = passes;
        assert_eq!(record.stats_passes(), sums);
    }
}

/// A frame changes category 30 times beside its first and last timestamp; one more has no room and
/// voids the kinds, as the last would take its time for its own. Skipped on an adapter without
/// in-pass timestamps.
#[test]
fn a_change_of_category_with_no_room_voids_the_kinds() {
    let test_gpu = test_gpu::headless_test_gpu();
    let features = test_gpu.device.features() & DeviceRequirements::GPU_STATS_FEATURES;
    if !features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES) {
        return;
    }
    let gpu = &*test_gpu;
    let mut tracer = QueryTracer::new(gpu, gpu.queue.get_timestamp_period(), features);
    let target = test_gpu.target("palantir.test.query_tracer", glam::UVec2::splat(64));
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (changes, void) in [(30, false), (31, true)] {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view(),
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations::default(),
            })],
            ..Default::default()
        });
        tracer.segment_begin(&mut pass, MainSegment::Whole);
        for i in 0..changes {
            let kind = [BatchKind::Quads, BatchKind::Text][i % 2];
            tracer.mark(&mut pass, kind);
        }
        tracer.segment_end(&mut pass, MainSegment::Whole);
        drop(pass);
        assert_eq!(tracer.cursor.kinds_void, void, "{changes} changes");
        assert_eq!(tracer.cursor.next_idx, MAX_TIMESTAMPS);
        tracer.finish(&mut encoder);
    }
}

#[test]
fn stats_publish_in_flag_declaration_order() {
    let mut sink = GpuSample::default();
    publisher(1.0, &mut sink).stats(&timestamp_bytes(&[10, 20, 30, 40, 1, 2, 3, 4]), Some(2));
    let s = sink.stats.expect("published");
    assert_eq!(s.vertex_shader_invocations, 11);
    assert_eq!(s.clipper_invocations, 22);
    assert_eq!(s.clipper_primitives_out, 33);
    assert_eq!(s.fragment_shader_invocations, 44);
    publisher(1.0, &mut sink).stats(&[], None);
    assert_eq!(sink.stats, None, "too many passes to sum");
}

#[test]
fn readback_waits_for_every_mapping() {
    let (idle, pending) = (MapState::new(), MapState::never_landing);

    let (mapped, failed) = (|| MapState::landed(true), || MapState::landed(false));
    assert!(!maps_landed(&idle, None), "no map began");
    assert!(!maps_landed(&idle, Some(&mapped())), "no map began");
    assert!(maps_landed(&mapped(), None), "a slot with no statistics");
    assert!(!maps_landed(&pending(), None));
    assert!(
        !maps_landed(&mapped(), Some(&pending())),
        "the statistics still map"
    );
    assert!(maps_landed(&mapped(), Some(&mapped())));
    assert!(
        maps_landed(&failed(), Some(&mapped())),
        "a failure lands too"
    );
    assert!(maps_landed(&mapped(), Some(&failed())));
}

/// A frame's pass time publishes two frames late: its queries resolve in the next frame and
/// read back once that frame completed. Skipped on an adapter without timestamps.
#[test]
fn a_frame_publishes_after_the_next_frame_resolved_it() {
    let test_gpu = test_gpu::headless_test_gpu();
    let features = (test_gpu.device.features() & DeviceRequirements::GPU_STATS_FEATURES)
        .difference(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES);
    if !features.contains(wgpu::Features::TIMESTAMP_QUERY) {
        return;
    }
    let gpu = &*test_gpu;
    let mut tracer = QueryTracer::new(gpu, gpu.queue.get_timestamp_period(), features);
    let target = test_gpu.target("palantir.test.query_tracer", glam::UVec2::splat(64));
    let mut sink = GpuSample::default();
    let frame = |tracer: &mut QueryTracer, sink: &mut GpuSample| {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let view = target.view();
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: tracer.pass_writes(MainSegment::Whole),
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        tracer.finish(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        tracer.after_submit(gpu, sink);
        assert_eq!(
            gpu::wait_until(gpu, &|| tracer.callbacks_landed()),
            GpuWait::Done
        );
        tracer.after_submit(gpu, sink);
    };
    frame(&mut tracer, &mut sink);
    assert_eq!(
        sink.pass, None,
        "the first frame waits for a later one to resolve it"
    );
    frame(&mut tracer, &mut sink);
    assert!(
        sink.pass.is_some(),
        "the second frame resolved the first, which published"
    );
}

/// Two frames that land in one submit publish the later one, whichever slot each holds: frame 5
/// at 2 ms in slot 0 and frame 4 at 1 ms in slot 3 read 2 ms, and the other way around too.
/// Skipped on an adapter without timestamps.
#[test]
fn frames_that_land_together_publish_the_latest() {
    let gpu = test_gpu::headless_test_gpu();
    let features = wgpu::Features::TIMESTAMP_QUERY;
    if !gpu.device.features().contains(features) {
        return;
    }
    for (first, last) in [
        ((5, 2_000_000), (4, 1_000_000)),
        ((4, 1_000_000), (5, 2_000_000)),
    ] {
        let mut tracer = QueryTracer::new(&gpu, 1.0, features);
        for (at, (frame, ns)) in [(0, first), (3, last)] {
            let slot = &mut tracer.slots[at];
            (slot.frame, slot.timestamps_count) = (frame, 2);
            slot.state = SlotState::Resolving;
            let ticks = timestamp_bytes(&[0, ns]);
            gpu.queue.write_buffer(slot.timestamps.buffer(), 0, &ticks);
        }
        gpu.queue.submit([]);
        let mut sink = GpuSample::default();
        tracer.after_submit(&gpu, &mut sink);
        assert_eq!(
            gpu::wait_until(&gpu, &|| tracer.callbacks_landed()),
            GpuWait::Done
        );
        tracer.after_submit(&gpu, &mut sink);
        assert_eq!(sink.pass, Some(Duration::from_millis(2)));
        assert_eq!(tracer.slots[0].state, SlotState::Free);
        assert_eq!(tracer.slots[3].state, SlotState::Free);
    }
}

/// On the frame path the queue's callbacks run inside a submit alone, so a slot is busy from its
/// frame's write to the publish [`LAG_FRAMES`] frames later. Each frame here runs the callbacks of
/// the work before it just ahead of its own submit, and every frame of a long run still finds a
/// slot; the first publishes on frame [`LAG_FRAMES`]. Runs on its own device, as another test's
/// poll on a shared one runs these callbacks too and publishes a frame early. Skipped on an
/// adapter without timestamps.
#[test]
fn every_frame_is_measured_when_callbacks_land_only_in_a_submit() {
    let test_gpu = test_gpu::isolated_headless_test_gpu();
    let features = (test_gpu.device.features() & DeviceRequirements::GPU_STATS_FEATURES)
        .difference(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES);
    if !features.contains(wgpu::Features::TIMESTAMP_QUERY) {
        return;
    }
    let gpu = &*test_gpu;
    let mut tracer = QueryTracer::new(gpu, gpu.queue.get_timestamp_period(), features);
    let target = test_gpu.target("palantir.test.query_tracer", glam::UVec2::splat(64));
    let mut sink = GpuSample::default();
    let mut first_publish = None;
    for frame in 0..4 * LAG_FRAMES {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert!(
            tracer.pass_writes(MainSegment::Whole).is_some(),
            "frame {frame} finds a slot"
        );
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view(),
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: tracer.pass_writes(MainSegment::Whole),
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        tracer.finish(&mut encoder);
        // The callbacks of the work before this frame, as its submit runs them.
        assert_eq!(
            gpu::wait_until(gpu, &|| tracer.callbacks_landed()),
            GpuWait::Done
        );
        gpu.queue.submit([encoder.finish()]);
        tracer.after_submit(gpu, &mut sink);
        if first_publish.is_none() && sink.pass.is_some() {
            first_publish = Some(frame);
        }
    }
    assert_eq!(first_publish, Some(LAG_FRAMES));
}

/// A main pass broken at a backdrop timestamps the break's start and end, and the segment between
/// is of no kind: First opens at 0, Quads starts at 1, the break starts at 2 and ends at 3, Text
/// starts at 4, and Last closes at 5. Each pass opens a statistics query. A break with no room
/// for its two timestamps and the last voids the kinds. Skipped on an adapter without in-pass
/// timestamps.
#[test]
fn a_break_between_passes_counts_in_no_kind() {
    let test_gpu = test_gpu::headless_test_gpu();
    let features = test_gpu.device.features() & DeviceRequirements::GPU_STATS_FEATURES;
    if !features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES) {
        return;
    }
    let gpu = &*test_gpu;
    let mut tracer = QueryTracer::new(gpu, gpu.queue.get_timestamp_period(), features);
    let target = test_gpu.target("palantir.test.query_tracer", glam::UVec2::splat(64));
    let view = target.view();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let segment = |encoder: &mut wgpu::CommandEncoder,
                   tracer: &mut QueryTracer,
                   segment: MainSegment,
                   kinds: &[BatchKind]| {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: tracer.pass_writes(segment),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        tracer.segment_begin(&mut pass, segment);
        for &kind in kinds {
            tracer.mark(&mut pass, kind);
        }
        tracer.segment_end(&mut pass, segment);
    };
    segment(
        &mut encoder,
        &mut tracer,
        MainSegment::First,
        &[BatchKind::Quads],
    );
    segment(
        &mut encoder,
        &mut tracer,
        MainSegment::Last,
        &[BatchKind::Quads, BatchKind::Text],
    );
    assert_eq!(
        tracer.cursor.record.segment_kinds,
        [
            Some(BatchKind::Setup),
            Some(BatchKind::Quads),
            None,
            Some(BatchKind::Quads),
            Some(BatchKind::Text),
        ]
    );
    assert_eq!(tracer.cursor.next_idx, 6);
    assert_eq!(tracer.cursor.record.stats_passes, 2);
    assert!(!tracer.cursor.kinds_void);
    let at = tracer.writing.expect("the frame is measured");
    tracer.finish(&mut encoder);
    assert_eq!(
        tracer.slots[at].record.segment_kinds.len(),
        5,
        "the slot took the record"
    );
    assert_eq!(tracer.slots[at].record.stats_passes(), Some(2));
    assert!(
        tracer.cursor.record.segment_kinds.is_empty() && tracer.cursor.record.stats_passes == 0,
        "the cursor starts the next frame empty"
    );

    segment(&mut encoder, &mut tracer, MainSegment::First, &[]);
    tracer.cursor.next_idx = MAX_TIMESTAMPS - 2;
    segment(&mut encoder, &mut tracer, MainSegment::Inner, &[]);
    assert!(tracer.cursor.kinds_void, "no room for the break");
    segment(&mut encoder, &mut tracer, MainSegment::Last, &[]);
    assert_eq!(
        tracer.cursor.next_idx, MAX_TIMESTAMPS,
        "the last lands in the last slot"
    );
    let at = tracer.writing.expect("the frame is measured");
    tracer.finish(&mut encoder);
    assert!(
        tracer.slots[at]
            .record
            .segment_kinds
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(tracer.slots[at].record.stats_passes(), Some(3));
}
