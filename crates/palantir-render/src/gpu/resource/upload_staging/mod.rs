//! [`UploadStaging`]: where a frame's uploads stage before the encoder copies them out.

use crate::gpu::resource::map_state::MapState;
use crate::gpu::resource::upload_staging::chunk_budget::ChunkBudget;
use std::collections::VecDeque;

mod chunk_budget;

/// A frame's upload staging: a belt of equal mapped chunks the uploads fill in turn, and a buffer
/// of its own for each upload past a chunk that cannot be split, dropped once the frame is submitted. A chunk goes with
/// its submit and comes back once the GPU has read it, so each frame in flight holds one at least;
/// [`ChunkBudget`] says how many stay (`src/gpu/AGENTS.md`, "Upload staging is a pool of our own").
#[derive(Debug)]
pub struct UploadStaging {
    /// An allocation past it stages in a buffer of its own.
    chunk_bytes: u64,
    /// This submit's chunks, the last one still filling.
    filling: Vec<Chunk>,
    /// The chunks with the GPU, oldest first, as it finishes submits in order.
    in_flight: VecDeque<Chunk>,
    /// The chunks mapped again.
    ready: Vec<Chunk>,
    /// This frame's buffers for allocations past `chunk_bytes`, mapped until [`Self::finish`].
    oversize: Vec<wgpu::Buffer>,
    budget: ChunkBudget,
}

#[derive(Debug)]
struct Chunk {
    buffer: wgpu::Buffer,
    /// Where its map stands since its last submit.
    map: MapState,
    filled: u64,
}

#[derive(Debug)]
pub(crate) struct StagedBytes<'a> {
    pub(crate) view: wgpu::BufferViewMut,
    pub(crate) buffer: &'a wgpu::Buffer,
    pub(crate) offset: u64,
}

impl Chunk {
    fn new(device: &wgpu::Device, bytes: u64) -> Self {
        Self {
            buffer: mapped_buffer(device, "palantir.upload.chunk", bytes),
            map: MapState::new(),
            filled: 0,
        }
    }

    /// Where `size` bytes aligned to `alignment` go behind what the chunk holds, where they fit.
    fn place(&self, size: u64, alignment: u64) -> Option<u64> {
        let offset = self.filled.next_multiple_of(alignment);
        (offset + size <= self.buffer.size()).then_some(offset)
    }
}

fn mapped_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: true,
    })
}

impl UploadStaging {
    pub const fn new(chunk_bytes: u64) -> Self {
        Self {
            chunk_bytes,
            filling: Vec::new(),
            in_flight: VecDeque::new(),
            ready: Vec::new(),
            oversize: Vec::new(),
            budget: ChunkBudget::NEW,
        }
    }

    /// The most bytes a chunk holds: a caller that can split stays at or under it.
    pub(crate) const fn chunk_bytes(&self) -> u64 {
        self.chunk_bytes
    }

