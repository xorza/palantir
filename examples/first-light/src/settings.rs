//! [`Settings`], and the sheet a person sets them on. Each holds as it changes.

use palantir::{
    Align, Button, Configure, DragValue, InternedStr, Justify, Key, OpenEdit, Panel, Scroll,
    Shortcut, ShortcutMods, Size, SizeSpec, Sizing, Slider, Text, TextWrap, UserScale, VAlign, fmt,
};

use crate::app::{Action, Ui};
use crate::look;
use crate::night::{self, Clock, HOURS};
use crate::plan::{Filter, Plan};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    pub(crate) latitude_deg: f64,
    /// The telescope shoots nothing lower than this.
    pub(crate) horizon_deg: f32,
    pub(crate) plan: Plan,
    /// The size a person wants all that shows in; [`Settings::fitted`] is what the window gets.
    pub(crate) scale: UserScale,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            latitude_deg: 48.2,
            horizon_deg: 15.0,
            plan: Plan::default(),
            scale: UserScale::ONE,
        }
    }
}

/// One change of the settings. It says what to do to them as they stand when it lands, so two that come
/// in one frame both count.
#[derive(Clone, Copy, Debug)]
pub enum SettingsEdit {
    Latitude(f64),
    Horizon(f32),
    Frames(Filter, u16),
    Exposure(Filter, u16),
    Larger,
    Smaller,
    PlainSize,
}

/// The room every view fits in at 100%.
const ROOM: Size = Size::new(660.0, 450.0);

/// The largest text size at which every view still fits a window of `window` logical px. Never under
/// 100%, as a small window is no reason to shrink what is read.
pub(crate) fn largest(window: Size) -> UserScale {
    let room = (window.w / ROOM.w).min(window.h / ROOM.h);
    let step = UserScale::LADDER
        .into_iter()
        .rev()
        .find(|&step| step <= room);
    step.and_then(UserScale::new)
        .filter(|&step| step > UserScale::ONE)
        .unwrap_or(UserScale::ONE)
}

impl Settings {
    /// The size that shows where the window has room for `largest`.
    pub(crate) fn fitted(&self, largest: UserScale) -> UserScale {
        if self.scale > largest {
            largest
        } else {
            self.scale
        }
    }

    /// Take `edit`, where the window has room for text of the size `largest`: a step goes from the size
    /// that shows.
    pub(crate) fn update(&mut self, edit: SettingsEdit, largest: UserScale) {
        match edit {
            SettingsEdit::Latitude(degrees) => self.latitude_deg = degrees,
            SettingsEdit::Horizon(degrees) => self.horizon_deg = degrees,
            SettingsEdit::Frames(filter, frames) => self.plan.run_mut(filter).frames = frames,
            SettingsEdit::Exposure(filter, seconds) => {
                self.plan.run_mut(filter).exposure_s = seconds;
            }
            SettingsEdit::Larger => {
                if self.scale < largest {
                    self.scale = self.scale.stepped_up();
                }
            }
            SettingsEdit::Smaller => self.scale = self.fitted(largest).stepped_down(),
            SettingsEdit::PlainSize => self.scale = UserScale::ONE,
        }
    }
}

/// The sheet while it is open.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sheet {
    /// What the last reset took away, until the next change.
    pub(crate) undo: Option<Settings>,
}

/// The keys a browser scales a page by, in every view.
pub(crate) fn scale_keys(ui: &mut Ui) {
    // A plus is another press on each keyboard: `=` on one, `+` on the next, a shifted one there.
    let shifted = Shortcut::new(ShortcutMods::CTRL | ShortcutMods::SHIFT, Key::Char('+'));
    for (shortcut, edit) in [
        (Shortcut::ctrl('='), SettingsEdit::Larger),
        (Shortcut::ctrl('+'), SettingsEdit::Larger),
        (shifted, SettingsEdit::Larger),
        (Shortcut::ctrl('-'), SettingsEdit::Smaller),
        (Shortcut::ctrl('0'), SettingsEdit::PlainSize),
    ] {
        ui.on_shortcut_with(shortcut, OpenEdit::Keep, move |_| Action::Settings(edit));
    }
}

pub(crate) fn show(ui: &mut Ui, settings: &Settings, largest: UserScale, sheet: Sheet) {
    ui.on_key(Key::Escape, |_| Action::ToggleSheet);
    look::glass(ui, "settings", (Sizing::fixed(400.0), Sizing::HUG), |ui| {
        Scroll::vertical()
            .size((Sizing::FILL, Sizing::HUG))
            .gap(10.0)
            .show(ui, |ui| {
                plan(ui, settings);
                telescope(ui, settings);
                size(ui, settings, largest);
            });
        footer(ui, sheet);
    });
}

