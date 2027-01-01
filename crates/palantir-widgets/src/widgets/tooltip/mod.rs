//! The hover tooltip: the widget, its per-trigger hover clock, and the app-global
//! state letting a second tooltip skip the delay.

pub(crate) mod tooltip_theme;

use crate::layouts::stack::Stack;
use std::convert::Infallible;
use std::time::Duration;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::material_box::MaterialBox;
use crate::widgets::popup;
use crate::widgets::text::Text;
use crate::widgets::tooltip::tooltip_theme::TooltipTheme;
use crate::widgets::valid;
use palantir_core::widget::{
    Barrier, ConfigureDefaults, HandlerCtx, On, OverlayScope, OverlaySpec, Recorder, Widget,
    WidgetInput,
};
use palantir_core::{
    Anchor, Chrome, Configure, Key, Layer, PointerEvent, PointerWake, Recording, Response, Sense,
    Shortcut, TextInput, TextWrap, WidgetId, Window,
};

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
    /// A press or Escape hid the bubble, which stays hidden until the pointer leaves with no button
    /// held on the trigger, as Qt's, Win32's and a browser's `title` tooltips hide on a press, and
    /// WCAG 1.4.13 asks a tooltip to dismiss without a pointer move.
    Dismissed,
}

/// The last tooltip of the app, on show or gone, which lets the next one skip its delay. A visible
/// bubble asks for no frame, so the time counts from the frame that hides it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum LastTooltip {
    #[default]
    None,
    /// The one on `trigger`, as long as the last pass recorded its bubble: a trigger that left the
    /// tree, or lost its tooltip, shows none.
    Shown {
        trigger: WidgetId,
        bubble: WidgetId,
    },
    HiddenAt(Duration),
}

impl LastTooltip {
    /// Whether a tooltip reached at `now` shows at once, within `warmup` of the last.
    fn warms(ui: &Recorder, now: Duration, warmup: Duration) -> bool {
        match ui.singleton::<Self>() {
            None | Some(Self::None) => false,
            Some(&Self::HiddenAt(at)) => now.saturating_sub(at) < warmup,
            Some(&Self::Shown { bubble, .. }) => {
                !warmup.is_zero() && ui.layout_rect(bubble).is_some()
            }
        }
    }
}

