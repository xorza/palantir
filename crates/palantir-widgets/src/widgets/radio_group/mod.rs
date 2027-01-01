//! [`RadioGroup`]: one pick from a set, over the shared value its options write through, as
//! WAI-ARIA's radio group pattern works it from the keyboard.

pub(crate) mod segmented_theme;

pub(crate) mod radio_theme;

mod segment_option;
mod segment_track;

use crate::layouts::stack::Stack;
use std::convert::Infallible;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::edit::Edit;
use crate::widgets::glyph;
use crate::widgets::glyph::GlyphPaint;
use crate::widgets::radio_group::radio_theme::RadioTheme;
use crate::widgets::radio_group::segment_option::{SegmentOption, SegmentPlace};
use crate::widgets::radio_group::segment_track::SegmentTrack;
use crate::widgets::radio_group::segmented_theme::SegmentedTheme;
use crate::widgets::toggle_row;
use crate::widgets::toggle_row::{ToggleFace, ToggleRow};
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, HandlerCtx, On, Recorder, Widget, WidgetInput};
use palantir_core::{
    Align, Axis, Configure, IconHandle, Key, KeyFilter, PointerButton, Recording, Rect, Response,
    Shape, Shortcut, TextInput, WidgetId, Window,
};

/// How a [`RadioGroup`]'s options draw, each with the theme slot it reads: `None` for the
/// theme's own, `Some` for a per-instance override. The keys work alike in each, so the look
/// changes what the group shows and never how it answers, as SwiftUI's `pickerStyle` restyles one
/// `Picker` (<https://developer.apple.com/documentation/swiftui/pickerstyle>).
#[derive(Clone, Copy, Debug)]
pub enum RadioLook<'a> {
    /// A round pip beside each label, in [`WidgetsTheme::radio`] unless
    /// overridden.
    Pip(Option<&'a RadioTheme>),
    /// The labels as equal segments of one track, a pill sliding under the checked one, in
    /// [`WidgetsTheme::segmented`] unless overridden, as Ark UI's segment
    /// group and Mantine's segmented control are radio groups. The options record straight into the
    /// track, each an equal share along [`RadioGroup::axis`], which places the pill.
    Segment(Option<&'a SegmentedTheme>),
}

/// One pick from a set: an option is checked while the value the app keeps equals its own, and a pick
/// hands its value over, as a change and a commit of the group:
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::RadioGroup;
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
    gap: f32,
    child_align: Align,
    selected: &'a T,
    look: RadioLook<'a>,
}

impl<'a, T> RadioGroup<'a, T> {
    /// A group whose checked option is the one of the value `selected`.
    #[track_caller]
    pub fn new(selected: &'a T) -> Self {
        Self {
            widget: Widget::new().input_scope(KeyFilter::CARET),
            axis: Axis::Y,
            gap: 0.0,
            child_align: Align::default(),
            selected,
            look: RadioLook::Pip(None),
        }
    }

    /// The axis the options stack along. Default [`Axis::Y`].
    pub const fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    /// Space between the options of a [`RadioLook::Pip`] group; segments share one track, with
    /// none.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.gap = domain::length(gap);
        self
    }

    /// Where an option of a [`RadioLook::Pip`] group stands on an axis its own
    /// [`align`](palantir_core::Configure::align) leaves `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.child_align = align.into();
        self
    }

    /// How the options draw, and the slot each reads. Default `RadioLook::Pip(None)`.
    ///
    /// # Panics
    ///
    /// When a color or a number of the look's style breaks its kind.
    #[track_caller]
    pub fn look(mut self, look: RadioLook<'a>) -> Self {
        self.look = match look {
            RadioLook::Pip(style) => RadioLook::Pip(valid::style(style)),
            RadioLook::Segment(style) => RadioLook::Segment(valid::style(style)),
        };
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
        response.handle(ui.recorder(), On::Input(id), (), walk_by_key);
        let group = response.making();
        // An `Rc` bump, so the slots outlive the `&mut Recorder` the record takes.
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let Self {
            widget,
            axis,
            gap,
            child_align,
            selected,
            look,
        } = self;
        let entry = ui
            .recorder()
            .tracked(id, |&id, window| GroupMemory::entry_of(id, window));
        let headed = match look {
            RadioLook::Pip(_) => Headed::default(),
            RadioLook::Segment(_) => ui
                .recorder()
                .tracked(id, |&id, window| Headed::of(id, window)),
        };
        ui.with_state::<GroupMemory, _>(id, |ui, memory| match look {
            RadioLook::Pip(slot) => {
                let run = OptionsRun {
                    group,
                    selected,
                    look: OptionLook::Pip(slot.unwrap_or(&theme.radio)),
                    entry,
                };
                let layout = Stack::along(axis).gap(gap).child_align(child_align);
                widget.record(ui, None, layout, |ui| run.record(ui, memory, body));
            }
            RadioLook::Segment(slot) => {
                let slot = slot.unwrap_or(&theme.segmented);
                let track = SegmentTrack { id, slot, axis };
                track.record(ui, widget, headed, |ui, pill_at| {
                    let run = OptionsRun {
                        group,
                        selected,
                        look: OptionLook::Segment {
                            slot,
                            pill_at,
                            axis,
                        },
                        entry,
                    };
                    run.record(ui, memory, body);
                });
            }
        });
        group
    }
}

