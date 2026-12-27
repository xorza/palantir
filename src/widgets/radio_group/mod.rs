//! [`RadioGroup`]: one pick from a set, over the shared value its options write through, as
//! WAI-ARIA's radio group pattern works it from the keyboard.

mod segment_option;
mod segment_track;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::icon_handle::IconHandle;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::track::Track;
use crate::primitives::math::domain;
use crate::primitives::text::text_input::TextInput;
use crate::scene::node::node_mode::NodeMode;
use crate::shape::Shape;
use crate::theme::radio::RadioTheme;
use crate::theme::segmented::SegmentedTheme;
use crate::theme::text_style::TextStyle;
use crate::theme::toggle::ToggleTheme;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::glyph::{Glyph, Painted};
use crate::widgets::radio_group::segment_option::{SegmentOption, SegmentPlace};
use crate::widgets::radio_group::segment_track::SegmentTrack;
use crate::widgets::toggle_row::{Settled, ToggleBox, ToggleFace, ToggleRow};
use std::rc::Rc;

/// How a [`RadioGroup`]'s options draw, each with the theme slot it reads: `None` for the
/// theme's own, `Some` for a per-instance override. The keys work alike in each, so the look
/// changes what the group shows and never how it answers, as SwiftUI's `pickerStyle` restyles one
/// `Picker` (<https://developer.apple.com/documentation/swiftui/pickerstyle>).
#[derive(Clone, Copy, Debug)]
pub enum RadioLook<'a> {
    /// A round pip beside each label, in [`Theme::radio`](crate::Theme::radio) unless overridden.
    Pip(Option<&'a RadioTheme>),
    /// The labels as equal segments of one track, a pill sliding under the checked one, in
    /// [`Theme::segmented`](crate::Theme::segmented) unless overridden, as Ark UI's segment group
    /// and Mantine's segmented control are radio groups. The options record straight into the
    /// track, each an equal share along [`RadioGroup::axis`], which places the pill.
    Segment(Option<&'a SegmentedTheme>),
}

/// One pick from a set: each option checks while `*selected` equals its value, and picking it
/// writes the value into `selected`. The keys follow WAI-ARIA's radio group
/// (<https://www.w3.org/WAI/ARIA/apg/patterns/radio/>): the group is one Tab stop, which lands
/// on the checked option, or the first while none is; an arrow moves focus to the next option
/// (Right, Down) or the previous (Left, Up) and checks it, wrapping at the ends; Home and End do
/// the same to the first and the last; Space checks the focused one.
///
/// Home and End check what they land on, as an arrow does; the APG names neither. Refused: moving
/// the focus alone, as
/// [Radix](https://github.com/radix-ui/primitives/blob/main/packages/react/radio-group/src/radio-group.tsx)
/// does, two kinds of key in one group; leaving both to the page, which takes a public key class
/// for the arrows alone.
///
/// The group is a stack along [`Self::axis`], vertical by default, as WinUI's `RadioButtons`
/// stacks; the body records its options through [`RadioOptions::option`], in any panels it
/// opens. Arrows step in record order. Each option's id is the group's with its index.
///
/// Refused: a free-standing radio button, a second route to a group that answers no arrow; a
/// group over a slice of options, which leaves no option's response to hang a tooltip on.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct RadioGroup<'a, T> {
    widget: Widget,
    axis: Axis,
    selected: &'a mut T,
    look: RadioLook<'a>,
}

impl<'a, T> RadioGroup<'a, T> {
    /// A group writing the picked option's value into `selected`.
    #[track_caller]
    pub fn new(selected: &'a mut T) -> Self {
        Self {
            widget: Widget::vstack().input_scope(KeyFilter::CARET),
            axis: Axis::Y,
            selected,
            look: RadioLook::Pip(None),
        }
    }

    /// The axis the options stack along. Default [`Axis::Y`].
    pub const fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    /// How the options draw, and the slot each reads. Default `RadioLook::Pip(None)`.
    pub const fn look(mut self, look: RadioLook<'a>) -> Self {
        self.look = look;
        self
    }
}

