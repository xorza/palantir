//! GPU textures and bind groups for registered images, created, rewritten and
//! freed as the registry asks.

use crate::device::gpu::Gpu;
use crate::gpu::resource::effect_image_groups::{EffectImageGroups, EffectImages};
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::resource::viewed_texture::ViewedTexture;
use crate::gpu::texel;
use crate::gpu::texel::TargetSpec;
use glam::UVec2;
use palantir_core::parts::{ImageStore, Probe, TextureId, TextureLimit};
use palantir_core::{Image, ImageSizeError, ImageState, RgbaF32, SrgbaU8};
use rustc_hash::FxHashMap;
use std::array;
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;

/// The [`ImageStore`] a host's registry writes through and its backend draws
/// from. They share one `Rc`, so the device side sits behind a `RefCell`; a draw takes
/// one `Self::read` per pass.
///
/// Built before any device, as the registry every recorder clones holds it from the start; the
/// host [attaches](Self::attach) each device it draws with, before any image registers.
#[derive(Debug)]
pub struct WgpuImageStore {
    /// `None` until the first attach.
    attached: RefCell<Option<AttachedStore>>,
    /// Built with the store, at startup: the build takes milliseconds, which shouldn't
    /// land on the frame that registers a soft-edged image.
    premultiply: Box<[[u8; 256]; 256]>,
}

#[derive(Debug)]
struct AttachedStore {
    gpu: Gpu,
    /// The device's group-0 layout and sampler, which an image's group binds through.
    binding: TextureBinding,
    textures: FxHashMap<TextureId, ImageTexture>,
    /// The groups effect draws bind these textures through.
    effect_groups: EffectImageGroups,
    /// Scratch for [`premultiply_into`], reused across updates and held to [`STAGED_BYTES`];
    /// opaque images skip it ([`WgpuImageStore::write`]).
    staged: Vec<SrgbaU8>,
    /// The images still landing, the oldest first. Each is one the app holds a handle of.
    streams: VecDeque<ImageStream>,
    share: FrameShare,
    /// What the writes since the queue's last submit staged, which wgpu holds until the next.
    unsubmitted_bytes: u64,
    uploads: Probe<u32>,
}

/// What display frame `frame` may still write of the images that stream, of [`FRAME_SHARE_BYTES`]:
/// one share for every window, whose frames share the store.
#[derive(Debug)]
struct FrameShare {
    /// `None` until a frame opens on the device: what an app streams before its first.
    frame: Option<u64>,
    left: u32,
}

/// An image on its way to the device, a band of rows a frame.
#[derive(Debug)]
struct ImageStream {
    id: TextureId,
    image: Image,
    generation: Rc<Cell<u32>>,
    /// `None` until its first band on this device.
    texture: Option<ImageTexture>,
    rows_written: u32,
}

#[derive(Debug)]
pub(crate) struct ImageTexture {
    held: ViewedTexture,
    pub(crate) bind_group: wgpu::BindGroup,
}

const ATTACHED: &str = "the host attaches a device before it draws or registers an image";

/// The most [`AttachedStore::staged`] holds, at least one row high: a 64 MP translucent image
/// staged whole would keep 256 MiB for the session, and in 1 MiB bands it costs the same copies
/// and one clear of its texture, which wgpu runs before the first write that is part of one.
/// It bounds the CPU copy alone: wgpu stages each write in a buffer of its own until the submit,
/// so the staging peak is the whole image for one written at once, and a frame's share for one that
/// streams.
const STAGED_BYTES: u32 = 1 << 20;

/// What the images that stream write in one frame, together: a copy of about a millisecond, and
/// more than a row of the widest texture a device takes. An image's first band costs more, as wgpu
/// clears the whole texture before it ([`BAND_USAGE`]). As Unity's async upload pipeline moves
/// textures within a time slice and a buffer a frame
/// ([settings](https://docs.unity3d.com/ScriptReference/QualitySettings-asyncUploadTimeSlice.html)).
pub(crate) const FRAME_SHARE_BYTES: u32 = 8 << 20;

/// What an image's texture is used for: sampled, and written by the queue.
pub(crate) const USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);