    /// `size` mapped bytes, a multiple of [`wgpu::COPY_BUFFER_ALIGNMENT`], at an offset aligned to
    /// `alignment`, a power of two: from the belt where a chunk holds them, else in a buffer of
    /// their own. `None` on a lost device, whose staging does not map.
    pub(crate) fn allocate(
        &mut self,
        device: &wgpu::Device,
        size: wgpu::BufferSize,
        alignment: wgpu::BufferSize,
    ) -> Option<StagedBytes<'_>> {
        let size = size.get();
        debug_assert!(size.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT));
        debug_assert!(alignment.is_power_of_two());
        if size > self.chunk_bytes {
            return self.allocate_oversize(device, size);
        }
        // A mapped range starts on a multiple of `MAP_ALIGNMENT` too.
        let alignment = alignment.get().max(wgpu::MAP_ALIGNMENT);
        let current = self.filling.last();
        let offset = if let Some(behind) = current.and_then(|chunk| chunk.place(size, alignment)) {
            behind
        } else {
            self.open_chunk(device);
            0
        };
        let chunk = self.filling.last_mut().expect("opened above");
        let view = chunk
            .buffer
            .slice(offset..offset + size)
            .get_mapped_range_mut()
            .ok()?;
        chunk.filled = offset + size;
        Some(StagedBytes {
            view,
            buffer: &chunk.buffer,
            offset,
        })
    }

    fn allocate_oversize(&mut self, device: &wgpu::Device, size: u64) -> Option<StagedBytes<'_>> {
        let buffer = mapped_buffer(device, "palantir.upload.oversize", size);
        let view = buffer.slice(..).get_mapped_range_mut().ok()?;
        self.oversize.push(buffer);
        let buffer = self.oversize.last().expect("pushed above");
        Some(StagedBytes {
            view,
            buffer,
            offset: 0,
        })
    }

    /// Start filling an empty chunk, a new one where none is back.
    fn open_chunk(&mut self, device: &wgpu::Device) {
        self.take_landed();
        let chunk = self
            .ready
            .pop()
            .unwrap_or_else(|| Chunk::new(device, self.chunk_bytes));
        self.filling.push(chunk);
        self.budget
            .note_out(self.filling.len() + self.in_flight.len());
    }

    /// Move the chunks the GPU is done with to `ready`. One whose map failed, as a lost device's
    /// does, goes.
    fn take_landed(&mut self) {
        while let Some(mut chunk) = self.in_flight.pop_front_if(|chunk| !chunk.map.is_pending()) {
            if chunk.map.is_mapped() {
                chunk.filled = 0;
                self.ready.push(chunk);
            }
        }
    }

    /// Unmap what the frame filled, ahead of the submit of `encoder`, which then maps the chunks
    /// again once the GPU is done with them, and free a chunk the budget has no use for in display
    /// frame `frame`. The copy commands keep the buffers alive. `encoder` must be submitted: until
    /// then its chunks and every later one's stay out.
    pub fn finish(&mut self, encoder: &wgpu::CommandEncoder, frame: u64) {
        for buffer in self.oversize.drain(..) {
            buffer.unmap();
        }
        for chunk in self.filling.drain(..) {
            chunk.buffer.unmap();
            chunk.map.map_write_on_submit(encoder, &chunk.buffer);
            self.in_flight.push_back(chunk);
        }
        self.take_landed();
        if self
            .budget
            .frees_one(self.in_flight.len() + self.ready.len(), frame)
        {
            self.ready.pop();
        }
    }

    /// Free every chunk no submit holds, between two frames, as the system runs short of memory.
    pub(crate) fn purge(&mut self) {
        debug_assert!(self.filling.is_empty());
        self.take_landed();
        self.ready.clear();
        self.budget = ChunkBudget::NEW;
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::gpu::resource::upload_staging::UploadStaging;

    impl UploadStaging {
        /// The chunks held, wherever they are.
        pub(crate) const fn chunks(&self) -> usize {
            self.filling.len() + self.in_flight.len() + self.ready.len()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::expiry_window::EXPIRY_FRAMES;
    use crate::device::gpu::{self, Gpu};
    use crate::device::gpu_wait::GpuWait;
    use crate::gpu::resource::gpu_ctx::GpuCtx;
    use crate::gpu::resource::upload_staging::UploadStaging;
    use crate::gpu::test_gpu::{headless_test_gpu, isolated_headless_test_gpu};
    use std::collections::VecDeque;

    const CHUNK: u64 = 1024;

    fn size(bytes: u64) -> wgpu::BufferSize {
        wgpu::BufferSize::new(bytes).unwrap()
    }

    fn encoder(gpu: &Gpu) -> wgpu::CommandEncoder {
        gpu.device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
    }

    /// Stage `uploads` of [`CHUNK`] bytes each, so a chunk an upload.
    fn fill(staging: &mut UploadStaging, gpu: &Gpu, uploads: usize) {
        for _ in 0..uploads {
            staging
                .allocate(&gpu.device, size(CHUNK), size(4))
                .expect("a healthy device maps");
        }
    }

    /// Submit what `staging` holds in display frame `frame`, and wait for its chunks.
    fn submit(staging: &mut UploadStaging, gpu: &Gpu, frame: u64) {
        let encoder = encoder(gpu);
        staging.finish(&encoder, frame);
        gpu.queue.submit([encoder.finish()]);
        let landed = || {
            staging
                .in_flight
                .iter()
                .all(|chunk| !chunk.map.is_pending())
        };
        assert_eq!(gpu::wait_until(gpu, &landed), GpuWait::Done);
    }

    /// Uploads fill a chunk one behind another at their alignment, 12 bytes then 4 aligned to 256,
    /// and one it has no room for opens the next. A mapped range starts on 8 at least. One past a
    /// chunk stages in a buffer of its own, of its size, which the frame's close drops.
    #[test]
    fn uploads_fill_a_chunk_in_turn_and_a_larger_one_stages_alone() {
        let gpu = headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        for (bytes, alignment, offset, chunks) in [
            (12, 4, 0, 1),
            (4, 4, 16, 1),
            (4, 256, 256, 1),
            (760, 4, 264, 1),
            (4, 4, 0, 2),
            (1024, 4, 0, 3),
        ] {
            let staged = staging
                .allocate(&gpu.device, size(bytes), size(alignment))
                .expect("a healthy device maps");
            assert_eq!((staged.offset, staged.buffer.size()), (offset, CHUNK));
            assert_eq!(staged.view.len() as u64, bytes);
            assert_eq!(staging.filling.len(), chunks, "{bytes} at {alignment}");
        }
        assert!(staging.oversize.is_empty(), "a chunk holds 1024 bytes");
        let staged = staging
            .allocate(&gpu.device, size(4096), size(4))
            .expect("a healthy device maps");
        assert_eq!((staged.offset, staged.buffer.size()), (0, 4096));
        drop(staged);
        assert_eq!(staging.oversize.len(), 1);
        submit(&mut staging, &gpu, 0);
        assert!(staging.oversize.is_empty(), "the close drops it");
        assert_eq!(staging.chunks(), 3, "the chunks stay");
    }

    /// A chunk serves no other frame until its submit is made and done: one closed on an encoder
    /// not submitted yet leaves the next frame a new one, and both serve once they are back, from
    /// their start.
    #[test]
    fn a_chunk_comes_back_after_its_submit() {
        let gpu = isolated_headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        fill(&mut staging, &gpu, 1);
        let first = encoder(&gpu);
        staging.finish(&first, 0);
        gpu.wait();
        fill(&mut staging, &gpu, 1);
        assert_eq!(staging.chunks(), 2, "the first is out");
        gpu.queue.submit([first.finish()]);
        submit(&mut staging, &gpu, 1);
        fill(&mut staging, &gpu, 2);
        assert_eq!(staging.chunks(), 2, "both serve again");
        submit(&mut staging, &gpu, 2);
    }

    /// What a run of submits did to the chunks.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct Churn {
        made: usize,
        freed: usize,
        /// The most one submit freed.
        freed_max: usize,
        held: usize,
    }

    /// `submits` submits, `windows` of them a display frame, the n-th with `chunks(n)` chunks of
    /// uploads. The GPU runs `lag` submits behind: each is handed over that many later, and is
    /// done before the next begins.
    fn run(submits: u64, windows: u64, lag: usize, chunks: fn(u64) -> usize) -> Churn {
        let gpu = headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        let mut behind = VecDeque::new();
        let mut churn = Churn::default();
        for submit in 0..submits {
            let before = staging.chunks();
            fill(&mut staging, &gpu, chunks(submit));
            let filled = staging.chunks();
            churn.made += filled - before;
            let encoder = encoder(&gpu);
            staging.finish(&encoder, submit / windows);
            let freed = filled - staging.chunks();
            churn.freed += freed;
            churn.freed_max = churn.freed_max.max(freed);
            behind.push_back((encoder, chunks(submit)));
            if behind.len() > lag {
                let (encoder, _) = behind.pop_front().unwrap();
                gpu.queue.submit([encoder.finish()]);
                let out: usize = behind.iter().map(|(_, chunks)| chunks).sum();
                let landed = || {
                    let maps = staging.in_flight.iter();
                    maps.filter(|chunk| chunk.map.is_pending()).count() == out
                };
                assert_eq!(gpu::wait_until(&gpu, &landed), GpuWait::Done);
            }
        }
        churn.held = staging.chunks();
        churn
    }

    /// A use that comes back within a window of 120 frames makes its chunks once and frees none,
    /// however uneven it is and however far the GPU lags: each submit it lags holds a submit's
    /// chunks more. A frame that stages nothing makes none.
    #[test]
    fn a_use_that_comes_back_makes_its_chunks_once() {
        let kept = |held| Churn {
            made: held,
            held,
            ..Churn::default()
        };
        assert_eq!(run(130, 1, 0, |_| 0), kept(0), "nothing staged");
        assert_eq!(run(250, 1, 0, |_| 1), kept(1), "one a frame");
        assert_eq!(run(250, 1, 2, |_| 1), kept(3), "two frames behind");
        assert_eq!(run(250, 1, 2, |_| 2), kept(6), "two a frame, two behind");
        let uneven = |n| if n % 2 == 0 { 5 } else { 1 };
        assert_eq!(run(250, 1, 0, uneven), kept(5), "one, then five");
        assert_eq!(run(250, 1, 1, uneven), kept(6), "and one behind");
        let often = |n| if n % 100 == 0 { 16 } else { 1 };
        assert_eq!(run(400, 1, 0, often), kept(16), "a burst every 100 frames");
    }

    /// A burst that does not come back within a window goes one chunk a submit, and is made again
    /// where it comes back later: 16 chunks in frame 0 and in frame 300. Frame 239 ends the first
    /// window without it, so 13 go, and frame 300 makes them again; frame 479 ends the next, and
    /// they go by frame 491. Two windows submit twice a display frame, and free one each time.
    #[test]
    fn a_rare_burst_goes_one_chunk_a_submit() {
        let rare = |n| if n % 300 == 0 { 16 } else { 1 };
        assert_eq!(
            run(500, 1, 0, rare),
            Churn {
                made: 16 + 13,
                freed: 13 + 13,
                freed_max: 1,
                held: 3
            }
        );
        let once = |n| if n == 0 { 16 } else { 1 };
        assert_eq!(
            run(2 * 239 + 4, 2, 0, once),
            Churn {
                made: 16,
                freed: 4,
                freed_max: 1,
                held: 12
            },
            "frames 239 and 240, two submits each"
        );
    }

    /// A buffer write past a chunk takes chunks and no buffer of its own, so writes of 2,500 bytes a
    /// frame, 1024 + 1024 + 452, make three chunks once.
    #[test]
    fn a_large_write_takes_the_kept_chunks() {
        let gpu = headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("palantir.test.large_write"),
            size: 2500,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        for frame in 0..5 {
            let mut encoder = encoder(&gpu);
            GpuCtx::new(&gpu, &mut staging, &mut encoder, frame).write(&dst, 0, &[7; 2500]);
            assert!(staging.oversize.is_empty());
            assert_eq!(staging.chunks(), 3, "frame {frame}");
            staging.finish(&encoder, frame);
            gpu.queue.submit([encoder.finish()]);
            let landed = || {
                staging
                    .in_flight
                    .iter()
                    .all(|chunk| !chunk.map.is_pending())
            };
            assert_eq!(gpu::wait_until(&gpu, &landed), GpuWait::Done);
        }
    }

    /// Small uploads share their chunks: one of 20 bytes takes 24, a mapped range starting on 8,
    /// so a chunk of 1024 holds 42 of them and 1000 take 24 chunks.
    #[test]
    fn small_uploads_share_a_chunk() {
        let gpu = headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        for _ in 0..1000 {
            staging
                .allocate(&gpu.device, size(20), size(4))
                .expect("a healthy device maps");
        }
        assert_eq!(staging.chunks(), 24);
        submit(&mut staging, &gpu, 0);
    }

    /// A device lost with a chunk out maps neither a chunk nor a buffer of its own, and the submits
    /// after it leave no chunk held: a map that failed drops its chunk.
    #[test]
    fn a_lost_device_stages_nothing_and_keeps_no_chunk() {
        let gpu = isolated_headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        fill(&mut staging, &gpu, 1);
        let first = encoder(&gpu);
        staging.finish(&first, 0);
        gpu.lose();
        gpu.queue.submit([first.finish()]);
        for bytes in [4, CHUNK, 4 * CHUNK] {
            let staged = staging.allocate(&gpu.device, size(bytes), size(4));
            assert!(staged.is_none(), "{bytes} bytes");
        }
        assert!(staging.oversize.is_empty());
        for frame in [1, 2] {
            let encoder = encoder(&gpu);
            staging.finish(&encoder, frame);
            gpu.queue.submit([encoder.finish()]);
        }
        assert_eq!(staging.chunks(), 0);
    }

    /// A burst of 8 chunks in frame 0 is held for the window it is in and the next, then goes one a
    /// frame, down to 3. A purge frees the rest, and the next upload makes its own.
    #[test]
    fn a_burst_steps_down_and_a_purge_frees_the_rest() {
        let gpu = headless_test_gpu().handles();
        let mut staging = UploadStaging::new(CHUNK);
        fill(&mut staging, &gpu, 8);
        submit(&mut staging, &gpu, 0);
        let last = 2 * EXPIRY_FRAMES - 1;
        for (frame, held) in [
            (EXPIRY_FRAMES - 1, 8),
            (last - 1, 8),
            (last, 7),
            (last + 1, 6),
            (last + 2, 5),
            (last + 3, 4),
            (last + 4, 3),
            (last + 5, 3),
        ] {
            fill(&mut staging, &gpu, 1);
            submit(&mut staging, &gpu, frame);
            assert_eq!(staging.chunks(), held, "frame {frame}");
        }
        staging.purge();
        assert_eq!(staging.chunks(), 0);
        fill(&mut staging, &gpu, 1);
        assert_eq!(staging.chunks(), 1);
    }
}