impl<T: PartialEq> RadioGroup<'_, T> {
    /// Records the group and the options `body` records. `changed` and `committed` report a pick
    /// this frame by click, Space, arrow, Home or End; a pick commits at once.
    pub fn show<U: Recording>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut U, &mut RadioOptions<'_, T>),
    ) -> ValueResponse {
        let response = self.widget.response(ui.recorder());
        let id = response.id;
        // An `Rc` bump, so the slots outlive the `&mut Recorder` the record takes.
        let theme = Rc::clone(ui.recorder().theme());
        let Self {
            mut widget,
            axis,
            selected,
            look,
        } = self;
        let changed = ui.with_state::<GroupMemory, _>(id, |ui, memory| match look {
            RadioLook::Pip(slot) => {
                widget.node.mode = NodeMode::Resolved(LayoutMode::Stack(axis));
                let run = OptionsRun {
                    group: id,
                    group_disabled: response.disabled,
                    selected,
                    look: OptionLook::Pip(slot.unwrap_or(&theme.radio)),
                };
                widget.record(ui, None, |ui| run.record(ui, memory, body))
            }
            RadioLook::Segment(slot) => {
                let slot = slot.unwrap_or(&theme.segmented);
                SegmentTrack { id, slot, axis }.record(ui, widget, memory, |ui, memory, pill_at| {
                    OptionsRun {
                        group: id,
                        group_disabled: response.disabled,
                        selected,
                        look: OptionLook::Segment {
                            slot,
                            pill_at,
                            axis,
                        },
                    }
                    .record(ui, memory, body)
                })
            }
        });
        ValueResponse::pick(response, changed)
    }
}

/// One record of a group's options: the group, whether it is disabled, the value its options
/// write and the look they take.
#[derive(Debug)]
struct OptionsRun<'r, T> {
    group: WidgetId,
    group_disabled: bool,
    selected: &'r mut T,
    look: OptionLook<'r>,
}

impl<T: PartialEq> OptionsRun<'_, T> {
    /// Records the options `body` records against last frame's `memory`, refills it with this
    /// frame's, and returns whether a pick changed the value.
    fn record<U: Recording>(
        self,
        ui: &mut U,
        memory: &mut GroupMemory,
        body: impl FnOnce(&mut U, &mut RadioOptions<'_, T>),
    ) -> bool {
        let Self {
            group,
            group_disabled,
            selected,
            look,
        } = self;
        let target = if group_disabled || !ui.recorder().holds_keys(group) {
            None
        } else {
            key_target(ui.recorder(), group, memory)
        };
        let entry = memory.entry();
        memory.skipped.clear();
        let mut options = RadioOptions {
            selected,
            group,
            look,
            target,
            entry,
            checked: None,
            changed: false,
            skipped: &mut memory.skipped,
        };
        body(ui, &mut options);
        let RadioOptions {
            checked, changed, ..
        } = options;
        if let Some(target) = target
            && checked == Some(target)
        {
            ui.recorder().set_focus(option_id(group, target));
        }
        memory.checked = checked;
        // The Tab stop is known only once the body has recorded its options.
        if memory.entry() != entry {
            ui.recorder().request_relayout();
        }
        changed
    }
}

impl<T> Configure for RadioGroup<'_, T> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// The option a key pressed this frame moves to, from last frame's options: the last reachable one
/// for End, else the first for Home, else the next after the focused one for Right or Down, the
/// previous for Left or Up, wrapping, as APG's radio group skips a disabled radio. `None` without
/// such a key, while focus sits on no option, or where an arrow reaches no other option.
fn key_target(ui: &mut Recorder, group: WidgetId, memory: &GroupMemory) -> Option<u32> {
    // Every key is read, not short-circuited, so each stays watched for the wake gate.
    let next = [Key::ArrowRight, Key::ArrowDown].map(|key| ui.shortcut_pressed(key));
    let prev = [Key::ArrowLeft, Key::ArrowUp].map(|key| ui.shortcut_pressed(key));
    let [home, end] = [Key::Home, Key::End].map(|key| ui.shortcut_pressed(key));
    let count = memory.skipped.len();
    let focused = (0..count).find(|&idx| ui.is_focus_within(option_id(group, idx as u32)))?;
    let reached = |idx: &usize| !memory.skipped[*idx];
    let target = if end {
        (0..count).rfind(reached)
    } else if home {
        (0..count).find(reached)
    } else {
        let step = match (next.contains(&true), prev.contains(&true)) {
            (true, false) => 1,
            (false, true) => count - 1,
            _ => return None,
        };
        (1..count)
            .map(|hop| (focused + hop * step) % count)
            .find(reached)
    };
    target.map(|idx| idx as u32)
}

pub(crate) fn option_id(group: WidgetId, idx: u32) -> WidgetId {
    group.with(("option", idx))
}

