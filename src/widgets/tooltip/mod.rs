//! The hover tooltip: the widget, its per-trigger hover clock, and the app-global
//! state letting a second tooltip skip the delay.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerEvent;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::watch::PointerWake;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::text_input::TextInput;
use crate::scene::layer::Layer;
use crate::text::wrap::TextWrap;
use crate::theme::tooltip::TooltipTheme;
use crate::ui::Ui;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::overlay_scope::{Barrier, OverlayScope, OverlaySpec};
use crate::widget_core::widget::{MaterialBox, Widget};
use crate::widgets::text::Text;
use std::rc::Rc;
use std::time::Duration;

/// Per-trigger state; times are Ui-time, immune to the `MAX_ANIMATION_DT` clamp on idle wakes.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
enum TooltipState {
    #[default]
    Idle,
    /// The pointer rests on the trigger since `since`, and the delay is not over.
    Hovering {
        since: Duration,
    },
    Visible,
    /// A press or Escape hid the bubble, which stays hidden until the pointer leaves, as Qt's,
    /// Win32's and a browser's `title` tooltips hide on a press, and WCAG 1.4.13 asks a tooltip
    /// to dismiss without a pointer move.
    Dismissed,
}

/// The last tooltip of the app, on show or gone, which lets the next one skip its delay. A visible
/// bubble asks for no frame, so the time counts from the frame that hides it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LastTooltip {
    /// The one on this trigger, as long as its row says so: a trigger that left the tree shows
    /// none.
    Shown(WidgetId),
    HiddenAt(Duration),
}

impl LastTooltip {
    /// Whether a tooltip reached at `now` shows at once, within `warmup` of the last.
    fn warms(ui: &Ui, now: Duration, warmup: Duration) -> bool {
        match ui.singleton::<Self>() {
            None => false,
            Some(&Self::HiddenAt(at)) => now.saturating_sub(at) < warmup,
            Some(&Self::Shown(trigger)) => {
                !warmup.is_zero()
                    && ui
                        .state::<TooltipState>(trigger)
                        .is_some_and(|state| *state == TooltipState::Visible)
            }
        }
    }
}

/// Hover-driven text bubble attached to a trigger widget, recorded into [`Layer::Tooltip`] after
/// the pointer rests for the theme's delay; the theme's warmup keeps later tooltips instant.
///
/// ```
/// # use palantir::{Button, Tooltip, Ui};
/// # fn demo(ui: &mut Ui) {
/// let r = Button::new().label("Save").show(ui);
/// Tooltip::on(&r, "Persist changes (Ctrl+S)").show(ui);
/// # }
/// ```
///
/// Pointer-driven only, and skipped on disabled triggers unless `.when_disabled(true)`.
/// Implements [`Configure`]; the bubble's id defaults to [`Self::bubble_id`] of the trigger's.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Tooltip<'a> {
    trigger: Response,
    label: TextInput<'a>,
    delay: Option<Duration>,
    when_disabled: bool,
    widget: Widget,
    chrome: Option<Chrome>,
    style: Option<&'a TooltipTheme>,
}

impl<'a> Tooltip<'a> {
    /// Attach a tooltip showing `text` to `trigger`. An empty `text` records no bubble.
    #[track_caller]
    pub fn on(trigger: &Response, text: impl Into<TextInput<'a>>) -> Self {
        // The bubble must never claim hover, or it would shadow its trigger.
        let widget = Widget::vstack().sense(Sense::NONE);
        Self {
            trigger: *trigger,
            label: text.into(),
            delay: None,
            when_disabled: false,
            widget,
            chrome: None,
            style: None,
        }
    }