/// [`USAGE`] for a texture that fills in bands. wgpu clears a texture whole before its first partial
/// write, through a pass where it is a render target and through copies of zeros where it is not,
/// which take longer (`docs/research/2026-12-25-image-bands.md`).
pub(crate) const BAND_USAGE: wgpu::TextureUsages =
    USAGE.union(wgpu::TextureUsages::RENDER_ATTACHMENT);

impl Default for WgpuImageStore {
    fn default() -> Self {
        Self {
            attached: RefCell::default(),
            premultiply: premultiplied_bytes(),
        }
    }
}

impl WgpuImageStore {
    /// Hold textures on `gpu` from now on, bound through `binding`, the device's. The textures
    /// of an earlier device drop: every image paints nothing until its next write, but one that was
    /// streaming, which starts again where `gpu` takes its size.
    pub fn attach(&self, gpu: &Gpu, binding: TextureBinding) {
        let mut attached = self.attached.borrow_mut();
        let mut streams = attached
            .take()
            .map_or_else(VecDeque::new, |earlier| earlier.streams);
        let limit = TextureLimit::from_device(gpu.max_texture_dimension());
        streams.retain_mut(|stream| {
            stream.texture = None;
            stream.rows_written = 0;
            limit.accepts(stream.image.size()).is_ok()
        });
        *attached = Some(AttachedStore {
            gpu: gpu.clone(),
            binding,
            textures: FxHashMap::default(),
            effect_groups: EffectImageGroups::default(),
            staged: Vec::new(),
            streams,
            share: FrameShare {
                frame: None,
                left: FRAME_SHARE_BYTES,
            },
            unsubmitted_bytes: 0,
            uploads: Probe::default(),
        });
    }

    /// Note a submit of the device's queue, which takes every write before it along.
    pub(crate) fn note_submitted(&self) {
        self.attached_mut().unsubmitted_bytes = 0;
    }

    /// Note that display frame `frame` draws each set of `images`, making the group of each set
    /// first drawn, before the pass that binds them.
    pub(crate) fn ensure_effect_groups(
        &self,
        images: impl IntoIterator<Item = EffectImages>,
        frame: u64,
    ) {
        let mut attached = self.attached_mut();
        let AttachedStore {
            gpu,
            binding,
            textures,
            effect_groups,
            ..
        } = &mut *attached;
        for set in images {
            effect_groups.ensure(set, frame, || {
                let views: Option<Vec<&wgpu::TextureView>> = set
                    .ids()
                    .iter()
                    .map(|id| textures.get(id).map(|texture| &texture.held.view))
                    .collect();
                Some(binding.images_group(gpu, &views?))
            });
        }
    }

    pub fn read_effect_groups(&self) -> Ref<'_, EffectImageGroups> {
        Ref::map(self.attached(), |attached| &attached.effect_groups)
    }

    /// One borrow per render traversal, avoiding a `RefCell` probe per run.
    pub(crate) fn read(&self) -> Ref<'_, FxHashMap<TextureId, ImageTexture>> {
        Ref::map(self.attached(), |attached| &attached.textures)
    }

    fn attached(&self) -> Ref<'_, AttachedStore> {
        Ref::map(self.attached.borrow(), |attached| {
            attached.as_ref().expect(ATTACHED)
        })
    }

    fn attached_mut(&self) -> RefMut<'_, AttachedStore> {
        RefMut::map(self.attached.borrow_mut(), |attached| {
            attached.as_mut().expect(ATTACHED)
        })
    }
}

/// An empty texture at `size` and its bind group; the write that follows fills it.
fn create(
    gpu: &Gpu,
    binding: &TextureBinding,
    id: TextureId,
    size: UVec2,
    usage: wgpu::TextureUsages,
) -> ImageTexture {
    let raw_id = id.0;
    let texture_label = format!("palantir.image.texture.{raw_id:016x}");
    let bind_group_label = format!("palantir.image.texture.bind_group.{raw_id:016x}");
    let spec = TargetSpec {
        label: &texture_label,
        size,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage,
    };
    let held = ViewedTexture::new(gpu, spec);
    let bind_group = binding.texture_group(gpu, &held.view, &bind_group_label);
    ImageTexture { held, bind_group }
}