/// One record of a group's options: the group, the value it shows and the look they take.
#[derive(Debug)]
struct OptionsRun<'r, T> {
    group: Response<Edit<T>>,
    selected: &'r T,
    look: OptionLook<'r>,
    /// The Tab stop, while the checked option is none ([`GroupMemory::entry`]).
    entry: Option<u32>,
}

impl<T> OptionsRun<'_, T> {
    /// Records the options `body` records and fills `memory` with them.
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
            entry,
        } = self;
        memory.options.clear();
        let mut options = RadioOptions {
            selected,
            group,
            look,
            entry,
            checked: None,
            options: &mut memory.options,
        };
        body(ui, &mut options);
        memory.checked = options.checked;
    }
}

impl<T> Configure for RadioGroup<'_, T> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

/// An arrow, Home or End moves the focus to an option of the group and clicks it, as a browser clicks
/// the radio an arrow lands on, so a pick has one way in.
fn walk_by_key(
    (): &mut (),
    memory: &mut GroupMemory,
    input: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, Infallible>,
) {
    let WidgetInput::Key(&press) = input else {
        return;
    };
    if !Shortcut::key(press.key).matches(press) {
        return;
    }
    let focused = memory
        .options
        .iter()
        .position(|&option| ctx.window.is_focus_within(option));
    if let Some(target) = focused.and_then(|at| memory.reached_by(ctx.window, press.key, at)) {
        let option = memory.options[target];
        ctx.commands.focus(option);
        ctx.commands.click(option);
    }
}

/// An option of a group, which a click checks.
#[derive(Debug)]
struct Pick<T> {
    idx: u32,
    value: T,
}

impl<T: Clone> Pick<T> {
    fn update(
        &mut self,
        memory: &mut GroupMemory,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Edit<T>>,
    ) {
        // The checked one stays.
        if let WidgetInput::Click(PointerButton::Left, _) = input
            && memory.checked != Some(self.idx)
        {
            memory.checked = Some(self.idx);
            Edit::step(self.value.clone(), ctx.events);
        }
    }
}

pub(crate) fn option_id(group: WidgetId, idx: u32) -> WidgetId {
    group.with(("option", idx))
}

/// What a group keeps from its last frame: the options its body recorded, in record order, and the
/// one that showed checked. An arrow steps among last frame's options. The list is cleared and
/// filled each frame, so it allocates only when the group grows.
#[derive(Debug, Default)]
struct GroupMemory {
    options: Vec<WidgetId>,
    checked: Option<u32>,
}

/// What a segment track draws of its group's options: the one its pill heads for, and their count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Headed {
    checked: Option<u32>,
    count: usize,
}

impl Headed {
    fn of(group: WidgetId, window: &Window) -> Self {
        window
            .state::<GroupMemory>(group)
            .map_or_else(Self::default, |memory| Self {
                checked: memory.checked,
                count: memory.options.len(),
            })
    }
}

/// Whether a key reaches `option`, disabled or hidden neither by itself nor by a scope around it.
fn is_reached(window: &Window, option: WidgetId) -> bool {
    window.is_shown(option) && !window.response_for(option).disabled
}

