//! Settings: a telescope mount's, checked as they are typed, saved or put back together, and reset
//! after a question. At rest it asks for no frame, so palantir's frame benches run on it.

use palantir::{
    Axis, BarMode, Button, Checkbox, ComboBox, Configure, DragValue, InternedStr, Key, Panel,
    RadioGroup, RadioLook, Scroll, Separator, Shortcut, SizeSpec, Sizing, Slider, Switch, Text,
    TextEdit, Tooltip, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::dialog::Dialog;
use crate::entry::{Entry, Gesture, PageKind, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::samples::part::{self, Part};
use crate::samples::{card, labeled};

pub(crate) const ENTRY: &Entry = &Entry {
    kind: PageKind::Sample,
    label: "Settings",
    blurb: "A telescope mount's settings, checked as you type and saved together.",
    gestures: &[
        Gesture::Chord(SAVE),
        Gesture::Chord(Shortcut::key(Key::Tab)),
    ],
    source: source!("src/samples/settings.rs"),
    prepare: |_| {},
    show,
};

const SAVE: Shortcut = Shortcut::ctrl('S');

static BANDS: [&str; 3] = ["Automatic", "2.4 GHz", "5 GHz"];

const NAME_CHARS_MAX: usize = 24;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Updates {
    Automatic,
    Ask,
    Never,
}

/// What the mount keeps.
#[derive(Clone, Debug, PartialEq)]
struct Config {
    name: String,
    owner: String,
    latitude: f64,
    radios_off: bool,
    wifi: bool,
    bluetooth: bool,
    remote: bool,
    band: &'static str,
    slew: f32,
    horizon: f32,
    backlash: i64,
    updates: Updates,
    parks: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: String::from("West pier"),
            owner: String::new(),
            latitude: 48.2,
            radios_off: false,
            wifi: true,
            bluetooth: false,
            remote: false,
            band: BANDS[0],
            slew: 4.0,
            horizon: 15.0,
            backlash: 12,
            updates: Updates::Ask,
            parks: true,
        }
    }
}

impl Config {
    fn is_named(&self) -> bool {
        !self.name.trim().is_empty()
    }

    fn set(&mut self, change: ConfigChange) {
        match change {
            ConfigChange::Name(name) => self.name = name,
            ConfigChange::Owner(owner) => self.owner = owner,
            ConfigChange::Latitude(latitude) => self.latitude = latitude,
            ConfigChange::RadiosOff(off) => self.radios_off = off,
            ConfigChange::Wifi(on) => self.wifi = on,
            ConfigChange::Bluetooth(on) => self.bluetooth = on,
            ConfigChange::Remote(on) => self.remote = on,
            ConfigChange::Band(band) => self.band = band,
            ConfigChange::Slew(slew) => self.slew = slew,
            ConfigChange::Horizon(horizon) => self.horizon = horizon,
            ConfigChange::Backlash(backlash) => self.backlash = backlash,
            ConfigChange::Updates(updates) => self.updates = updates,
            ConfigChange::Parks(parks) => self.parks = parks,
        }
    }

    /// How many settings differ from `other`'s.
    fn changes(&self, other: &Self) -> usize {
        [
            self.name != other.name,
            self.owner != other.owner,
            self.latitude != other.latitude,
            self.radios_off != other.radios_off,
            self.wifi != other.wifi,
            self.bluetooth != other.bluetooth,
            self.remote != other.remote,
            self.band != other.band,
            self.slew != other.slew,
            self.horizon != other.horizon,
            self.backlash != other.backlash,
            self.updates != other.updates,
            self.parks != other.parks,
        ]
        .into_iter()
        .filter(|&differs| differs)
        .count()
    }
}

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