/// The rows of an image on their way to its texture.
struct RowWriter<'a> {
    gpu: &'a Gpu,
    premultiply: &'a [[u8; 256]; 256],
    staged: &'a mut Vec<SrgbaU8>,
    unsubmitted_bytes: &'a mut u64,
    uploads: &'a mut Probe<u32>,
}

impl RowWriter<'_> {
    /// Write `rows` of `image` into `texture`, which is of its size.
    fn write(&mut self, texture: &wgpu::Texture, image: &Image, rows: Range<u32>) {
        debug_assert_eq!(
            texel::size(texture),
            image.size(),
            "a write matches the texture it lands in",
        );
        self.uploads.edit(|count| *count += 1);
        // A pitch off `COPY_BYTES_PER_ROW_ALIGNMENT` is re-packed inside wgpu; padding the rows here
        // would not save that, as wgpu copies the whole into staging either way.
        let row_bytes = image.size().x * 4;
        *self.unsubmitted_bytes += u64::from(rows.end - rows.start) * u64::from(row_bytes);
        let write = |y: u32, data: &[u8]| {
            let rows = data.len() as u32 / row_bytes;
            self.gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: texel::origin(UVec2::new(0, y)),
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: Some(rows),
                },
                texel::extent(UVec2::new(image.size().x, rows)),
            );
        };
        let width = image.size().x as usize;
        let texels = |rows: &Range<u32>| {
            &image.texels()[rows.start as usize * width..rows.end as usize * width]
        };
        // Rows with no transparency are already premultiplied (scale by one), so they are written
        // as they are rather than copied into a second buffer.
        let whole = texels(&rows);
        if whole.iter().all(|texel| texel.a == u8::MAX) {
            write(rows.start, bytemuck::cast_slice(whole));
            return;
        }
        for rows in bands(image.size().x, rows) {
            premultiply_into(self.premultiply, texels(&rows), self.staged);
            write(rows.start, bytemuck::cast_slice(self.staged));
        }
    }
}

impl AttachedStore {
    /// Whether an image streams that this device can take on: a lost one takes no texels, so what
    /// it was sent would count as landed.
    fn is_streaming(&self) -> bool {
        !self.streams.is_empty() && !self.gpu.is_lost()
    }

    /// Write the bands this frame's share still has room for, the oldest image first. An image
    /// whose last band this is holds its texture from here on.
    fn pump(&mut self, premultiply: &[[u8; 256]; 256]) {
        while let Some(stream) = self.streams.front_mut() {
            let size = stream.image.size();
            let row_bytes = size.x * 4;
            let rows = (self.share.left / row_bytes).min(size.y - stream.rows_written);
            if rows == 0 {
                return;
            }
            self.share.left -= rows * row_bytes;
            let texture = stream.texture.get_or_insert_with(|| {
                create(&self.gpu, &self.binding, stream.id, size, BAND_USAGE)
            });
            let written = stream.rows_written..stream.rows_written + rows;
            stream.rows_written = written.end;
            RowWriter {
                gpu: &self.gpu,
                premultiply,
                staged: &mut self.staged,
                unsubmitted_bytes: &mut self.unsubmitted_bytes,
                uploads: &mut self.uploads,
            }
            .write(&texture.held.texture, &stream.image, written);
            if stream.rows_written == size.y {
                let landed = self.streams.pop_front().expect("the front was read");
                let texture = landed.texture.expect("its bands were written");
                self.textures.insert(landed.id, texture);
                landed
                    .generation
                    .set(landed.generation.get().wrapping_add(1));
            }
        }
    }
}

