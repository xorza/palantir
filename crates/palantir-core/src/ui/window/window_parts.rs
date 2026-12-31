//! [`WindowParts`]: what a window holds, for palantir's own crates.

use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::display::frame_stamp::FrameStamp;
use crate::input::Input;
use crate::input::listens::PressRules;
use crate::primitives::identity::widget_id::WidgetId;
use crate::theme::theme_slots::ThemeSlot;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::host_facts::HostFacts;
use crate::ui::resources::UiResources;
use crate::ui::window::Window;
use crate::ui::window::memory::Memory;
use crate::ui::window::window_clock::WindowClock;
use crate::ui::window::window_look::WindowLook;
use crate::ui::window_settings::WindowSettings;
use crate::window::ime_area::{ImeArea, ImeRequest};
use crate::window::record_levels::RecordLevels;
use crate::window::waker::Waker;
use crate::window::window_place::WindowPlace;
use crate::window::window_token::WindowToken;

/// What a [`Window`] holds: the insides that only palantir's crates reach.
#[derive(Debug)]
pub struct WindowParts {
    pub(crate) token: WindowToken,
    pub look: WindowLook,
    pub memory: Memory,
    pub resources: UiResources,
    pub input: Input,
    pub clock: WindowClock,
    /// As the host last told them.
    pub facts: HostFacts,
    /// Where the host last said it sits.
    pub place: WindowPlace,
    pub(crate) levels: RecordLevels,
    /// The latest GPU timing sample, published by the backend on each submit. Boxed, as the sample
    /// is cold (`internals::hot_struct_sizes`).
    pub gpu_pass_stats: Box<GpuPassStats>,
    /// Asks this window's host for a frame from any thread.
    pub(crate) waker: Waker,
}

impl WindowParts {
    pub fn open(
        token: WindowToken,
        resources: UiResources,
        facts: HostFacts,
        waker: Waker,
    ) -> Window {
        let parts = Self {
            token,
            look: WindowLook::new(&facts),
            memory: Memory::default(),
            resources,
            input: Input::new(),
            clock: WindowClock::default(),
            facts,
            place: WindowPlace::default(),
            levels: RecordLevels::default(),
            gpu_pass_stats: Box::default(),
            waker,
        };
        Window { parts }
    }

    #[inline]
    pub const fn of(window: &Window) -> &Self {
        &window.parts
    }

    #[inline]
    pub const fn of_mut(window: &mut Window) -> &mut Self {
        &mut window.parts
    }

    /// Have the window follow `settings`, as its record says them, ahead of its widgets.
    /// Returns whether what the window shows moved.
    pub fn apply_settings(&mut self, settings: WindowSettings) -> bool {
        let scale = settings.user_scale;
        let moved = self.look.set(settings, &self.facts, &self.clock);
        self.clock.set_user_scale(scale);
        moved
    }

    /// Open the frame `stamp` describes, `shown_again` where the window showed none since its last
    /// one: the clock and the look move on to its time.
    pub fn open_frame(&mut self, stamp: FrameStamp, shown_again: bool) {
        self.clock.open(stamp, shown_again);
        self.look.follow(&self.facts, &self.clock);
    }

    /// Close the frame, which `processing` ran.
    pub const fn close_frame(&mut self, processing: FrameProcessing) {
        self.clock.close(processing);
    }

    /// Ask for the effects and materials that the themes set, and the parts learned, since the last
    /// call name.
    pub fn want_effects(&mut self) {
        let Some(themes) = self.look.theme.take_replaced() else {
            return;
        };
        let effects = self.resources.effects();
        for theme in themes {
            theme.each_slot(&mut |slot| match slot {
                ThemeSlot::Press(press) => effects.want(press.effect),
                ThemeSlot::Material(material) => effects.want_material(material.effect),
                ThemeSlot::Style(_) | ThemeSlot::Overrides(_) | ThemeSlot::Size(_) => {}
            });
        }
    }

    /// What the last record said of its window.
    pub const fn settings(&self) -> &WindowSettings {
        &self.look.settings
    }

    /// What a press goes by now.
    pub const fn press_rules(&self) -> PressRules {
        PressRules {
            double_click: self.facts.double_click,
            focus_policy: self.look.settings.focus_policy,
        }
    }

    /// Whether `id` is `ancestor` or a widget in it.
    pub(crate) fn is_in(&self, id: WidgetId, ancestor: WidgetId) -> bool {
        id == ancestor || self.input.arranged.cascade.is_within(id, ancestor)
    }

    /// [`Window::ime_area`], with the widget that asked.
    pub fn placed_ime_area(&self) -> Option<ImeArea> {
        let ImeRequest { owner, part, caret } = self.levels.ime?;
        if !self.is_in(part, owner) {
            return None;
        }
        let rect = self.input.arranged.on_surface(part, caret)?;
        Some(ImeArea { owner, rect })
    }
}