/// A setting and the value it takes.
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigChange {
    Name(String),
    Owner(String),
    Latitude(f64),
    RadiosOff(bool),
    Wifi(bool),
    Bluetooth(bool),
    Remote(bool),
    Band(&'static str),
    Slew(f32),
    Horizon(f32),
    Backlash(i64),
    Updates(Updates),
    Parks(bool),
}

#[derive(Debug, Default)]
pub(crate) struct Settings {
    saved: Config,
    draft: Config,
    /// The question before a reset is up.
    asks: bool,
}

impl Settings {
    fn can_save(&self) -> bool {
        self.draft != self.saved && self.draft.is_named()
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
    WidgetId::from_hash("showcase::settings::name")
}

/// The field that starts empty, a box and a button: what a bench's input aims at.
pub(crate) fn owner_id() -> WidgetId {
    WidgetId::from_hash("showcase::settings::owner")
}

pub(crate) fn remote_id() -> WidgetId {
    WidgetId::from_hash("showcase::settings::remote")
}

pub(crate) fn parks_id() -> WidgetId {
    WidgetId::from_hash("showcase::settings::parks")
}

pub(crate) fn reset_id() -> WidgetId {
    WidgetId::from_hash("showcase::settings::reset")
}

fn show(ui: &mut Ui, app: &AppState, k: Kit) {
    let settings = &app.samples.settings;
    ui.on_shortcut(SAVE, |_| Action::Settings(SettingsAction::Save));
    Scroll::vertical()
        .id_salt("cards")
        .size(SizeSpec::FILL)
        .bar_mode(BarMode::Overlay)
        // Keeps the overlay bar off the cards.
        .padding((0.0, 0.0, M.space.lg, 0.0))
        .show(ui, |ui| cards(ui, app, k, &settings.draft));
    Separator::horizontal().show(ui);
    footer(ui, app, k, settings);
    ask(ui, k, settings);
}

const fn set(change: ConfigChange) -> Action {
    Action::Settings(SettingsAction::Set(change))
}

/// The widest the cards run, so a wide window does not stretch a slider across it.
const CARDS_W: f32 = 1040.0;

fn cards(ui: &mut Ui, app: &AppState, k: Kit, draft: &Config) {
    let column = |salt: &'static str| {
        Panel::vstack()
            .id_salt(salt)
            .size(SizeSpec::FILL_W)
            .gap(M.space.xl)
    };
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .max_size((CARDS_W, f32::INFINITY))
        // Room for the labels over the first cards, which the scroll would cut.
        .padding((0.0, part::RISE, 0.0, 0.0))
        .gap(M.space.xl)
        .show(ui, |ui| {
            column("who").show(ui, |ui| {
                Part::of(Page::TextField, SizeSpec::FILL_W)
                    .show(ui, app, k, |ui, _| mount(ui, k, draft));
                Part::of(Page::Values, SizeSpec::FILL_W)
                    .show(ui, app, k, |ui, _| motion(ui, k, draft));
            });
            column("how").show(ui, |ui| {
                Part::of(Page::Choices, SizeSpec::FILL_W)
                    .show(ui, app, k, |ui, _| connection(ui, k, draft));
                card(ui, k, "Upkeep", Sizing::HUG, |ui| upkeep(ui, k, draft));
            });
        });
}

fn mount(ui: &mut Ui, k: Kit, draft: &Config) {
    card(ui, k, "Mount", Sizing::HUG, |ui| {
        let (hint, ink) = if draft.is_named() {
            ("Others on the network see this name.", k.t.ink_dim)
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
        labeled(ui, k, "Owner", |ui| {
            TextEdit::new(&draft.owner)
                .id(owner_id())
                .placeholder("optional")
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| set(ConfigChange::Owner(v)));
        });
        labeled(ui, k, "Latitude", |ui| {
            DragValue::new(draft.latitude)
                .range(-90.0..=90.0)
                .speed(0.1)
                .decimals(1)
                .suffix("°")
                .size((Sizing::fixed(96.0), Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| set(ConfigChange::Latitude(v)));
        });
    });
}

fn motion(ui: &mut Ui, k: Kit, draft: &Config) {
    let slider =
        |ui: &mut Ui, value: f32, change: fn(f32) -> ConfigChange, range, unit: &'static str| {
            Slider::new(value, range)
                .step(0.5)
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, move |value| set(change(value)));
            let shown = fmt!(ui, "{value:.1}{unit}");
            Text::new(shown)
                .style(&k.t.mono(k.t.ink))
                .min_size((56.0, 0.0))
                .show(ui);
        };
    card(ui, k, "Motion", Sizing::HUG, |ui| {
        labeled(ui, k, "Slew rate", |ui| {
            slider(ui, draft.slew, ConfigChange::Slew, 0.5..=9.0, " °/s");
        });
        labeled(ui, k, "Horizon limit", |ui| {
            slider(ui, draft.horizon, ConfigChange::Horizon, 0.0..=45.0, "°");
        });
        labeled(ui, k, "Backlash", |ui| {
            DragValue::new(draft.backlash)
                .range(0.0..=120.0)
                .speed(0.25)
                .decimals(0)
                .suffix("″")
                .size((Sizing::fixed(96.0), Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| set(ConfigChange::Backlash(v)));
        });
    });
}

fn connection(ui: &mut Ui, k: Kit, draft: &Config) {
    card(ui, k, "Connection", Sizing::HUG, |ui| {
        Switch::new(draft.radios_off)
            .label("All radios off")
            .show(ui)
            .on_change(ui, |v| set(ConfigChange::RadiosOff(v)));
        Separator::horizontal().show(ui);
        Panel::vstack()
            .id_salt("radios")
            .size(SizeSpec::FILL_W)
            .gap(M.space.md)
            .disabled(draft.radios_off)
            .show(ui, |ui| {
                Switch::new(draft.wifi)
                    .label("Wi-Fi")
                    .show(ui)
                    .on_change(ui, |v| set(ConfigChange::Wifi(v)));
                Switch::new(draft.bluetooth)
                    .label("Bluetooth")
                    .show(ui)
                    .on_change(ui, |v| set(ConfigChange::Bluetooth(v)));
                Checkbox::new(draft.remote)
                    .id(remote_id())
                    .label("Others may move the mount")
                    .show(ui)
                    .on_change(ui, |v| set(ConfigChange::Remote(v)));
                labeled(ui, k, "Band", |ui| {
                    ComboBox::new(&draft.band, BANDS, |text| *text)
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                        .on_change(ui, |v| set(ConfigChange::Band(v)));
                });
            });
    });
}

fn upkeep(ui: &mut Ui, k: Kit, draft: &Config) {
    labeled(ui, k, "Updates", |ui| {
        RadioGroup::new(&draft.updates)
            .look(RadioLook::Segment(None))
            .axis(Axis::X)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui, options| {
                for (value, label) in [
                    (Updates::Automatic, "Auto"),
                    (Updates::Ask, "Ask"),
                    (Updates::Never, "Never"),
                ] {
                    options.option(value).label(label).show(ui);
                }
            })
            .on_change(ui, |v| set(ConfigChange::Updates(v)));
    });
    Switch::new(draft.parks)
        .id(parks_id())
        .label("Park the mount at dawn")
        .show(ui)
        .on_change(ui, |v| set(ConfigChange::Parks(v)));
}

