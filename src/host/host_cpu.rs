//! [`HostCpu`]: the half of a host's composition root that needs no device.

use std::mem;

use crate::effect::effect_registry::EffectRegistry;
use crate::gpu::render_owner_id::RenderOwners;
use crate::host::host_device::HostDevice;
use crate::host::host_options::HostOptions;
use crate::host::system_preferences::SystemPreferences;
use crate::image_registry::ImageRegistry;
use crate::image_registry::texture_limit::TextureLimit;
use crate::renderer::frontend::Frontend;
use crate::text::shaper::TextShaper;
use crate::ui::host_facts::HostFacts;
use crate::ui::resources::UiResources;
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_frames::frame_spec::FrameSpec;
use crate::ui::window_frames::presenter::paint_ctx::PaintCtx;
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use crate::ui::window_frames::window_spec::WindowSpec;
use crate::window::waker::Waker;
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
    /// What each window is told, as it opens and as they move.
    pub(super) facts: HostFacts,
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
        let mut cpu = Self {
            resources,
            frontend: Frontend::new(),
            facts: HostFacts {
                pixel_snap: options.pixel_snap,
                loop_policy: options.loop_policy,
                ..HostFacts::default()
            },
            render_owners: RenderOwners::default(),
        };
        let _ = cpu.report(preferences);
        cpu
    }

    /// Take up what the system reports. The facts where they moved, for the host to tell each window.
    /// An absent scheme is an answer; an unreported double-click time keeps the one held.
    pub(super) fn report(&mut self, preferences: SystemPreferences) -> Option<HostFacts> {
        let SystemPreferences {
            color_scheme,
            double_click,
            reductions,
        } = preferences;
        let facts = HostFacts {
            color_scheme,
            reductions,
            double_click: double_click.unwrap_or(self.facts.double_click),
            ..self.facts
        };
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
    use crate::host::system_preferences::SystemPreferences;
    use crate::primitives::reduction::{Reduction, Reductions};
    use crate::text::font_scope::FontScope;
    use crate::theme::color_scheme::ColorScheme;
    use crate::ui::host_facts::HostFacts;
    use crate::ui::loop_policy::LoopPolicy;
    use crate::ui::resources::UiResources;
    use std::time::Duration;

    /// A report moves the facts once and the same one again not at all, whichever of them it moves.
    /// The scheme, the motion, the transparency and the power are always taken, an absent scheme
    /// included, and a double-click time only when one came. What the builder set stays.
    #[test]
    fn a_report_moves_each_fact_once_and_keeps_an_unreported_double_click_time() {
        let options = HostOptions {
            pixel_snap: false,
            loop_policy: LoopPolicy::Log,
            ..HostOptions::new(FontScope::Bundled)
        };
        let resources = UiResources::isolated_mono();
        let mut cpu = HostCpu::over(resources, &options, SystemPreferences::NONE);
        let opened = HostFacts {
            pixel_snap: false,
            loop_policy: LoopPolicy::Log,
            ..HostFacts::default()
        };
        assert_eq!(cpu.facts, opened);

        let ms = Duration::from_millis;
        let none = SystemPreferences::NONE;
        let motion = Reductions {
            motion: Reduction::Reduced,
            ..Reductions::NONE
        };
        let power = Reductions {
            power: Reduction::Reduced,
            ..Reductions::NONE
        };
        let quick = HostFacts {
            double_click: ms(250),
            ..opened
        };
        for (step, report, want) in [
            (
                "a scheme",
                SystemPreferences {
                    color_scheme: Some(ColorScheme::Light),
                    ..none
                },
                HostFacts {
                    color_scheme: Some(ColorScheme::Light),
                    ..opened
                },
            ),
            (
                "a time, and no scheme",
                SystemPreferences {
                    double_click: Some(ms(250)),
                    ..none
                },
                quick,
            ),
            (
                "motion, and no time",
                SystemPreferences {
                    reductions: motion,
                    ..none
                },
                HostFacts {
                    reductions: motion,
                    ..quick
                },
            ),
            (
                "power in place of motion",
                SystemPreferences {
                    reductions: power,
                    ..none
                },
                HostFacts {
                    reductions: power,
                    ..quick
                },
            ),
            ("nothing", none, quick),
        ] {
            assert_eq!(cpu.report(report), Some(want), "{step}");
            assert_eq!(cpu.report(report), None, "{step}, again");
            assert_eq!(cpu.facts, want, "{step}");
        }
    }
}