impl GroupMemory {
    /// The option `key` moves to from the one at `focused`: the last reachable one for End, the
    /// first for Home, the next for Right or Down, the previous for Left or Up, wrapping, as APG's
    /// radio group skips a disabled radio. `None` for another key, or where an arrow reaches no
    /// other option.
    fn reached_by(&self, window: &Window, key: Key, focused: usize) -> Option<usize> {
        let count = self.options.len();
        let reached = |idx: &usize| is_reached(window, self.options[*idx]);
        let step = match key {
            Key::End => return (0..count).rfind(reached),
            Key::Home => return (0..count).find(reached),
            Key::ArrowRight | Key::ArrowDown => 1,
            Key::ArrowLeft | Key::ArrowUp => count - 1,
            _ => return None,
        };
        (1..count)
            .map(|hop| (focused + hop * step) % count)
            .find(reached)
    }

    fn entry_of(group: WidgetId, window: &Window) -> Option<u32> {
        window.state::<Self>(group)?.entry(window)
    }

    /// The Tab stop while no reachable option is checked: the first reachable one.
    fn entry(&self, window: &Window) -> Option<u32> {
        match self.checked {
            Some(checked) if is_reached(window, self.options[checked as usize]) => None,
            _ => self
                .options
                .iter()
                .position(|&option| is_reached(window, option))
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
    group: Response<Edit<T>>,
    look: OptionLook<'g>,
    /// The Tab stop while last frame checked no reachable option ([`GroupMemory::entry`]).
    entry: Option<u32>,
    checked: Option<u32>,
    /// Those recorded so far ([`GroupMemory`]).
    options: &'g mut Vec<WidgetId>,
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
                    u32::try_from(self.options.len()).expect("a group holds under 2^32 options");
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
/// index, unless its `Configure` sets another.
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

impl OptionWidget<'_> {
    const fn node(&mut self) -> &mut Widget {
        match self {
            Self::Pip { row, .. } => &mut row.widget,
            Self::Segment(segment) => &mut segment.widget,
        }
    }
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
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        let icon = self.icon.map(glyph::icon);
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
    /// When the caller set an [icon](Self::icon), as an option paints one glyph.
    #[track_caller]
    pub fn show_with(self, ui: &mut Recorder, paint: impl GlyphPaint) -> Response {
        assert!(
            self.icon.is_none(),
            "a radio option paints one glyph: its icon or `show_with`'s"
        );
        self.record(ui, Some(paint))
    }

    #[track_caller]
    fn record(self, ui: &mut Recorder, glyph: Option<impl GlyphPaint>) -> Response {
        let Self {
            options,
            value,
            mut widget,
            icon: _,
        } = self;
        let idx = u32::try_from(options.options.len()).expect("a group holds under 2^32 options");
        let node = widget.node();
        node.configure()
            .default_id(option_id(options.group.id, idx));
        let id = node.resolve(ui);
        options.options.push(id);
        let checked = *options.selected == value;
        node.configure()
            .tab_stop(checked || options.entry == Some(idx));
        let shown = match widget {
            OptionWidget::Pip { row, slot } => {
                let pip = toggle_row::box_side(&slot.toggle);
                let face = ToggleFace {
                    pill: Some(pip * 0.5),
                    ..ToggleFace::square(&slot.toggle)
                };
                row.show(ui, face, checked, glyph, |ui, _| {
                    if checked {
                        let inset = domain::length_at_least(slot.dot_inset, 0.0);
                        let dot = domain::length_at_least(pip - 2.0 * inset, 0.0);
                        ui.add_shape(
                            Shape::rect()
                                .at(Rect::new(inset, inset, dot, dot))
                                .corners(dot * 0.5),
                            slot.toggle.indicator,
                        );
                    }
                })
            }
            OptionWidget::Segment(segment) => segment.show(ui, checked, glyph),
        };
        options
            .group
            .handle(ui, On::Input(id), Pick { idx, value }, Pick::update);
        if checked {
            options.checked = Some(idx);
        }
        shown
    }
}

impl<T> Configure for RadioOption<'_, '_, T> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.node()
    }
}

#[cfg(test)]
mod tests;
