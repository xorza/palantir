//! [`RadioGroup`]: one pick from a set, over the shared value its options write through, as
//! WAI-ARIA's radio group pattern works it from the keyboard.

mod segment_option;
mod segment_track;

use std::convert::Infallible;
use std::rc::Rc;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::icon_handle::IconHandle;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::shortcut::Shortcut;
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
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::glyph::{Glyph, Painted};
use crate::widgets::radio_group::segment_option::{SegmentOption, SegmentPlace};
use crate::widgets::radio_group::segment_track::SegmentTrack;
use crate::widgets::toggle_row::{ToggleBox, ToggleFace, ToggleRow};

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

/// One pick from a set: an option is checked while the value the app keeps equals its own, and a pick
/// hands its value over, as a change and a commit of the group:
///
/// ```
/// # use palantir::{RadioGroup, Ui};
/// #[derive(Clone, Copy, PartialEq)]
/// enum Fit { Whole, Width }
/// enum Action { Fit(Fit) }
///
/// fn fits(ui: &mut Ui<Action>, fit: &Fit) {
///     RadioGroup::new(fit)
///         .show(ui, |ui, options| {
///             options.option(Fit::Whole).label("Whole").show(ui);
///             options.option(Fit::Width).label("Width").show(ui);
///         })
///         .on_change(ui, Action::Fit);
/// }
/// ```
///
/// The keys follow WAI-ARIA's radio group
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
    selected: &'a T,
    look: RadioLook<'a>,
}

impl<'a, T> RadioGroup<'a, T> {
    /// A group whose checked option is the one of the value `selected`.
    #[track_caller]
    pub fn new(selected: &'a T) -> Self {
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

impl<T: PartialEq + Clone + 'static> RadioGroup<'_, T> {
    /// Records the group and the options `body` records.
    pub fn show<U: Recording>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut U, &mut RadioOptions<'_, T>),
    ) -> Response<Edit<T>> {
        let response = self.widget.response(ui.recorder());
        let id = response.id;
        ui.recorder().behave(id, id, WalksByKey { group: id });
        // An `Rc` bump, so the slots outlive the `&mut Recorder` the record takes.
        let theme = Rc::clone(ui.recorder().theme());
        let Self {
            mut widget,
            axis,
            selected,
            look,
        } = self;
        ui.with_state::<GroupMemory, _>(id, |ui, memory| match look {
            RadioLook::Pip(slot) => {
                widget.node.mode = NodeMode::Resolved(LayoutMode::Stack(axis));
                let run = OptionsRun {
                    group: id,
                    selected,
                    look: OptionLook::Pip(slot.unwrap_or(&theme.radio)),
                };
                widget.record(ui, None, |ui| run.record(ui, memory, body));
            }
            RadioLook::Segment(slot) => {
                let slot = slot.unwrap_or(&theme.segmented);
                SegmentTrack { id, slot, axis }.record(
                    ui,
                    widget,
                    memory,
                    |ui, memory, pill_at| {
                        OptionsRun {
                            group: id,
                            selected,
                            look: OptionLook::Segment {
                                slot,
                                pill_at,
                                axis,
                            },
                        }
                        .record(ui, memory, body);
                    },
                );
            }
        });
        response.making()
    }
}

/// One record of a group's options: the group, the value it shows and the look they take.
#[derive(Debug)]
struct OptionsRun<'r, T> {
    group: WidgetId,
    selected: &'r T,
    look: OptionLook<'r>,
}

impl<T> OptionsRun<'_, T> {
    /// Records the options `body` records against last frame's `memory` and refills it with this
    /// frame's.
    fn record<U: Recording>(
        self,
        ui: &mut U,
        memory: &mut GroupMemory,
        body: impl FnOnce(&mut U, &mut RadioOptions<'_, T>),
    ) {
        let Self {
            group,
            selected,
            look,
        } = self;
        let entry = memory.entry();
        memory.skipped.clear();
        let mut options = RadioOptions {
            selected,
            group,
            look,
            entry,
            checked: None,
            skipped: &mut memory.skipped,
        };
        body(ui, &mut options);
        let checked = options.checked;
        memory.checked = checked;
        // The Tab stop is known only once the body has recorded its options.
        if memory.entry() != entry {
            ui.recorder().request_relayout();
        }
    }
}

