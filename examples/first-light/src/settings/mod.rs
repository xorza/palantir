//! Settings: the telescope mount's and its plan, checked as they are typed, saved or put back
//! together, and reset after a question; and the app's look, which holds at once. The view asks for
//! no frame of its own, so palantir's allocation gates of a still frame run on it.

pub(crate) mod config;
pub(crate) mod look_card;

use palantir::{
    BarMode, Button, Configure, DragValue, Grid, InternedStr, Panel, Scroll, Separator, Shortcut,
    SizeSpec, Sizing, Slider, Switch, Text, TextEdit, TextWrap, Tooltip, Track, VAlign, WidgetId,
    WidgetsTheme, fmt,
};

use crate::action::{Action, Ui};
use crate::dialog::Dialog;
use crate::look::appearance::Appearance;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::night::Fit;
use crate::settings::config::{Config, ConfigChange, Filter};
use crate::settings::look_card::LookCard;

const SAVE: Shortcut = Shortcut::ctrl('S');

const NAME_CHARS_MAX: usize = 24;

/// What a person does at the settings.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    /// The draft's setting takes a value.
    Set(ConfigChange),
    /// Keep the draft, if it can be.
    Save,
    /// Go back to what is saved.
    Discard,
    /// Ask before a reset.
    AskReset,
    /// Put the draft as the mount left the factory.
    Reset,
    /// The question is gone, answered or not.
    CloseQuestion,
}

#[derive(Debug, Default)]
pub(crate) struct Settings {
    saved: Config,
    draft: Config,
    /// The question before a reset is up.
    asks: bool,
}

impl Settings {
    /// What the mount does.
    pub(crate) const fn saved(&self) -> &Config {
        &self.saved
    }

    pub(crate) fn is_unsaved(&self) -> bool {
        self.draft != self.saved
    }

    fn can_save(&self) -> bool {
        self.is_unsaved() && self.draft.is_named()
    }

    pub(crate) fn update(&mut self, action: SettingsAction) {
        match action {
            SettingsAction::Set(change) => self.draft.set(change),
            SettingsAction::Save => {
                if self.can_save() {
                    self.saved.clone_from(&self.draft);
                }
            }
            SettingsAction::Discard => self.draft.clone_from(&self.saved),
            SettingsAction::AskReset => self.asks = true,
            SettingsAction::Reset => self.draft = Config::default(),
            SettingsAction::CloseQuestion => self.asks = false,
        }
    }
}

pub(crate) fn name_id() -> WidgetId {
    WidgetId::from_hash("first_light::settings::name")
}

pub(crate) fn parks_id() -> WidgetId {
    WidgetId::from_hash("first_light::settings::parks")
}

pub(crate) fn reset_id() -> WidgetId {
    WidgetId::from_hash("first_light::settings::reset")
}

pub(crate) fn show(ui: &mut Ui, k: Kit, settings: &Settings, look: LookCard<'_>) {
    ui.on_shortcut(SAVE, |_| Action::Settings(SettingsAction::Save));
    Scroll::vertical()
        .id_salt("cards")
        .size(SizeSpec::FILL)
        .bar_mode(BarMode::Overlay)
        // Keeps the overlay bar off the cards.
        .padding((0.0, 0.0, M.space.lg, 0.0))
        .show(ui, |ui| cards(ui, k, &settings.draft, look));
    Separator::horizontal().show(ui);
    footer(ui, k, settings, look.appearance);
    ask(ui, k, settings);
}

const fn set(change: ConfigChange) -> Action {
    Action::Settings(SettingsAction::Set(change))
}

/// The widest the cards run, so a wide window does not stretch a slider across it.
const CARDS_W: f32 = 1040.0;

fn cards(ui: &mut Ui, k: Kit, draft: &Config, look: LookCard<'_>) {
    let column = |salt: &'static str| {
        Panel::vstack()
            .id_salt(salt)
            .size(SizeSpec::FILL_W)
            .gap(M.space.xl)
    };
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .max_size((CARDS_W, f32::INFINITY))
        .gap(M.space.xl)
        .show(ui, |ui| {
            column("mount").show(ui, |ui| {
                mount(ui, k, draft);
                look.show(ui, k);
            });
            column("plan").show(ui, |ui| plan(ui, k, draft));
        });
}