impl ImageStore for WgpuImageStore {
    fn write(&self, id: TextureId, image: &Image) -> Result<(), ImageSizeError> {
        let mut attached = self.attached_mut();
        // Registration checks the device it ran on; a later device can be smaller.
        TextureLimit::from_device(attached.gpu.max_texture_dimension()).accepts(image.size())?;
        // A write is newer than the bands still to come.
        attached.streams.retain(|stream| stream.id != id);
        let AttachedStore {
            gpu,
            binding,
            textures,
            staged,
            unsubmitted_bytes,
            uploads,
            ..
        } = &mut *attached;
        let entry = textures
            .entry(id)
            .or_insert_with(|| create(gpu, binding, id, image.size(), USAGE));
        RowWriter {
            gpu,
            premultiply: &self.premultiply,
            staged,
            unsubmitted_bytes,
            uploads,
        }
        .write(&entry.held.texture, image, 0..image.size().y);
        Ok(())
    }

    fn stream(&self, id: TextureId, image: Image, generation: Rc<Cell<u32>>) {
        let mut attached = self.attached_mut();
        attached.streams.push_back(ImageStream {
            id,
            image,
            generation,
            texture: None,
            rows_written: 0,
        });
        if attached.is_streaming() {
            attached.pump(&self.premultiply);
        }
    }

    fn open_frame(&self, frame: u64) {
        let mut attached = self.attached_mut();
        if attached.share.frame == Some(frame) {
            return;
        }
        attached.share = FrameShare {
            frame: Some(frame),
            left: FRAME_SHARE_BYTES,
        };
        if attached.gpu.is_lost() {
            return;
        }
        // Ahead of the bands, which go with this frame's own submit where it paints.
        if attached.unsubmitted_bytes > 0 {
            attached.gpu.queue.submit([]);
            attached.unsubmitted_bytes = 0;
        }
        attached.pump(&self.premultiply);
    }

    fn is_streaming(&self) -> bool {
        self.attached().is_streaming()
    }

    fn state(&self, id: TextureId, size: UVec2) -> ImageState {
        let attached = self.attached();
        if attached.textures.contains_key(&id) {
            return ImageState::Ready;
        }
        if attached.streams.iter().any(|stream| stream.id == id) {
            return ImageState::Streaming;
        }
        let limit = TextureLimit::from_device(attached.gpu.max_texture_dimension());
        if limit.accepts(size).is_ok() {
            ImageState::Lost
        } else {
            ImageState::TooLarge
        }
    }

    fn free(&self, id: TextureId) {
        let mut attached = self.attached_mut();
        attached.streams.retain(|stream| stream.id != id);
        attached.textures.remove(&id);
        attached.effect_groups.forget(id);
    }
}

/// `rows` of an image `width` texels wide, in runs that [`AttachedStore::staged`] holds.
fn bands(width: u32, rows: Range<u32>) -> impl Iterator<Item = Range<u32>> {
    let band = (STAGED_BYTES / (width * 4)).max(1);
    let end = rows.end;
    rows.step_by(band as usize)
        .map(move |start| start..(start + band).min(end))
}

/// `texels` with every color scaled by its own alpha, still sRGB-encoded: what the texture holds.
///
/// The filter runs before the shader, so texels must already carry their coverage: straight color
/// blended halfway to transparent black leaves a fringe once the shader multiplies by alpha. The
/// scale is in linear light, which the sRGB texture decodes to and the filter blends.
///
/// The caller tests the alpha, since the error needs differing neighbor alphas. The raster atlases
/// keep straight alpha because their shader reads one texel per pixel and the icon path
/// premultiplies its own taps.
fn premultiply_into(table: &[[u8; 256]; 256], texels: &[SrgbaU8], out: &mut Vec<SrgbaU8>) {
    out.clear();
    out.reserve_exact(texels.len());
    out.extend(texels.iter().map(|texel| {
        let row = &table[texel.a as usize];
        SrgbaU8 {
            r: row[texel.r as usize],
            g: row[texel.g as usize],
            b: row[texel.b as usize],
            a: texel.a,
        }
    }));
}

