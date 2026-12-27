//! [`HostCpu`]: the half of a host's composition root that needs no device.

use crate::effect::effect_registry::EffectRegistry;
use crate::gpu::render_owner_id::RenderOwners;
use crate::host::host_device::HostDevice;
use crate::host::host_options::HostOptions;
use crate::host::system_preferences::SystemPreferences;
use crate::image_registry::ImageRegistry;
use crate::image_registry::texture_limit::TextureLimit;
use crate::renderer::frontend::Frontend;
use crate::text::shaper::TextShaper;
use crate::ui::resources::UiResources;
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_frames::frame_spec::FrameSpec;
use crate::ui::window_frames::presenter::paint_ctx::PaintCtx;
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use crate::ui::window_frames::window_spec::WindowSpec;
use crate::window::window_token::WindowToken;

/// The [`UiResources`] every window of a host shares, and the one CPU [`Frontend`] each frame
/// composes through. A host that paints pairs it with a [`HostDevice`] in a
/// [`HostCore`](crate::host::host_core::HostCore); a harness below
/// [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu) holds it alone. Refused: one core with an
/// optional device half, which every host that always paints would unwrap.
#[derive(Debug)]
pub(super) struct HostCpu {
    pub(super) resources: UiResources,
    pub(super) frontend: Frontend,
    /// Where each window [`Self::open`] opens takes its render owner.
    render_owners: RenderOwners,
}

impl HostCpu {
    /// The core of a host that paints nothing, over `shaper`. Its images go nowhere and its
    /// recorders read no texture ceiling, as no device holds them.
    pub(super) fn new(
        options: &HostOptions,
        shaper: TextShaper,
        preferences: SystemPreferences,
    ) -> Self {
        Self::over(
            UiResources::new(
                shaper,
                options.clipboard(),
                ImageRegistry::default(),
                EffectRegistry::default(),
            ),
            options,
            preferences,
        )
    }

    /// The core over `resources`, which other cores may share, under the system's `preferences`: a
    /// window opens in what they say, so its `Ui` answers them before any frame.
    pub(super) fn over(
        resources: UiResources,
        options: &HostOptions,
        preferences: SystemPreferences,
    ) -> Self {
        let frontend = Frontend::new();
        resources.settings().set_pixel_snap(options.pixel_snap);
        resources.settings().set_loop_policy(options.loop_policy);
        let _ = preferences.apply(&resources);
        Self {
            resources,
            frontend,
            render_owners: RenderOwners::default(),
        }
    }

    /// The CPU side of a device attach, at startup and after a loss alike: the recorders and the
    /// frontend note the device's `texture_limit`.
    pub(super) fn attach_device(&mut self, texture_limit: TextureLimit) {
        self.resources.attach_device(texture_limit);
        self.frontend.attach_device(texture_limit);
    }

    /// What a frame that paints on `device` borrows of the host.
    pub(super) const fn paint_ctx<'f, 'b>(
        &'f mut self,
        device: &'b mut HostDevice,
    ) -> PaintCtx<'f, 'b> {
        PaintCtx {
            frontend: &mut self.frontend,
            backend: &mut device.backend,
        }
    }

    /// The frames of the window `token`, presenting by `strategy` and opening at `opens_at`
    /// ([`WindowSpec::opens_at`]), with no render stream: a host that paints gives it one
    /// ([`HostCore::open`](crate::host::host_core::HostCore::open)).
    pub(super) fn open<A>(
        &mut self,
        token: WindowToken,
        strategy: PresentStrategy,
        opens_at: Option<FrameSpec>,
    ) -> WindowFrames<A> {
        let spec = WindowSpec {
            token,
            owner: self.render_owners.reserve(),
            strategy,
            opens_at,
        };
        WindowFrames::new(spec, &self.resources)
    }
}