fn mount(ui: &mut Ui, k: Kit, draft: &Config) {
    card(ui, k, "Mount", |ui| {
        let (hint, ink) = if draft.is_named() {
            ("Tonight shows this name.", k.t.ink_dim)
        } else {
            ("A mount needs a name.", k.swatch.red)
        };
        labeled(ui, k, "Name", |ui| {
            Panel::vstack()
                .size(SizeSpec::FILL_W)
                .gap(M.space.xs)
                .show(ui, |ui| {
                    TextEdit::new(&draft.name)
                        .id(name_id())
                        .max_chars(NAME_CHARS_MAX)
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                        .on_change(ui, |v| set(ConfigChange::Name(v)));
                    Text::new(hint)
                        .style(&k.t.caption().with_color(ink))
                        .show(ui);
                });
        });
        labeled(ui, k, "Latitude", |ui| {
            DragValue::new(draft.latitude_deg)
                .range(-90.0..=90.0)
                .speed(0.1)
                .decimals(1)
                .suffix("°")
                .size((96.0, Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| set(ConfigChange::Latitude(v)));
        });
        labeled(ui, k, "Horizon limit", |ui| {
            Slider::new(draft.horizon_deg, 0.0..=60.0)
                .step(0.5)
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| set(ConfigChange::Horizon(v)));
            let shown = fmt!(ui, "{:.1}°", draft.horizon_deg);
            Text::new(shown)
                .style(&k.t.mono(k.t.ink))
                .min_size((44.0, 0.0))
                .show(ui);
        });
        Switch::new(draft.parks)
            .id(parks_id())
            .label("Park while the target is under the limit")
            .show(ui)
            .on_change(ui, |v| set(ConfigChange::Parks(v)));
    });
}

/// The runs in the order they are shot, and whether the night has room for them.
fn plan(ui: &mut Ui, k: Kit, draft: &Config) {
    card(ui, k, "Plan", |ui| {
        Grid::new()
            .id_salt("runs")
            .cols(&[Track::HUG, Track::FILL, Track::FILL])
            .rows(&[Track::HUG; Filter::ALL.len() + 1])
            .gap(M.space.lg)
            .line_gap(M.space.md)
            .size(SizeSpec::FILL_W)
            .show(ui, |grid| {
                for (col, title) in [(1, "Exposure"), (2, "Frames")] {
                    grid.cell((0, col), |ui| {
                        Text::new(title)
                            .id_salt(title)
                            .style(&k.t.caption())
                            .show(ui)
                    });
                }
                for (row, filter) in (1..).zip(Filter::ALL) {
                    let run = draft.plan.run(filter);
                    grid.cell((row, 0), |ui| {
                        Text::new(filter.label())
                            .id_salt(filter)
                            .style(&k.t.dim())
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    grid.cell((row, 1), |ui| {
                        DragValue::new(i32::from(run.exposure_s))
                            .id_salt((filter, "exposure"))
                            .range(10.0..=900.0)
                            .suffix(" s")
                            .size(SizeSpec::FILL_W)
                            .show(ui)
                            .on_change(ui, move |v| {
                                set(ConfigChange::Exposure(filter, in_range(v)))
                            })
                    });
                    grid.cell((row, 2), |ui| {
                        DragValue::new(i32::from(run.frames))
                            .id_salt((filter, "frames"))
                            .range(0.0..=200.0)
                            .speed(0.25)
                            .size(SizeSpec::FILL_W)
                            .show(ui)
                            .on_change(ui, move |v| set(ConfigChange::Frames(filter, in_range(v))))
                    });
                }
            });
        let (hint, ink) = match Fit::of(draft) {
            Fit::Unplanned => (ui.intern("Nothing is planned."), k.t.ink_dim),
            Fit::Nothing => (
                ui.intern("No frame fits: the target is under the limit all night."),
                k.swatch.red,
            ),
            Fit::Some { fitting, planned } => (
                fmt!(
                    ui,
                    "{fitting} of {planned} frames fit before the target sinks or dawn comes."
                ),
                k.swatch.red,
            ),
            Fit::All(planned) => (fmt!(ui, "All {planned} frames fit the night."), k.t.ink_dim),
        };
        Text::new(hint)
            .style(&k.t.caption().with_color(ink))
            .size(SizeSpec::FILL_W)
            .text_wrap(TextWrap::WrapWithOverflow)
            .show(ui);
    });
}

/// A number a drag value held to its range, which `u16` covers.
fn in_range(value: i32) -> u16 {
    u16::try_from(value).expect("a drag value holds its range")
}

fn footer(ui: &mut Ui, k: Kit, settings: &Settings, appearance: &Appearance) {
    Panel::hstack()
        .id_salt("footer")
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let reset = Button::new()
                .id(reset_id())
                .label("Reset…")
                .show(ui)
                .on_click(ui, |_| Action::Settings(SettingsAction::AskReset));
            Tooltip::on(
                &reset,
                "Every setting as it left the factory. It asks first.",
            )
            .show(ui);
            let status = status(ui, settings);
            Text::new(status)
                .style(&k.t.caption())
                .size(SizeSpec::FILL_W)
                .show(ui);
            let accent = appearance.accent_button(ui.color_scheme());
            Button::new()
                .label("Discard")
                .disabled(!settings.is_unsaved())
                .show(ui)
                .on_click(ui, |_| Action::Settings(SettingsAction::Discard));
            Button::new()
                .label("Save")
                .style(&accent)
                .disabled(!settings.can_save())
                .show(ui)
                .on_click(ui, |_| Action::Settings(SettingsAction::Save));
        });
}