const NUMBER_W: f32 = 104.0;

/// The runs in the order they take turns, and whether the night has room for them.
fn plan(ui: &mut Ui, settings: &Settings) {
    Panel::hstack()
        .id_salt("head")
        .size(SizeSpec::FILL_W)
        .gap(12.0)
        .show(ui, |ui| {
            let plan = Text::new("Plan").style(&look::HEAD);
            plan.size(SizeSpec::FILL_W).show(ui);
            for title in ["Frames", "Exposure"] {
                Text::new(title)
                    .style(&look::SMALL)
                    .size((NUMBER_W, Sizing::HUG))
                    .text_align(Align::CENTER)
                    .show(ui);
            }
        });
    for filter in Filter::ALL {
        let run = settings.plan.run(filter);
        Panel::hstack()
            .id_salt(filter)
            .size(SizeSpec::FILL_W)
            .gap(12.0)
            .child_align(VAlign::Center)
            .show(ui, |ui| {
                let name = ui.intern(filter.label());
                look::filter_name(ui, filter, name, Sizing::FILL);
                DragValue::new(i32::from(run.frames))
                    .range(0.0..=200.0)
                    .speed(0.25)
                    .size((NUMBER_W, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, move |frames| {
                        Action::Settings(SettingsEdit::Frames(filter, in_range(frames)))
                    });
                DragValue::new(i32::from(run.exposure_s))
                    .range(10.0..=900.0)
                    .suffix(" s")
                    .size((NUMBER_W, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, move |seconds| {
                        Action::Settings(SettingsEdit::Exposure(filter, in_range(seconds)))
                    });
            });
    }
    let room = room(ui, settings);
    Text::new(room)
        .style(&look::SMALL)
        .size(SizeSpec::FILL_W)
        .text_wrap(TextWrap::WrapWithOverflow)
        .show(ui);
}

/// A number a drag value held to its range, which `u16` covers.
fn in_range(value: i32) -> u16 {
    u16::try_from(value).expect("a drag value holds its range")
}

/// How much of the plan the night has room for.
fn room(ui: &mut Ui, settings: &Settings) -> InternedStr {
    let planned = settings.plan.frames();
    let fitting = night::taken(settings, HOURS).all();
    match night::frames(settings).last() {
        _ if planned == 0 => ui.intern("Nothing is planned."),
        None => ui.intern("No frame fits: the target is under the limit all night."),
        Some(_) if fitting < planned => fmt!(
            ui,
            "{fitting} of {planned} frames fit before the target sinks or dawn comes."
        ),
        Some((_, end)) => {
            let Clock { hour, minute } = Clock::at(end);
            fmt!(
                ui,
                "All {planned} frames fit the night. The last ends at {hour:02}:{minute:02}."
            )
        }
    }
}

fn telescope(ui: &mut Ui, settings: &Settings) {
    Text::new("Telescope")
        .style(&look::HEAD)
        .margin((0.0, 12.0, 0.0, 0.0))
        .show(ui);
    let latitude = fmt!(ui, "{:.1}°", settings.latitude_deg);
    look::row(ui, "Latitude", latitude, |ui| {
        Slider::new(settings.latitude_deg, -90.0..=90.0)
            .step(0.1)
            .show(ui)
            .on_change(ui, |degrees| {
                Action::Settings(SettingsEdit::Latitude(degrees))
            });
    });
    let horizon = fmt!(ui, "{:.1}°", settings.horizon_deg);
    look::row(ui, "Horizon limit", horizon, |ui| {
        Slider::new(settings.horizon_deg, 0.0..=60.0)
            .step(0.5)
            .show(ui)
            .on_change(ui, |degrees| {
                Action::Settings(SettingsEdit::Horizon(degrees))
            });
    });
}

/// The text size, and why it grows no further where the window is what stops it.
fn size(ui: &mut Ui, settings: &Settings, largest: UserScale) {
    let shown = settings.fitted(largest);
    Panel::hstack()
        .id_salt("size")
        .size(SizeSpec::FILL_W)
        .margin((0.0, 12.0, 0.0, 0.0))
        .gap(8.0)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let size = Text::new("Text size").style(&look::HEAD);
            size.size(SizeSpec::FILL_W).show(ui);
            let step = |ui: &mut Ui, label: &'static str, edit: SettingsEdit, stops: UserScale| {
                Button::new()
                    .id_salt(label)
                    .label(label)
                    .size((36.0, Sizing::HUG))
                    .disabled(shown == stops)
                    .show(ui)
                    .on_click(ui, move |_| Action::Settings(edit));
            };
            step(ui, "−", SettingsEdit::Smaller, shown.stepped_down());
            let percent = fmt!(ui, "{}%", shown.percent());
            Text::new(percent)
                .style(&look::BODY)
                .size((48.0, Sizing::HUG))
                .text_align(Align::CENTER)
                .show(ui);
            step(ui, "+", SettingsEdit::Larger, largest);
        });
    if shown == largest && largest.stepped_up() != largest {
        let says = if settings.scale > largest {
            fmt!(ui, "{}% needs a larger window.", settings.scale.percent())
        } else {
            ui.intern("Larger text needs a larger window.")
        };
        Text::new(says).style(&look::SMALL).show(ui);
    }
}