impl<T> Configure for RadioGroup<'_, T> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// The group's keys: an arrow, Home or End moves the focus to an option and clicks it, as a browser
/// clicks the radio an arrow lands on, so a pick has one way in.
#[derive(Debug)]
struct WalksByKey {
    group: WidgetId,
}

impl Behavior for WalksByKey {
    type State = GroupMemory;
    type Event = Infallible;

    fn update(
        &mut self,
        memory: &mut GroupMemory,
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        let WidgetInput::Key(&press) = input else {
            return;
        };
        if !Shortcut::key(press.key).matches(press) {
            return;
        }
        let focused = (0..memory.skipped.len())
            .find(|&idx| window.is_focus_within(option_id(self.group, idx as u32)));
        if let Some(target) = focused.and_then(|at| memory.reached_by(press.key, at)) {
            let option = option_id(self.group, target);
            commands.focus_by_key(option);
            commands.click(option);
        }
    }
}

/// Picks the option it is of; the checked one stays.
#[derive(Debug)]
struct Picks<T> {
    idx: u32,
    value: T,
}

impl<T: Clone + 'static> Behavior for Picks<T> {
    type State = GroupMemory;
    type Event = Edit<T>;

    fn update(
        &mut self,
        memory: &mut GroupMemory,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<T>>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input
            && memory.checked != Some(self.idx)
        {
            memory.checked = Some(self.idx);
            Edit::step(self.value.clone(), edits);
        }
    }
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
    /// The option `key` moves to from the one at `focused`: the last reachable one for End, the
    /// first for Home, the next for Right or Down, the previous for Left or Up, wrapping, as APG's
    /// radio group skips a disabled radio. `None` for another key, or where an arrow reaches no
    /// other option.
    fn reached_by(&self, key: Key, focused: usize) -> Option<u32> {
        let count = self.skipped.len();
        let reached = |idx: &usize| !self.skipped[*idx];
        let step = match key {
            Key::End => return (0..count).rfind(reached).map(|idx| idx as u32),
            Key::Home => return (0..count).find(reached).map(|idx| idx as u32),
            Key::ArrowRight | Key::ArrowDown => 1,
            Key::ArrowLeft | Key::ArrowUp => count - 1,
            _ => return None,
        };
        (1..count)
            .map(|hop| (focused + hop * step) % count)
            .find(reached)
            .map(|idx| idx as u32)
    }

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
    selected: &'g T,
    group: WidgetId,
    look: OptionLook<'g>,
    /// The Tab stop while last frame checked no reachable option ([`GroupMemory::entry`]).
    entry: Option<u32>,
    checked: Option<u32>,
    /// Whether no key reaches each recorded option ([`GroupMemory`]), in record order.
    skipped: &'g mut Vec<bool>,
}

impl<'g, T> RadioOptions<'g, T> {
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

impl<'o, T: PartialEq + Clone + 'static> RadioOption<'o, '_, T> {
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

    /// Records the option, with its [icon](Self::icon) before the label. An option latches: a click
    /// on the checked one changes nothing. A pick is the [group](RadioGroup::show)'s to tell.
    ///
    /// # Panics
    ///
    /// When the caller set the option's id, which its group sets.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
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
    ) -> Response {
        assert!(
            self.icon.is_none(),
            "a radio option paints one glyph: its icon or `show_with`'s"
        );
        self.record(ui, Painted(paint))
    }

    #[track_caller]
    fn record(mut self, ui: &mut Recorder, glyph: impl Glyph) -> Response {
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
        let id = option_id(options.group, idx);
        let checked = *options.selected == value;
        let tab_stop = (checked && !skipped) || options.entry == Some(idx);
        let shown = match widget {
            OptionWidget::Pip { mut row, slot } => {
                row.widget.configure().id(id).tab_stop(tab_stop);
                row.show::<Pip>(ui, slot, checked, glyph)
            }
            OptionWidget::Segment(mut segment) => {
                segment.widget.configure().id(id).tab_stop(tab_stop);
                segment.show(ui, checked, glyph)
            }
        };
        ui.behave(id, options.group, Picks { idx, value });
        if checked {
            options.checked = Some(idx);
        }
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

/// A round pip, its dot shown while checked.
#[derive(Debug)]
struct Pip;

impl ToggleFace for Pip {
    type Theme = RadioTheme;

    fn shared(theme: &RadioTheme) -> &ToggleTheme {
        &theme.toggle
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