/// Hover-driven text bubble attached to a trigger widget, recorded into [`Layer::Tooltip`] after
/// the pointer rests for the theme's delay; the theme's warmup keeps later tooltips instant.
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::{Button, Tooltip};
/// # fn demo<A>(ui: &mut Ui<A>) {
/// let r = Button::new("Save").show(ui);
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
    pub fn on<E, R>(trigger: &Response<E, R>, text: impl Into<TextInput<'a>>) -> Self {
        // The bubble must never claim hover, or it would shadow its trigger.
        let widget = Widget::new().sense(Sense::NONE);
        Self {
            trigger: trigger.making(),
            label: text.into(),
            delay: None,
            when_disabled: false,
            widget,
            chrome: None,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::tooltip`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a TooltipTheme>>) -> Self {
        self.style = valid::style(s);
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
    ///
    /// # Panics
    ///
    /// Unless the panel holds the kinds [`Chrome`] lists, shown or not.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) {
        // A handle, not a borrow: recording below reborrows `ui` mutably.
        let ui_theme = ui.theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&ui_theme.tooltip);
        let panel = MaterialBox {
            chrome: &theme.panel,
            material: theme.material.as_ref(),
        }
        .unless(self.chrome.as_ref());
        let delay = self.delay.unwrap_or(theme.delay);
        let warmup = theme.warmup;
        let gap = theme.gap;

        let trigger_id = self.trigger.id;
        let bubble_id = Tooltip::bubble_id(trigger_id);

        // The observation, not the reaction: a disabled trigger is never hovered.
        let pointer_over = self.trigger.pointer_over;
        let trigger_disabled = self.trigger.disabled;
        let trigger_rect = self.trigger.rect;
        let attached = !self.label.is_empty() && (!trigger_disabled || self.when_disabled);
        if attached {
            ui.ask_sense(trigger_id, Sense::HOVER);
        }
        let active_trigger = attached && pointer_over;
        // A drag that leaves the trigger and comes back shows nothing over the value it drags.
        let held = attached
            && [self.trigger.left, self.trigger.right, self.trigger.middle]
                .iter()
                .any(|press| press.is_held());

        let now = ui.now();

        // Idle on almost every frame: reads probe without creating a row, writes are gated on
        // change.
        let prev: TooltipState = ui
            .state::<TooltipState>(trigger_id)
            .copied()
            .unwrap_or_default();
        if active_trigger {
            let escape = On::Overheard(Shortcut::key(Key::Escape));
            self.trigger
                .handle(ui, On::Pointer(PointerWake::BUTTONS), (), dismiss)
                .handle(ui, escape, (), dismiss);
        }
        let state = if held {
            TooltipState::Dismissed
        } else if !active_trigger {
            TooltipState::Idle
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
                    ui.request_repaint_after(delay.saturating_sub(now.saturating_sub(since)));
                    TooltipState::Hovering { since }
                }
            }
        };
        let visible = state == TooltipState::Visible;

        if visible && ui.rect(trigger_id) == trigger_rect {
            popup::track_anchor(ui, trigger_id);
        }
        if visible && let Some(trigger_rect) = trigger_rect {
            let anchor = Anchor::below(trigger_rect).with_gap(gap);
            let label = self.label;
            let text = theme.text.apply(&ui.theme().text);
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
            if prev != TooltipState::Visible {
                let bubble = bubble.resolve(ui);
                ui.with_singleton::<LastTooltip, _>(|_, last| {
                    *last = LastTooltip::Shown {
                        trigger: trigger_id,
                        bubble,
                    };
                });
            }
            let _ = scope.record(ui, |ui| {
                bubble.record_material(
                    ui,
                    Some(panel.chrome),
                    panel.material,
                    Stack::col(),
                    |ui| {
                        Text::new(label)
                            .style(&text)
                            .text_wrap(TextWrap::Wrap)
                            .show(ui);
                    },
                );
            });
        }

        // Its state is `Dismissed` already where a press or Escape hid it.
        if !visible && prev != TooltipState::Idle {
            // A neighbor that showed first this frame keeps its claim.
            ui.with_singleton::<LastTooltip, _>(|_, last| {
                if matches!(last, LastTooltip::Shown { trigger, .. } if *trigger == trigger_id) {
                    *last = LastTooltip::HiddenAt(now);
                }
            });
        }
        if state != prev {
            ui.with_state::<TooltipState, _>(trigger_id, |_, s| *s = state);
        }
    }
}

/// Hides the bubble at a press anywhere or an Escape, recorded only while the pointer rests on the
/// trigger, so neither wakes a frame elsewhere.
///
/// Escape is a fact of the plane: heard whatever scope it is granted to, and taken from none, as
/// WCAG 1.4.13 asks a way out "without moving pointer hover or keyboard focus"
/// (<https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html>), while an overlay
/// above keeps its own. Refused: the grant of the trigger's scope, which only the last scope of the
/// window has; a scope of the tooltip's own, which would keep the key from the dialog under it.
const fn dismiss(
    (): &mut (),
    state: &mut TooltipState,
    input: WidgetInput<'_>,
    _: &mut HandlerCtx<'_, Infallible>,
) {
    if matches!(
        input,
        WidgetInput::Key(_) | WidgetInput::Pointer(PointerEvent::Pressed { .. })
    ) {
        *state = TooltipState::Dismissed;
    }
}

impl Tooltip<'_> {
    /// Paint `chrome` behind this widget; unset falls back to the theme's panel over its material.
    /// A chrome set here wears no material. [`Chrome::NONE`] suppresses the chrome.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        valid::chrome(&chrome);
        self.chrome = Some(chrome);
        self
    }
}

/// Reading a tooltip from outside, by its trigger's id.
impl Tooltip<'static> {
    /// Whether the tooltip on the trigger `trigger` shows. Allocates no row.
    pub fn is_open(window: &Window, trigger: WidgetId) -> bool {
        window
            .state::<TooltipState>(trigger)
            .is_some_and(|state| *state == TooltipState::Visible)
    }

    /// The bubble of the tooltip on the trigger `trigger`, unless its `Configure` names another.
    pub fn bubble_id(trigger: WidgetId) -> WidgetId {
        trigger.with("bubble")
    }
}

impl Configure for Tooltip<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