fn status(ui: &mut Ui, settings: &Settings) -> InternedStr {
    match settings.draft.changes(&settings.saved) {
        _ if !settings.draft.is_named() => ui.intern("Name the mount to save."),
        0 => ui.intern("Everything is saved."),
        1 => ui.intern("1 change to save."),
        changes => fmt!(ui, "{changes} changes to save."),
    }
}

fn ask(ui: &mut Ui, k: Kit, settings: &Settings) {
    if !settings.asks {
        return;
    }
    let danger = k.danger_button(&ui.theme_part::<WidgetsTheme>().button);
    let dialog = Dialog {
        title: "Reset every setting?",
        body: "They go back to how the mount left the factory. Nothing is kept until you save.",
    };
    let shown = dialog.show(ui, k, |ui| {
        Button::new().label("Cancel").show(ui).closes_overlay(ui);
        let reset = Button::new().label("Reset").style(&danger);
        reset
            .show(ui)
            .on_click(ui, |_| Action::Settings(SettingsAction::Reset))
            .closes_overlay(ui);
    });
    shown
        .response
        .on_close(ui, |_| Action::Settings(SettingsAction::CloseQuestion));
}

/// A titled card, as wide as its column.
fn card(ui: &mut Ui, k: Kit, title: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt(title)
        .size(SizeSpec::FILL_W)
        .padding(M.space.lg)
        .gap(M.space.md)
        .chrome(k.t.card())
        .show(ui, |ui| {
            Text::new(title).style(&k.t.strong()).show(ui);
            body(ui);
        });
}

/// A row with its name before it, so the controls of a card line up.
fn labeled(ui: &mut Ui, k: Kit, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(label)
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(label)
                .style(&k.t.dim())
                .min_size((LABEL_W, 0.0))
                .show(ui);
            body(ui);
        });
}

const LABEL_W: f32 = 96.0;

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, Key, Shortcut};

    use crate::first_light::FirstLight;
    use crate::settings::config::Config;
    use crate::settings::{name_id, parks_id, reset_id};
    use crate::view::View;

    /// A change waits for Save, a mount without a name cannot be saved, and a reset asks first and
    /// changes the draft alone.
    #[test]
    fn changes_wait_and_a_nameless_mount_is_not_saved() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Settings, h.assets());
        let settle = |h: &mut Harness<Action>, app: &mut FirstLight| {
            h.session(app).settle().unwrap();
            let held = app.settings();
            (held.draft.clone(), held.saved.clone())
        };
        let stock = Config::default();
        settle(&mut h, &mut app);

        h.click(parks_id());
        let (draft, saved) = settle(&mut h, &mut app);
        assert!(!draft.parks);
        assert_eq!(saved, stock);

        h.click(name_id());
        settle(&mut h, &mut app);
        h.key(Shortcut::ctrl('A'));
        h.key(Key::Backspace);
        settle(&mut h, &mut app);
        h.key(Shortcut::ctrl('S'));
        let (draft, saved) = settle(&mut h, &mut app);
        assert_eq!(draft.name, "");
        assert_eq!(saved, stock, "a nameless mount is not saved");

        h.type_text("Dome");
        settle(&mut h, &mut app);
        h.key(Shortcut::ctrl('S'));
        let (draft, saved) = settle(&mut h, &mut app);
        assert_eq!(saved.name, "Dome");
        assert_eq!(draft, saved);

        h.click(reset_id());
        settle(&mut h, &mut app);
        h.click("Cancel");
        assert_eq!(settle(&mut h, &mut app).0, saved, "Cancel changes nothing");
        h.click(reset_id());
        settle(&mut h, &mut app);
        h.click("Reset");
        assert_eq!(settle(&mut h, &mut app), (stock, saved));
    }
}