fn footer(ui: &mut Ui, app: &AppState, k: Kit, settings: &Settings) {
    Panel::hstack()
        .id_salt("footer")
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Part::of(Page::Overlays, SizeSpec::HUG)
                .small()
                .show(ui, app, k, |ui, _| {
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
                });
            let status = status(ui, settings);
            Text::new(status)
                .style(&k.t.caption())
                .size(SizeSpec::FILL_W)
                .show(ui);
            let accent = app.appearance.accent_button(ui.color_scheme());
            Part::of(Page::Buttons, SizeSpec::HUG)
                .small()
                .show(ui, app, k, |ui, _| {
                    Panel::hstack().gap(M.space.sm).show(ui, |ui| {
                        let discard = Button::new()
                            .label("Discard")
                            .disabled(settings.draft == settings.saved);
                        discard
                            .show(ui)
                            .on_click(ui, |_| Action::Settings(SettingsAction::Discard));
                        let save = Button::new()
                            .label("Save")
                            .style(&accent)
                            .disabled(!settings.can_save());
                        save.show(ui)
                            .on_click(ui, |_| Action::Settings(SettingsAction::Save));
                    });
                });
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
    let danger = k.danger_button(&ui.theme().button);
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

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, Key, Shortcut};

    use crate::page::Page;
    use crate::samples::settings::{
        BANDS, Config, ConfigChange, Updates, name_id, remote_id, reset_id,
    };
    use crate::shell::Shell;

    #[test]
    fn each_setting_counts_as_one_change() {
        let stock = Config::default();
        assert_eq!(stock.changes(&stock), 0);
        let named = Config {
            name: String::from("x"),
            ..stock.clone()
        };
        assert_eq!(named.changes(&stock), 1);
        let both = Config {
            parks: false,
            ..named
        };
        assert_eq!(both.changes(&stock), 2);
    }

    /// Whether a change took in a config.
    type Took = fn(&Config) -> bool;

    /// Each change sets its own setting and no other: alone it is one change of the stock ones, and
    /// all of them make the whole of `set`.
    #[test]
    fn each_change_sets_its_own_setting() {
        let stock = Config::default();
        let set = Config {
            name: String::from("Dome"),
            owner: String::from("Ada"),
            latitude: -12.5,
            radios_off: true,
            wifi: false,
            bluetooth: true,
            remote: true,
            band: BANDS[2],
            slew: 6.5,
            horizon: 20.0,
            backlash: 7,
            updates: Updates::Never,
            parks: false,
        };
        assert_eq!(set.changes(&stock), 13, "each differs from the stock one");
        let mut all = stock.clone();
        let each: [(ConfigChange, Took); 13] = [
            (ConfigChange::Name(String::from("Dome")), |c| {
                c.name == "Dome"
            }),
            (ConfigChange::Owner(String::from("Ada")), |c| {
                c.owner == "Ada"
            }),
            (ConfigChange::Latitude(-12.5), |c| c.latitude == -12.5),
            (ConfigChange::RadiosOff(true), |c| c.radios_off),
            (ConfigChange::Wifi(false), |c| !c.wifi),
            (ConfigChange::Bluetooth(true), |c| c.bluetooth),
            (ConfigChange::Remote(true), |c| c.remote),
            (ConfigChange::Band(BANDS[2]), |c| c.band == BANDS[2]),
            (ConfigChange::Slew(6.5), |c| c.slew == 6.5),
            (ConfigChange::Horizon(20.0), |c| c.horizon == 20.0),
            (ConfigChange::Backlash(7), |c| c.backlash == 7),
            (ConfigChange::Updates(Updates::Never), |c| {
                c.updates == Updates::Never
            }),
            (ConfigChange::Parks(false), |c| !c.parks),
        ];
        for (change, took) in each {
            let mut one = stock.clone();
            one.set(change.clone());
            assert!(took(&one), "{change:?}");
            assert_eq!(one.changes(&stock), 1, "{change:?}");
            all.set(change);
        }
        assert_eq!(all, set);
    }

    /// A change waits for Save, a mount without a name cannot be saved, and a reset asks first and
    /// changes the draft alone.
    #[test]
    fn changes_wait_and_a_nameless_mount_is_not_saved() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Settings, h.assets());
        let settle = |h: &mut Harness<Action>, shell: &mut Shell| {
            h.session(shell).settle().unwrap();
            let held = &shell.app.samples.settings;
            (held.draft.clone(), held.saved.clone())
        };
        let stock = Config::default();
        settle(&mut h, &mut shell);

        h.click(remote_id());
        let (draft, saved) = settle(&mut h, &mut shell);
        assert!(draft.remote);
        assert_eq!(saved, stock);

        h.click(name_id());
        settle(&mut h, &mut shell);
        h.key(Shortcut::ctrl('A'));
        h.key(Key::Backspace);
        settle(&mut h, &mut shell);
        h.key(Shortcut::ctrl('S'));
        let (draft, saved) = settle(&mut h, &mut shell);
        assert_eq!(draft.name, "");
        assert_eq!(saved, stock, "a nameless mount is not saved");

        h.type_text("Dome");
        settle(&mut h, &mut shell);
        h.key(Shortcut::ctrl('S'));
        let (draft, saved) = settle(&mut h, &mut shell);
        assert_eq!(saved.name, "Dome");
        assert_eq!(draft, saved);

        h.click(reset_id());
        settle(&mut h, &mut shell);
        h.click("Cancel");
        assert_eq!(
            settle(&mut h, &mut shell).0,
            saved,
            "Cancel changes nothing"
        );
        h.click(reset_id());
        settle(&mut h, &mut shell);
        h.click("Reset");
        assert_eq!(settle(&mut h, &mut shell), (stock, saved));
    }
}