/// What a group keeps from its last frame: which of the options its body recorded no key reaches,
/// disabled or hidden by themselves or by a scope around them, in record order, and the one that
/// showed checked. An arrow steps among last frame's options. The mask is cleared and filled each
/// frame, so it allocates only when the group grows.
#[derive(Debug, Default)]
struct GroupMemory {
    skipped: Vec<bool>,
    checked: Option<u32>,
    pill: PillMemory,
    /// A segment track's grid tracks, one per option, refilled each frame.
    tracks: Vec<Track>,
}

/// What a segment track's pill keeps between frames: the segment it last headed for, and how
/// many times it has moved, which its fade while motion is reduced heads for.
#[derive(Debug, Default)]
struct PillMemory {
    at: Option<u32>,
    moves: u32,
}

impl GroupMemory {
    /// The Tab stop while no reachable option is checked: the first reachable one.
    fn entry(&self) -> Option<u32> {
        match self.checked {
            Some(checked) if !self.skipped[checked as usize] => None,
            _ => self
                .skipped
                .iter()
                .position(|&skipped| !skipped)
                .map(|idx| idx as u32),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum OptionLook<'s> {
    Pip(&'s RadioTheme),
    Segment {
        slot: &'s SegmentedTheme,
        /// The pill's place along the track this frame, in segments from the first; `None` while
        /// it draws none.
        pill_at: Option<f32>,
        axis: Axis,
    },
}

/// The options of a [`RadioGroup`], as its body records them through [`Self::option`].
#[derive(Debug)]
pub struct RadioOptions<'g, T> {
    selected: &'g mut T,
    group: WidgetId,
    look: OptionLook<'g>,
    /// The option a key moves to and checks this frame ([`key_target`]); while set, a click checks
    /// nothing, so one option shows checked.
    target: Option<u32>,
    /// The Tab stop while last frame checked no reachable option ([`GroupMemory::entry`]).
    entry: Option<u32>,
    checked: Option<u32>,
    changed: bool,
    /// Whether no key reaches each recorded option ([`GroupMemory`]), in record order.
    skipped: &'g mut Vec<bool>,
}

impl<'g, T: PartialEq> RadioOptions<'g, T> {
    /// The next option, checked while the group's value equals `value`.
    #[track_caller]
    pub fn option(&mut self, value: T) -> RadioOption<'_, 'g, T> {
        let widget = match self.look {
            OptionLook::Pip(slot) => OptionWidget::Pip {
                row: ToggleRow::new(),
                slot,
            },
            OptionLook::Segment {
                slot,
                pill_at,
                axis,
            } => {
                let idx =
                    u32::try_from(self.skipped.len()).expect("a group holds under 2^32 options");
                let place = SegmentPlace { axis, idx, pill_at };
                OptionWidget::Segment(SegmentOption::new(slot, place))
            }
        };
        RadioOption {
            options: self,
            value,
            widget,
            icon: None,
        }
    }
}

/// One option of a [`RadioGroup`], from [`RadioOptions::option`]. Its id is the group's with its
/// index, so it takes none of its own.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct RadioOption<'o, 'g, T> {
    options: &'o mut RadioOptions<'g, T>,
    value: T,
    widget: OptionWidget<'o>,
    icon: Option<IconHandle>,
}

#[derive(Debug)]
enum OptionWidget<'o> {
    Pip {
        row: ToggleRow<'o>,
        slot: &'o RadioTheme,
    },
    Segment(SegmentOption<'o>),
}

impl<'o, T: PartialEq> RadioOption<'o, '_, T> {
    /// Label text.
    pub fn label(mut self, label: impl Into<TextInput<'o>>) -> Self {
        match &mut self.widget {
            OptionWidget::Pip { row, .. } => row.label = label.into(),
            OptionWidget::Segment(segment) => segment.label = label.into(),
        }
        self
    }