    /// Per-instance override of [`Theme::tooltip`](crate::Theme::tooltip).
    pub fn style(mut self, s: impl Into<Option<&'a TooltipTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Override the delay; falls back to the theme's.
    pub const fn delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    /// Allow the tooltip on disabled triggers. Off by default.
    pub const fn when_disabled(mut self, when_disabled: bool) -> Self {
        self.when_disabled = when_disabled;
        self
    }

    /// Tick the hover timer and, when visible, record the bubble next to the trigger.
    pub fn show(self, ui: &mut Ui) -> TooltipResponse {
        // A handle, not a borrow: recording below reborrows `ui` mutably.
        let ui_theme = Rc::clone(ui.theme());
        let theme = self.style.unwrap_or(&ui_theme.tooltip);
        let delay = self.delay.unwrap_or(theme.delay);
        let warmup = theme.warmup;
        let gap = theme.gap;

        let trigger_id = self.trigger.id;
        let bubble_id = Tooltip::bubble_id(trigger_id);

        // The observation, not the reaction: a disabled trigger is never hovered.
        let pointer_over = self.trigger.pointer_over;
        let trigger_disabled = self.trigger.disabled;
        let trigger_rect = self.trigger.rect;
        let active_trigger =
            pointer_over && !self.label.is_empty() && (!trigger_disabled || self.when_disabled);

        let now = ui.now();

        // Idle on almost every frame: reads probe without creating a row, writes are gated on
        // change.
        let prev: TooltipState = ui
            .state::<TooltipState>(trigger_id)
            .copied()
            .unwrap_or_default();
        // Read on every frame the pointer rests on the trigger, so the button watch it places
        // delivers the next frame's press.
        let dismissed = active_trigger && dismissed(ui, trigger_id);
        let state = if !active_trigger {
            TooltipState::Idle
        } else if dismissed && matches!(prev, TooltipState::Hovering { .. } | TooltipState::Visible)
        {
            TooltipState::Dismissed
        } else {
            let since = match prev {
                TooltipState::Dismissed | TooltipState::Visible => None,
                TooltipState::Hovering { since } => Some(since),
                TooltipState::Idle => Some(now),
            };
            match since {
                None => prev,
                Some(since)
                    if now.saturating_sub(since) >= delay
                        || LastTooltip::warms(ui, now, warmup) =>
                {
                    TooltipState::Visible
                }
                Some(since) => {
                    // Asked every frame: a full wake queue folds a wake early, and the delay may
                    // have moved since the last.
                    ui.request_repaint_after(delay.saturating_sub(now.saturating_sub(since)));
                    TooltipState::Hovering { since }
                }
            }
        };
        let visible = state == TooltipState::Visible;

        if visible {
            ui.hold_anchor(trigger_id, trigger_rect);
        }
        if visible && let Some(trigger_rect) = trigger_rect {
            let anchor = Anchor::below(trigger_rect).with_gap(gap);
            let label = self.label;
            let panel =
                MaterialBox::themed(self.chrome.as_ref(), &theme.panel, theme.material.as_ref());
            let text = theme.text.apply(&ui_theme.text);
            let mut bubble = self
                .widget
                .default_id(bubble_id)
                .default_padding(theme.padding)
                .default_max_size(theme.max_size);
            // `Barrier::None`: a tooltip annotates, and a claim recorded every
            // frame would cut off every plane below.
            let spec = OverlaySpec {
                layer: Layer::Tooltip,
                anchor: Some(anchor),
                barrier: Barrier::None,
            };
            let scope = OverlayScope::claim(ui, spec, &mut bubble);
            let _ = scope.record(ui, |ui| {
                bubble.record_box(ui, panel, |ui| {
                    Text::new(label)
                        .style(&text)
                        .text_wrap(TextWrap::Wrap)
                        .show(ui);
                });
            });
        }

        if state != prev {
            let shown = LastTooltip::Shown(trigger_id);
            if visible {
                ui.set_singleton(shown);
            } else if prev == TooltipState::Visible && ui.singleton() == Some(&shown) {
                // A neighbour that showed first this frame keeps its claim.
                ui.set_singleton(LastTooltip::HiddenAt(now));
            }
            ui.with_state::<TooltipState, _>(trigger_id, |_, s| *s = state);
        }
        TooltipResponse { visible }
    }
}

/// Whether a press while the pointer rests on the trigger, or an Escape granted to its scope,
/// dismisses the bubble this frame. Read only while the pointer rests on the trigger, so the
/// button watch wakes no frame elsewhere.
fn dismissed(ui: &mut Ui, trigger_id: WidgetId) -> bool {
    let pressed = ui
        .pointer_events(PointerWake::BUTTONS)
        .iter()
        .any(|event| matches!(event, PointerEvent::Pressed { .. }));
    pressed || ui.key_pressed_as(trigger_id, Key::Escape)
}

impl Tooltip<'_> {
    /// Paint `chrome` behind this widget; unset falls back to the theme's panel over its material.
    /// A chrome set here wears no material. [`Chrome::NONE`] suppresses the chrome.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`]
    /// lists.
    #[track_caller]
    pub const fn chrome(mut self, chrome: Chrome) -> Self {
        chrome.validate();
        self.chrome = Some(chrome);
        self
    }
}

/// The ids of a tooltip's parts.
impl Tooltip<'static> {
    /// The bubble of the tooltip on the trigger `trigger`, unless its `Configure` names another.
    pub fn bubble_id(trigger: WidgetId) -> WidgetId {
        trigger.with("bubble")
    }
}

impl Configure for Tooltip<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// What one pass over a [`Tooltip`] produced. No [`Response`]: the bubble senses nothing.
#[derive(Debug, Clone, Copy)]
pub struct TooltipResponse {
    /// The bubble recorded this frame.
    pub visible: bool,
}

#[cfg(test)]
pub(crate) mod internals {
    use crate::widgets::tooltip::TooltipState;
    use std::time::Duration;

    impl TooltipState {
        pub(crate) const fn is_visible(&self) -> bool {
            matches!(self, Self::Visible)
        }

        pub(crate) const fn hover_started_at(&self) -> Option<Duration> {
            match self {
                Self::Hovering { since } => Some(*since),
                Self::Idle | Self::Visible | Self::Dismissed => None,
            }
        }
    }
}

#[cfg(test)]
mod tests;
