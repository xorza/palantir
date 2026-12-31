//! Headless wgpu device, one-frame render and texture readback into an `Image`.

use std::convert::Infallible;

use palantir::glam::UVec2;
use palantir::internals;
use palantir::internals::{OwnedTarget, TargetSpec, TestGpu, headless_test_gpu};
use palantir::wgpu;
use palantir::{
    ColorScheme, DebugOverlayConfig, FramePaint, Image, OffscreenHost, OffscreenTime, Palette,
    Preference, RgbaF32, SystemScale, TextShaper, Ui,
};

use crate::fixtures::DARK_BG;
use crate::theme;

/// The dark fixture theme's palette, hue-coded so a wrong rung shows as a hue in the diff: the
/// theme's every color is a role of it, and a scene and a showcase page's kit take it beside the
/// theme.
pub(crate) const FIXTURE_PALETTE: Palette = Palette {
    text: RgbaF32::hex(0xf2f2f2),
    text_muted: RgbaF32::hex(0x9ad2a0),
    text_disabled: RgbaF32::hex(0xd9a05e),
    window_bg: RgbaF32::hex(0x14141a),
    surround: RgbaF32::hex(0x3a1a14),
    element: RgbaF32::hex(0x2e1f38),
    element_mid: RgbaF32::hex(0x1e4048),
    element_strong: RgbaF32::hex(0x3d4f1e),
    border_focused: RgbaF32::hex(0x2f6fd0),
    accent: RgbaF32::hex(0xd23f7a),
    on_accent: RgbaF32::hex(0x14141a),
    shadow: RgbaF32::BLACK.with_alpha(128.0 / 255.0),
};

/// The light fixture theme's palette: neutral grounds and inks under an amber accent.
pub(crate) const LIGHT_FIXTURE_PALETTE: Palette = Palette {
    text: RgbaF32::hex(0x3d4248),
    text_muted: RgbaF32::hex(0x5f6873),
    text_disabled: RgbaF32::hex(0x9aa1aa),
    window_bg: RgbaF32::hex(0xfcfcfc),
    surround: RgbaF32::hex(0xeff1f3),
    element: RgbaF32::hex(0xffffff),
    element_mid: RgbaF32::hex(0xe4e6e8),
    element_strong: RgbaF32::hex(0xd9dbdd),
    border_focused: RgbaF32::hex(0xa66509),
    accent: RgbaF32::hex(0xa66509),
    on_accent: RgbaF32::hex(0xffffff),
    shadow: RgbaF32::BLACK.with_alpha(36.0 / 255.0),
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[derive(Debug)]
pub(crate) struct Capture {
    pub(crate) image: Image,
    /// How the frame repainted the target; check it before trusting pixels from a repeat render, which skips and copies the backbuffer.
    pub(crate) paint: FramePaint,
}

/// A headless host plus the surface every frame renders at; settings persist until changed.
#[derive(Debug)]
pub(crate) struct VisualRig<A = Infallible> {
    pub(crate) host: OffscreenHost<A>,
    gpu: TestGpu,
    target_usages: wgpu::TextureUsages,
    /// The surface, in physical px, which each fixture names: none is right for every one.
    physical: UVec2,
    scale: SystemScale,
    clear: RgbaF32,
    format: wgpu::TextureFormat,
}

impl VisualRig {
    /// A rig rendering at `physical` px.
    pub(crate) fn new(physical: UVec2) -> Self {
        Self::raise(physical, true)
    }

    /// [`Self::new`], its shapes landing off the pixel grid where they were authored.
    pub(crate) fn unsnapped(physical: UVec2) -> Self {
        Self::raise(physical, false)
    }
}

impl<A: 'static> VisualRig<A> {
    /// [`VisualRig::new`], for a scene whose rows give an `A`.
    pub(crate) fn acting(physical: UVec2) -> Self {
        Self::raise(physical, true)
    }

    fn raise(physical: UVec2, pixel_snap: bool) -> Self {
        let gpu = headless_test_gpu();
        // A fixed clock makes goldens reproducible (the spinner at angle 0).
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::new())
            .pixel_snap(pixel_snap)
            .time(OffscreenTime::Manual)
            .actions()
            .build();
        // Pinned, so neither the system's report nor `ColorScheme::FALLBACK` picks the scheme.
        host.edit_settings(|settings| {
            settings.preferences.color_scheme = Preference::Fixed(ColorScheme::Dark);
        });
        for scheme in [ColorScheme::Dark, ColorScheme::Light] {
            host.set_scheme_theme(scheme, theme::fixture(scheme))
                .unwrap();
        }

        Self {
            host,
            gpu,
            target_usages: OwnedTarget::USAGES,
            physical,
            scale: SystemScale::ONE,
            clear: DARK_BG,
            format: FORMAT,
        }
    }

    /// Render as a GLES swapchain image would: the backbuffer is drawn, not copied.
    pub(crate) const fn without_copy_dst(mut self) -> Self {
        self.target_usages = NO_COPY_DST_USAGES;
        self
    }

    pub(crate) const fn size(&mut self, physical: UVec2) -> &mut Self {
        self.physical = physical;
        self
    }

    pub(crate) const fn scale(&mut self, scale: SystemScale) -> &mut Self {
        self.scale = scale;
        self
    }

    pub(crate) const fn clear(&mut self, clear: RgbaF32) -> &mut Self {
        self.clear = clear;
        self
    }

    /// The target format, `Rgba8UnormSrgb` until set; pixels come back in RGBA order either way.
    pub(crate) const fn format(&mut self, format: wgpu::TextureFormat) -> &mut Self {
        self.format = format;
        self
    }

    /// The scheme every following frame shows, [`ColorScheme::Dark`] until set.
    pub(crate) fn color_scheme(&mut self, scheme: ColorScheme) -> &mut Self {
        self.host.edit_settings(|settings| {
            settings.preferences.color_scheme = Preference::Fixed(scheme);
        });
        self
    }

    /// The debug overlay every following frame draws, until set again.
    pub(crate) fn overlay(&mut self, overlay: DebugOverlayConfig) -> &mut Self {
        self.host
            .edit_settings(|settings| settings.debug_overlay = overlay);
        self
    }

    /// Render one frame of `scene` into a fresh target and read it back.
    pub(crate) fn frame(&mut self, mut scene: impl FnMut(&mut Ui<A>)) -> Capture {
        let physical = self.physical;
        let target = OwnedTarget::new(
            &self.gpu,
            TargetSpec {
                label: "palantir.visual_test.target",
                size: physical,
                format: self.format,
                usage: self.target_usages,
            },
        );

        self.host.set_window_bg(self.clear);
        let report = self
            .host
            .set_system_scale(self.scale)
            .frame(target.as_target(), &mut internals::recorded_app(&mut scene));

        let image = target.read_back();
        Capture {
            image,
            paint: report.paint,
        }
    }

    /// `n` discarded frames of `scene`, for state that builds over several.
    pub(crate) fn prime(&mut self, n: u32, mut scene: impl FnMut(&mut Ui<A>)) -> &mut Self {
        for _ in 0..n {
            self.frame(&mut scene);
        }
        self
    }

    pub(crate) fn settled_frame(&mut self, n: u32, mut scene: impl FnMut(&mut Ui<A>)) -> Capture {
        self.prime(n, &mut scene);
        self.frame(scene)
    }
}

/// A GLES swapchain image: the default framebuffer, so nothing can be copied onto it; `COPY_SRC` is the rig's, for readback.
const NO_COPY_DST_USAGES: wgpu::TextureUsages =
    OwnedTarget::USAGES.difference(wgpu::TextureUsages::COPY_DST);