    /// An icon of the registry before the label, tinted in the label's ink: sugar for
    /// [`Self::show_with`] painting it.
    pub const fn icon(mut self, icon: IconHandle) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Records the option, with its [icon](Self::icon) before the label. An option latches:
    /// `response.clicked()` is true on the checked one but `changed` is not.
    ///
    /// # Panics
    ///
    /// When the caller set the option's id, which its group sets.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> ValueResponse {
        let icon = self.icon;
        self.record(ui, icon)
    }

    /// Records the option, as [`Self::show`] does, with a glyph `paint` draws before the label:
    /// in the glyph's own space, a square of the label's line height from the origin, handed the
    /// style the label resolved, so the glyph takes the label's ink in each state, as
    /// [`Button::show_with`](crate::Button::show_with) hands its body the style. For an app that
    /// draws its icons with shapes rather than registering them.
    ///
    /// # Panics
    ///
    /// When the caller set the option's id, which its group sets, or an [icon](Self::icon), as
    /// an option paints one glyph.
    #[track_caller]
    pub fn show_with(
        self,
        ui: &mut Recorder,
        paint: impl FnOnce(&mut Recorder, &TextStyle),
    ) -> ValueResponse {
        assert!(
            self.icon.is_none(),
            "a radio option paints one glyph: its icon or `show_with`'s"
        );
        self.record(ui, Painted(paint))
    }

    #[track_caller]
    fn record(mut self, ui: &mut Recorder, glyph: impl Glyph) -> ValueResponse {
        let node = self.configure();
        let auto_id = node.has_auto_id();
        let own = node.widget.authored();
        let inherited = ui.recording_inherited();
        let skipped = own.disabled()
            || !own.visibility().is_visible()
            || inherited.disabled
            || inherited.invisible;
        assert!(auto_id, "a radio option takes its id from its group");
        let Self {
            options,
            value,
            widget,
            icon: _,
        } = self;
        let idx = u32::try_from(options.skipped.len()).expect("a group holds under 2^32 options");
        options.skipped.push(skipped);
        let pick = Pick {
            selected: &mut *options.selected,
            value,
            keyed: options.target.map(|target| target == idx && !skipped),
        };
        let id = option_id(options.group, idx);
        let checked = pick.shows_checked();
        let tab_stop = (checked && !skipped) || options.entry == Some(idx);
        let shown = match widget {
            OptionWidget::Pip { mut row, slot } => {
                row.widget.configure().id(id).tab_stop(tab_stop);
                row.show(ui, slot, pick, glyph)
            }
            OptionWidget::Segment(mut segment) => {
                segment.widget.configure().id(id).tab_stop(tab_stop);
                segment.show(ui, pick, glyph)
            }
        };
        if checked || shown.changed {
            options.checked = Some(idx);
        }
        options.changed |= shown.changed;
        shown
    }
}

impl<T> Configure for RadioOption<'_, '_, T> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        match &mut self.widget {
            OptionWidget::Pip { row, .. } => row.widget.configure(),
            OptionWidget::Segment(segment) => segment.widget.configure(),
        }
    }
}

/// What one option does with this frame's activation: under a key that moves the pick, the key's
/// target is picked and no click counts; else a click or Space picks.
#[derive(Debug)]
struct Pick<'c, T> {
    selected: &'c mut T,
    value: T,
    /// Whether this is the key's target; `None` without such a key.
    keyed: Option<bool>,
}

impl<T: PartialEq> Pick<'_, T> {
    /// Checked before this frame's activation: the key's target, or the option holding the
    /// value.
    fn shows_checked(&self) -> bool {
        self.keyed.unwrap_or_else(|| *self.selected == self.value)
    }
}

impl<T: PartialEq> ToggleFace for Pick<'_, T> {
    type Theme = RadioTheme;

    fn shared(theme: &RadioTheme) -> &ToggleTheme {
        &theme.toggle
    }

    /// An option latches: picking the checked one moves nothing.
    fn settle(self, activated: bool) -> Settled {
        let checked = self.shows_checked();
        let picked = self.keyed.unwrap_or(activated);
        let changed = picked && *self.selected != self.value;
        if changed {
            *self.selected = self.value;
        }
        Settled {
            checked: checked || changed,
            changed,
        }
    }

    fn pill(theme: &RadioTheme) -> Option<f32> {
        Some(theme.toggle.box_side() * 0.5)
    }

    fn paint(ui: &mut Recorder, ToggleBox { theme, checked, .. }: ToggleBox<'_, RadioTheme>) {
        if checked {
            let pip = theme.toggle.box_side();
            let inset = domain::length_at_least(theme.dot_inset, 0.0);
            let dot = domain::length_at_least(pip - 2.0 * inset, 0.0);
            ui.add_shape(
                Shape::rect()
                    .at(Rect::new(inset, inset, dot, dot))
                    .corners(dot * 0.5),
                theme.toggle.indicator,
            );
        }
    }
}

#[cfg(test)]
mod tests;