/// Reset, which needs no question, as Undo stands in its place until the next change.
fn footer(ui: &mut Ui, sheet: Sheet) {
    Panel::hstack()
        .id_salt("footer")
        .size(SizeSpec::FILL_W)
        .justify(Justify::SpaceBetween)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let (says, label, action): (_, _, fn() -> Action) = match sheet.undo {
                None => ("Changes hold as you make them.", "Reset", || {
                    Action::ResetSettings
                }),
                Some(_) => ("All is as it was at first.", "Undo", || Action::UndoReset),
            };
            Text::new(says).style(&look::SMALL).show(ui);
            Button::new()
                .label(label)
                .show(ui)
                .on_click(ui, move |_| action());
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, InputEvent, Key, KeyText, Modifiers};

    use crate::app::{FirstLight, Ui, View};
    use crate::plan::{Filter, Plan, Run};
    use crate::settings::{Settings, room};

    /// A change holds at once; Reset puts all back and Undo the change again, until another change
    /// takes Undo away. Escape closes the sheet, and the settings stay.
    #[test]
    fn a_change_holds_and_a_reset_is_undone() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Tonight, h.assets());
        let mut click = |label| {
            h.session(&mut app).settle().unwrap();
            h.click(label);
            h.session(&mut app).settle().unwrap();
            *app.settings()
        };
        let stock = Settings::default();
        assert_eq!(click("Settings"), stock);
        let larger = Settings {
            scale: stock.scale.stepped_up(),
            ..stock
        };
        assert_eq!(click("+"), larger);
        assert_eq!(click("Reset"), stock);
        assert_eq!(click("Undo"), larger);
        assert_eq!(click("Reset"), stock);
        assert_eq!(click("+"), larger);
        assert_eq!(click("Reset"), stock, "a change took Undo away");
        h.key(Key::Escape);
        h.session(&mut app).settle().unwrap();
        assert!(!app.is_sheet_open());
        assert_eq!(*app.settings(), stock);
    }

    /// The stock plan's last frame ends 24,400 s in, at 03:46:40, which the clock rounds. A limit of 60° leaves room for 74 of
    /// its 100 frames, 29, 15, 15 and 15; under one of 89° the target never comes.
    #[test]
    fn the_sheet_says_what_fits() {
        let stock = Settings::default();
        let none = Run {
            exposure_s: 60,
            frames: 0,
        };
        let mut empty = Plan::default();
        for filter in Filter::ALL {
            *empty.run_mut(filter) = none;
        }
        for (settings, want) in [
            (
                stock,
                "All 100 frames fit the night. The last ends at 03:47.",
            ),
            (
                Settings {
                    horizon_deg: 60.0,
                    ..stock
                },
                "74 of 100 frames fit before the target sinks or dawn comes.",
            ),
            (
                Settings {
                    horizon_deg: 89.0,
                    ..stock
                },
                "No frame fits: the target is under the limit all night.",
            ),
            (
                Settings {
                    plan: empty,
                    ..stock
                },
                "Nothing is planned.",
            ),
        ] {
            let mut said = String::new();
            let mut h = Harness::builder(UVec2::new(100, 100))
                .mono()
                .actions()
                .build();
            h.frame(|ui: &mut Ui| {
                let text = room(ui, &settings);
                ui.text(text).clone_into(&mut said);
            });
            assert_eq!(said, want);
        }
    }

    /// A held key steps the size once for each press, also where a slow frame takes in several: 100, 110,
    /// 125 and 150 percent.
    #[test]
    fn every_press_of_a_frame_scales() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Tonight, h.assets());
        h.session(&mut app).settle().unwrap();
        h.on_input(InputEvent::ModifiersChanged(Modifiers::CTRL));
        let key = Key::Char('=');
        for repeat in [false, true, true] {
            h.on_input(InputEvent::KeyDown {
                key,
                repeat,
                physical: key,
                text: KeyText::EMPTY,
            });
        }
        h.frame_app(&mut app);
        assert_eq!(app.settings().scale.percent(), 150);
    }
}