/// `encode(decode(value) * alpha)` for every byte pair, indexed `[alpha][value]`, so the sRGB
/// arithmetic runs 65536 times once, not per channel per texel. 64 KiB per store.
fn premultiplied_bytes() -> Box<[[u8; 256]; 256]> {
    let decoded: [f32; 256] = array::from_fn(|value| {
        RgbaF32::from(SrgbaU8 {
            r: value as u8,
            g: 0,
            b: 0,
            a: u8::MAX,
        })
        .r
    });
    let mut table: Box<[[u8; 256]; 256]> =
        vec![[0u8; 256]; 256].into_boxed_slice().try_into().unwrap();
    for (alpha, row) in table.iter_mut().enumerate() {
        let coverage = alpha as f32 / 255.0;
        for (value, out) in row.iter_mut().enumerate() {
            *out = RgbaF32 {
                r: decoded[value] * coverage,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            }
            .to_srgba8()
            .r;
        }
    }
    // Full coverage must reach the GPU as the bytes it was handed, but the
    // round trip drifts by an LSB, so the identity is stated.
    table[usize::from(u8::MAX)] = array::from_fn(|value| value as u8);
    table
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::resource::wgpu_image_store::WgpuImageStore;

    impl WgpuImageStore {
        /// Registered images resident on the GPU.
        pub(crate) fn resident(&self) -> usize {
            self.read().len()
        }

        /// The writes of an image's rows on the attached device: one for an image written whole,
        /// one a band for one that streams.
        pub(crate) fn uploads(&self) -> u32 {
            *self.attached().uploads.get()
        }

        /// What the writes since the queue's last submit staged.
        pub fn unsubmitted_bytes(&self) -> u64 {
            self.attached().unsubmitted_bytes
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::resource::texture_binding::TextureBinding;
    use crate::gpu::resource::wgpu_image_store::{
        FRAME_SHARE_BYTES, STAGED_BYTES, WgpuImageStore, bands, premultiplied_bytes,
        premultiply_into,
    };
    use crate::gpu::test_gpu;
    use glam::UVec2;
    use palantir_core::internals::image_handle;
    use palantir_core::parts::{ImageRegistry, ImageStore, ImageToken, TextureId};
    use palantir_core::{Image, ImageHandle, ImageState, RgbaF32, SrgbaU8};
    use std::rc::Rc;

    /// Must match the arithmetic over every byte pair, except full coverage,
    /// which is the identity.
    #[test]
    fn the_premultiply_table_answers_for_the_arithmetic() {
        let texels: Vec<SrgbaU8> = (0..=u8::MAX)
            .flat_map(|a| {
                (0..=u8::MAX).map(move |v| SrgbaU8 {
                    r: v,
                    g: v,
                    b: v,
                    a,
                })
            })
            .collect();
        let mut out = Vec::new();
        premultiply_into(&premultiplied_bytes(), &texels, &mut out);

        for (texel, got) in texels.iter().zip(&out) {
            let straight = RgbaF32::from(*texel);
            let want = match texel.a {
                u8::MAX => *texel,
                _ => RgbaF32 {
                    r: straight.r * straight.a,
                    g: straight.g * straight.a,
                    b: straight.b * straight.a,
                    a: straight.a,
                }
                .to_srgba8(),
            };
            assert_eq!(*got, want, "premultiplied {texel:?}");
        }
    }

    #[test]
    fn a_gpu_texture_lives_exactly_as_long_as_its_handle() {
        let gpu = test_gpu::headless_test_gpu();
        let store = Rc::new(WgpuImageStore::default());
        store.attach(&gpu, TextureBinding::new(&gpu));
        let weak = Rc::downgrade(&store);
        let registry = ImageRegistry::new(Rc::clone(&store));
        assert!(!store.read().contains_key(&TextureId(1)));

        let mut image = Image::blank(UVec2::splat(2));
        let handle = image_handle::new(TextureId(1), &image, registry.clone());
        assert_eq!(store.resident(), 1);
        let registered = store.read()[&TextureId(1)].bind_group.clone();
        assert!(!store.read().contains_key(&TextureId(2)));
        image.texels_mut().fill(SrgbaU8::hex(0x4cd3ff));
        image_handle::update(&handle, &image).unwrap();
        assert_eq!(ImageToken::of(&handle).generation(), 1);
        assert_eq!(
            store.read()[&TextureId(1)].bind_group,
            registered,
            "a write keeps the texture and its binding",
        );
        let clone = handle.clone();
        drop(handle);
        assert_eq!(store.resident(), 1, "a clone keeps the texture");
        drop(clone);
        assert_eq!(store.resident(), 0);
        assert!(!store.read().contains_key(&TextureId(1)));

        let survivor = image_handle::new(TextureId(2), &image, registry);
        let gpu = test_gpu::headless_test_gpu();
        store.attach(&gpu, TextureBinding::new(&gpu));
        assert_eq!(
            store.resident(),
            0,
            "an attach drops the textures of the old device"
        );
        assert_eq!(survivor.state(), ImageState::Lost);
        image_handle::update(&survivor, &image).unwrap();
        assert_eq!(store.resident(), 1, "a write fills the image again");
        assert_eq!(survivor.state(), ImageState::Ready);
        drop(store);
        image_handle::update(&survivor, &image).unwrap();
        assert_eq!(ImageToken::of(&survivor).generation(), 2);
        assert_eq!(weak.upgrade().unwrap().resident(), 1);
        drop(survivor);
        assert!(
            weak.upgrade().is_none(),
            "the last image handle releases a store whose other owners are gone",
        );
    }

    /// An image that streams ends with its last handle and with a write, which holds from then on:
    /// at 2048 texels wide a frame's share is 1024 rows, so 2048 rows take two.
    #[test]
    fn a_stream_ends_with_its_handle_and_with_a_write() {
        let gpu = test_gpu::headless_test_gpu();
        let store = Rc::new(WgpuImageStore::default());
        store.attach(&gpu, TextureBinding::new(&gpu));
        let registry = ImageRegistry::new(Rc::clone(&store));
        let image = Image::blank(UVec2::splat(2048));

        let dropped = image_handle::stream(TextureId(1), image.clone(), registry.clone());
        assert!(store.is_streaming());
        drop(dropped);
        assert!(!store.is_streaming());

        store.open_frame(1);
        let written = image_handle::stream(TextureId(2), image.clone(), registry);
        assert_eq!(written.state(), ImageState::Streaming);
        image_handle::update(&written, &image).unwrap();
        for frame in 2..4 {
            assert!(!store.is_streaming());
            assert_eq!(written.state(), ImageState::Ready);
            assert_eq!(
                ImageToken::of(&written).generation(),
                1,
                "the write alone counts"
            );
            store.open_frame(frame);
        }
        assert_eq!(store.resident(), 1);
    }

    /// The windows of one display frame write one share together: a row of a 4096² image is 16 KiB,
    /// so a frame writes 8 MiB / 16 KiB = 512 rows, the first as the stream begins, and a second
    /// window opening the same frame adds none.
    #[test]
    fn a_display_frame_writes_one_share_over_its_windows() {
        let gpu = test_gpu::headless_test_gpu();
        let store = Rc::new(WgpuImageStore::default());
        store.attach(&gpu, TextureBinding::new(&gpu));
        let registry = ImageRegistry::new(Rc::clone(&store));
        let written = || store.attached().streams[0].rows_written;
        let image = Image::blank(UVec2::splat(4096));
        let _image = image_handle::stream(TextureId(1), image, registry);
        assert_eq!(written(), 512);
        for (frame, rows) in [(1, 1024), (1, 1024), (2, 1536)] {
            store.open_frame(frame);
            assert_eq!(written(), rows, "frame {frame}");
        }
    }

    /// The next display frame submits what was written since the last submit, whoever wrote it: two
    /// writes of 1024 × 300 texels stage 2 · 1024 · 300 · 4 = 2,457,600 bytes, and a frame leaves
    /// none. A second window of the same display frame submits nothing, and neither does a frame of
    /// its own bands: an image of two shares keeps one staged until that frame's submit.
    #[test]
    fn the_next_display_frame_submits_what_was_written() {
        let gpu = test_gpu::headless_test_gpu();
        let store = Rc::new(WgpuImageStore::default());
        store.attach(&gpu, TextureBinding::new(&gpu));
        let image = Image::blank(UVec2::new(1024, 300));
        for _ in 0..2 {
            store.write(TextureId(1), &image).unwrap();
        }
        assert_eq!(store.unsubmitted_bytes(), 2_457_600);
        store.open_frame(1);
        assert_eq!(store.unsubmitted_bytes(), 0);
        store.write(TextureId(1), &image).unwrap();
        store.open_frame(1);
        assert_eq!(store.unsubmitted_bytes(), 1_228_800);
        store.note_submitted();
        assert_eq!(store.unsubmitted_bytes(), 0);

        store.open_frame(2);
        let registry = ImageRegistry::new(Rc::clone(&store));
        let streamed = Image::blank(UVec2::splat(2048));
        let streamed = image_handle::stream(TextureId(2), streamed, registry);
        for frame in 3..5 {
            assert_eq!(store.unsubmitted_bytes(), u64::from(FRAME_SHARE_BYTES));
            let landed = [ImageState::Streaming, ImageState::Ready][frame as usize - 3];
            assert_eq!(streamed.state(), landed);
            store.open_frame(frame);
        }
        assert_eq!(store.unsubmitted_bytes(), 0);
    }

    /// An image streamed after its device was lost, before a host attached the next, lands on that
    /// one, however small it is; one too large for the next is dropped, and says so.
    #[test]
    fn an_image_streamed_on_a_lost_device_lands_on_the_next() {
        let lost = test_gpu::isolated_headless_test_gpu();
        let store = Rc::new(WgpuImageStore::default());
        store.attach(&lost, TextureBinding::new(&lost));
        let registry = ImageRegistry::new(Rc::clone(&store));
        lost.lose();
        let [fits, wide] = [(1, 2048), (2, 4096)].map(|(id, width)| {
            let image = Image::blank(UVec2::new(width, 1));
            image_handle::stream(TextureId(id), image, registry.clone())
        });
        assert!(!store.is_streaming(), "no frame carries it on");
        let states = || [&fits, &wide].map(ImageHandle::state);
        assert_eq!(states(), [ImageState::Streaming; 2]);

        let next = test_gpu::isolated_headless_test_gpu_capped(2048);
        store.attach(&next, TextureBinding::new(&next));
        assert!(store.is_streaming());
        assert_eq!(states(), [ImageState::Streaming, ImageState::TooLarge]);
        store.open_frame(1);
        assert_eq!(states(), [ImageState::Ready, ImageState::TooLarge]);
        assert!(!store.is_streaming());

        let larger = test_gpu::headless_test_gpu();
        store.attach(&larger, TextureBinding::new(&larger));
        assert_eq!(
            states(),
            [ImageState::Lost; 2],
            "both fit, and neither streams"
        );
    }

    /// A translucent image is premultiplied and written a band of rows at a time, so the staging
    /// never holds more than one: 1024 × 300 texels are 1.2 MiB, in bands of
    /// `2^20 / 4096 = 256` rows; a 16 384-wide image takes `2^20 / 65 536 = 16` rows a band, and an
    /// image under one band writes in one.
    #[test]
    fn a_translucent_image_writes_in_bands_of_the_staging() {
        let bands = |w, h| bands(w, 0..h).collect::<Vec<_>>();
        assert_eq!(bands(1024, 300), [0..256, 256..300]);
        assert_eq!(bands(16384, 40), [0..16, 16..32, 32..40]);
        assert_eq!(bands(8, 8).len(), 1, "one band");
        assert_eq!(bands(8, 8).first(), Some(&(0..8)));
        let part = super::bands(1024, 100..400).collect::<Vec<_>>();
        assert_eq!(part, [100..356, 356..400], "a band from its own first row");

        let gpu = test_gpu::headless_test_gpu();
        let store = WgpuImageStore::default();
        store.attach(&gpu, TextureBinding::new(&gpu));
        let mut image = Image::blank(UVec2::new(1024, 300));
        image.texels_mut().fill(SrgbaU8 {
            a: 128,
            ..SrgbaU8::hex(0x4cd3ff)
        });
        store.write(TextureId(1), &image).unwrap();
        let staged = store.attached().staged.capacity() * 4;
        assert!(staged <= STAGED_BYTES as usize, "{staged} bytes staged");
    }
}
