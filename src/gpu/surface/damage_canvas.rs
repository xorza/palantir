//! [`DamageCanvas`]: the small color target a partial frame paints its damage into on a device
//! whose pass loads and stores every tile of its attachments
//! ([`PassTraffic::WholeTarget`](crate::gpu::device::pass_traffic::PassTraffic::WholeTarget)).

use crate::gpu::device::gpu::Gpu;
use crate::gpu::texel;
use crate::gpu::texel::TargetSpec;
use crate::primitives::geometry::urect::URect;
use glam::UVec2;

/// The side a canvas's rect and its size snap out to: the largest tile V3D and Mali use, so the
/// rect's tiles are whole on either.
const TILE: u32 = 64;

/// A color target of the [size class](Self::class) of the damage a partial frame repaints. The
/// frame paints into it from a clear, as a whole frame paints the backbuffer, then copies each
/// damage rect into the backbuffer: such a device's pass then loads nothing and stores the canvas
/// alone, where a pass on the backbuffer loads and stores the whole surface.
#[derive(Debug)]
pub(crate) struct DamageCanvas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl DamageCanvas {
    pub(crate) fn new(gpu: &Gpu, format: wgpu::TextureFormat, size: UVec2) -> Self {
        let texture = TargetSpec {
            label: "palantir.renderer.damage_canvas",
            size,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        }
        .texture(gpu);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }

    /// The surface rect a partial frame of `damage` paints through a canvas on `surface`: the
    /// damage's bounds out to whole [`TILE`]s, inside the surface. `None` where the canvas would
    /// hold more than half the surface, as its store and copies then cost about what a backbuffer
    /// pass does.
    pub(crate) fn rect(damage: URect, surface: UVec2) -> Option<URect> {
        let min = damage.min / TILE * TILE;
        let max = damage.max().map(|side| side.div_ceil(TILE) * TILE);
        let rect = URect::from_min_max(min, max.min(surface));
        (rect.area() * 2 <= u64::from(surface.x) * u64::from(surface.y)).then_some(rect)
    }

    /// The size of the canvas that holds `rect`: each side out to a whole number of steps, a
    /// [`TILE`] or an eighth of the power of two below the side, whichever is more, inside the
    /// surface. So the damage of a run of frames shares a few canvases, and a side is at most an
    /// eighth past the rect's once that passes 512 px, as jemalloc spaces its size classes, four to
    /// a doubling, to bound what they waste ([jemalloc](https://jemalloc.net/jemalloc.3.html)).
    /// Refused: the power of two itself, at which a third of a surface took nearly all of it.
    /// Cost: damage that grows from frame to frame makes a new canvas at every step it passes.
    pub(crate) fn class(rect: URect, surface: UVec2) -> UVec2 {
        let side = |side: u32| {
            let step = (side.max(1).next_power_of_two() / 16).max(TILE);
            side.next_multiple_of(step)
        };
        UVec2::new(side(rect.size.x), side(rect.size.y))
            .min(surface)
            .max(rect.size)
    }

    /// Copy the canvas's pixels of `rect`, a surface rect, into `backbuffer` at `rect`, for a
    /// canvas whose pixel 0 is the surface's `origin`.
    pub(crate) fn copy_into(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        backbuffer: &wgpu::Texture,
        rect: URect,
        origin: UVec2,
    ) {
        let at = rect.min - origin;
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: texel::origin(at),
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: backbuffer,
                mip_level: 0,
                origin: texel::origin(rect.min),
                aspect: wgpu::TextureAspect::All,
            },
            texel::extent(rect.size),
        );
    }

    pub(crate) fn fits(&self, size: UVec2, format: wgpu::TextureFormat) -> bool {
        texel::size(&self.texture) == size && self.texture.format() == format
    }

    pub(crate) const fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    pub(crate) const fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::surface::damage_canvas::DamageCanvas;
    use crate::primitives::geometry::urect::URect;
    use glam::UVec2;

    /// The damage (100, 70) + 30 × 20 snaps out to (64, 64)..(192, 128), 128 × 64 of a
    /// 2560 × 1440 surface, whose class is 128 × 64. Damage at the surface's corner snaps inside
    /// it: (2550, 1430) + 10 × 10 to (2496, 1408)..(2560, 1440), 64 × 32, in a class of 64 × 64.
    /// A canvas past half the surface paints none: 1920 × 1080 snaps to 1920 × 1088, 57 %. A
    /// 300 × 40 rect snaps to 320 × 64, its own class, as a step is one tile up to 512 px. Past it
    /// a step is an eighth of the power of two below: 1088 lies between 1024 and 2048, whose step
    /// is 128, so 1088 × 576 takes 1152 × 576, and 1100 px of a 1100 px surface stay 1100.
    #[test]
    fn a_canvas_holds_the_damage_out_to_whole_tiles() {
        let surface = UVec2::new(2560, 1440);
        let rect = DamageCanvas::rect(URect::new(100, 70, 30, 20), surface).unwrap();
        assert_eq!(rect, URect::new(64, 64, 128, 64));
        assert_eq!(DamageCanvas::class(rect, surface), UVec2::new(128, 64));
        let corner = DamageCanvas::rect(URect::new(2550, 1430, 10, 10), surface).unwrap();
        assert_eq!(corner, URect::new(2496, 1408, 64, 32));
        assert_eq!(DamageCanvas::class(corner, surface), UVec2::new(64, 64));
        assert_eq!(
            DamageCanvas::rect(URect::new(0, 0, 1920, 1080), surface),
            None
        );
        let wide = DamageCanvas::rect(URect::new(0, 0, 300, 40), surface).unwrap();
        assert_eq!(wide, URect::new(0, 0, 320, 64));
        assert_eq!(DamageCanvas::class(wide, surface), UVec2::new(320, 64));
        let third = URect::new(0, 0, 1088, 576);
        assert_eq!(DamageCanvas::class(third, surface), UVec2::new(1152, 576));
        let narrow = URect::new(0, 0, 1100, 576);
        assert_eq!(
            DamageCanvas::class(narrow, UVec2::new(1100, 1440)),
            UVec2::new(1100, 576)
        );
    }
}
