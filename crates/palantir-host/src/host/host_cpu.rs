//! [`HostCpu`]: the half of a host's composition root that needs no device.

use std::mem;

use crate::host::host_device::HostDevice;
use crate::host::host_options::HostOptions;
use crate::host::window_frames::WindowFrames;
use crate::host::window_frames::frame_spec::FrameSpec;
use crate::host::window_frames::presenter::paint_ctx::PaintCtx;
use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
use crate::host::window_frames::window_spec::WindowSpec;
use palantir_core::parts::{EffectRegistry, HostFacts, ImageRegistry, TextureLimit, UiResources};
use palantir_core::{TextShaper, Waker, WindowToken};
use palantir_render::parts::{Frontend, RenderOwners};

/// The [`UiResources`] every window of a host shares, and the one CPU [`Frontend`] each frame
/// composes through. A host that paints pairs it with a [`HostDevice`] in a
/// [`HostCore`](crate::host::host_core::HostCore); a harness below
/// [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu) holds it alone. Refused: one core with an
/// optional device half, which every host that always paints would unwrap.
#[derive(Debug)]
pub(super) struct HostCpu {
    pub(super) resources: UiResources,
    pub(super) frontend: Frontend,
    /// What each window is told, as it opens and as they move. Private, as the windows hold copies
    /// that [`Self::set_facts`] has the host refresh.
    facts: HostFacts,
    /// Where each window [`Self::open`] opens takes its render owner.
    render_owners: RenderOwners,
}

impl HostCpu {
    /// The core of a host that paints nothing, over `shaper`. Its images go nowhere and its
    /// recorders read no texture ceiling, as no device holds them.
    pub(super) fn new(options: &HostOptions, shaper: TextShaper) -> Self {
        Self::over(
            UiResources::new(
                shaper,
                options.clipboard(),
                ImageRegistry::default(),
                EffectRegistry::default(),
            ),
            options,
        )
    }

    /// The core over `resources`, which other cores may share.
    pub(super) fn over(resources: UiResources, options: &HostOptions) -> Self {
        Self {
            resources,
            frontend: Frontend::default(),
            facts: options.facts,
            render_owners: RenderOwners::default(),
        }
    }

    /// What each window is told.
    pub(super) const fn facts(&self) -> HostFacts {
        self.facts
    }

    /// Take up `facts`, and answer them where they moved, for the host to tell each open window:
    /// the one way the system's settings reach a window past its opening. Refused: a headless host
    /// writing each setting through a door of its own beside the winit host's, two routes that
    /// drifted, the double-click time reaching only one.
    pub(super) fn set_facts(&mut self, facts: HostFacts) -> Option<HostFacts> {
        (mem::replace(&mut self.facts, facts) != facts).then_some(facts)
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
    /// ([`WindowSpec::opens_at`]), with no render stream: a host that paints
    /// [attaches](WindowFrames::attach) its device's.
    pub(super) fn open<A: 'static>(
        &mut self,
        token: WindowToken,
        strategy: PresentStrategy,
        opens_at: Option<FrameSpec>,
        waker: Waker,
    ) -> WindowFrames<A> {
        let spec = WindowSpec {
            token,
            owner: self.render_owners.reserve(),
            strategy,
            opens_at,
            facts: self.facts,
            waker,
        };
        WindowFrames::new(spec, &self.resources)
    }
}

#[cfg(test)]
mod tests {
    use crate::host::host_cpu::HostCpu;
    use crate::host::host_options::HostOptions;
    use palantir_core::parts::{HostFacts, UiResources};
    use palantir_core::{ColorScheme, FontScope, LoopPolicy, Reductions};
    use std::time::Duration;

    /// A host starts from its builder's facts, and a fact that moves is told once, whichever it is.
    #[test]
    fn each_fact_that_moves_is_told_once() {
        let opened = HostFacts {
            pixel_snap: false,
            ..HostFacts::default()
        };
        let options = HostOptions {
            facts: opened,
            ..HostOptions::new(FontScope::Bundled)
        };
        let mut cpu = HostCpu::over(UiResources::isolated_mono(), &options);
        assert_eq!(cpu.facts(), opened);
        assert_eq!(cpu.set_facts(opened), None);
        let moves: [fn(&mut HostFacts); 5] = [
            |facts| facts.color_scheme = Some(ColorScheme::Light),
            |facts| facts.reductions = Reductions::ALL,
            |facts| facts.double_click = Duration::from_millis(250),
            |facts| facts.pixel_snap = true,
            |facts| facts.loop_policy = LoopPolicy::Log,
        ];
        for (step, edit) in moves.into_iter().enumerate() {
            let mut facts = cpu.facts();
            edit(&mut facts);
            assert_eq!(cpu.set_facts(facts), Some(facts), "{step}");
            assert_eq!(cpu.set_facts(facts), None, "{step}, again");
            assert_eq!(cpu.facts(), facts, "{step}");
        }
    }
}
