//! Controls: what a person sets, picks and presses.

use std::time::Duration;

use palantir::{
    AnimationSpec, Border, Button, ButtonTheme, Checkbox, Chrome, ComboBox, Configure, DragValue,
    Expander, FontWeight, Panel, ProgressBar, RadioGroup, RgbaF32, SizeSpec, Sizing, Slider,
    Spinner, StatefulLook, Switch, Text, TextEdit, TextStyleOverrides, TextWrap, Tooltip, WidgetId,
    WidgetLook, WidgetsTheme, fmt,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, note, readout, row};
use crate::style::{self, INK_ON_COLOR, RED};

const SOURCE: Source = Source {
    file: "pages/controls.rs",
    text: include_str!("controls.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    airplane: bool,
    wifi: bool,
    bluetooth: bool,
    updates: Updates,
    volume: f64,
    name: String,
    disabled: bool,
    region: &'static str,
    fps: i64,
    metered: bool,
    /// When the last sync started.
    sync: Option<Duration>,
    forgotten: String,
    kept: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Updates {
    Automatic,
    Ask,
    Never,
}

#[derive(Clone, Debug)]
pub enum Edit {
    Airplane(bool),
    Wifi(bool),
    Bluetooth(bool),
    Updates(Updates),
    Volume(f64),
    Name(String),
    Disabled(bool),
    Region(&'static str),
    Fps(i64),
    Metered(bool),
    Sync,
    Forgotten(String),
    Kept(String),
}

const REGIONS: [&str; 5] = [
    "Europe",
    "North America",
    "South America",
    "Asia",
    "Oceania",
];

impl Default for State {
    fn default() -> Self {
        Self {
            airplane: false,
            wifi: true,
            bluetooth: false,
            updates: Updates::Automatic,
            volume: 0.6,
            name: String::new(),
            disabled: false,
            region: REGIONS[0],
            fps: 120,
            metered: false,
            sync: None,
            forgotten: String::from("type here"),
            kept: String::from("type here"),
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit, now: Duration) {
        match edit {
            Edit::Airplane(on) => self.airplane = on,
            Edit::Wifi(on) => self.wifi = on,
            Edit::Bluetooth(on) => self.bluetooth = on,
            Edit::Updates(updates) => self.updates = updates,
            Edit::Volume(volume) => self.volume = volume,
            Edit::Name(name) => self.name = name,
            Edit::Disabled(on) => self.disabled = on,
            Edit::Region(region) => self.region = region,
            Edit::Fps(fps) => self.fps = fps,
            Edit::Metered(on) => self.metered = on,
            Edit::Sync => self.sync = Some(now),
            Edit::Forgotten(text) => self.forgotten = text,
            Edit::Kept(text) => self.kept = text,
        }
    }

    /// How much of the sync is done at `now`, while one runs. It goes by the clock and not by an
    /// animation, which a person can ask the system to cut short.
    fn synced(&self, now: Duration) -> Option<f32> {
        const TAKES: Duration = Duration::from_millis(1500);
        let passed = now.saturating_sub(self.sync?);
        (passed < TAKES).then(|| passed.div_duration_f32(TAKES))
    }
}

/// Two options of the form and its field, which the benches point at.
pub(crate) fn ask_id() -> WidgetId {
    WidgetId::from_hash("showcase::controls::ask")
}

pub(crate) fn never_id() -> WidgetId {
    WidgetId::from_hash("showcase::controls::never")
}

pub(crate) fn name_id() -> WidgetId {
    WidgetId::from_hash("showcase::controls::name")
}

const FORM: Demo = Demo::new("A form", SOURCE, "fn form");
const BUTTONS: Demo = Demo::new("Buttons", SOURCE, "fn buttons");
const VALUES: Demo = Demo::new("Lists and numbers", SOURCE, "fn values")
    .about("Drag the number to change it, or click it and type.");
const PROGRESS: Demo = Demo::new("Work under way", SOURCE, "fn progress");
const SECTIONS: Demo = Demo::new("Sections that open", SOURCE, "fn sections");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.controls;
    let accent = style::accent_button(&app.look.palette(ui.color_scheme()));
    FORM.show(ui, app, |ui| form(ui, state));
    BUTTONS.show_with(
        ui,
        app,
        |ui| buttons(ui, state, &accent),
        |ui| {
            Switch::new(state.disabled)
                .label("Disabled")
                .show(ui)
                .on_change(ui, |on| Action::Controls(Edit::Disabled(on)));
        },
    );
    VALUES.show(ui, app, |ui| values(ui, state));
    PROGRESS.show(ui, app, |ui| progress(ui, state));
    SECTIONS.show(ui, app, |ui| sections(ui, state));
}

fn form(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .gap(20.0)
        .show(ui, |ui| {
            group(ui, "Network", |ui| {
                Switch::new(state.airplane)
                    .label("Airplane mode")
                    .show(ui)
                    .on_change(ui, |on| Action::Controls(Edit::Airplane(on)));
                // What is in a disabled panel is disabled with it.
                Panel::vstack()
                    .gap(12.0)
                    .disabled(state.airplane)
                    .show(ui, |ui| {
                        Switch::new(state.wifi)
                            .label("Wi-Fi")
                            .show(ui)
                            .on_change(ui, |on| Action::Controls(Edit::Wifi(on)));
                        Switch::new(state.bluetooth)
                            .label("Bluetooth")
                            .show(ui)
                            .on_change(ui, |on| Action::Controls(Edit::Bluetooth(on)));
                    });
            });
            group(ui, "Updates", |ui| {
                RadioGroup::new(&state.updates)
                    .gap(12.0)
                    .show(ui, |ui, options| {
                        options
                            .option(Updates::Automatic)
                            .label("Automatic")
                            .show(ui);
                        options
                            .option(Updates::Ask)
                            .id(ask_id())
                            .label("Ask")
                            .show(ui);
                        options
                            .option(Updates::Never)
                            .id(never_id())
                            .label("Never")
                            .show(ui);
                    })
                    .on_change(ui, |updates| Action::Controls(Edit::Updates(updates)));
            });
            group(ui, "Sound", |ui| {
                let volume = fmt!(ui, "{:.0}%", 100.0 * state.volume);
                readout(ui, "Volume", volume);
                Slider::new(state.volume, 0.0..=1.0)
                    .size((Sizing::FILL, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |volume| Action::Controls(Edit::Volume(volume)));
                Text::new("Name of the room")
                    .color(style::colors(ui).dim)
                    .show(ui);
                TextEdit::new(&state.name)
                    .id(name_id())
                    .size(SizeSpec::FILL_W)
                    .show(ui)
                    .on_change(ui, |name| Action::Controls(Edit::Name(name)));
            });
        });
}

/// A card of the form.
fn group(ui: &mut Ui, title: &'static str, body: impl FnOnce(&mut Ui)) {
    style::card(ui, title, SizeSpec::FILL, 14.0, |ui| {
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(20.0)
            .gap(12.0)
            .show(ui, |ui| {
                Text::new(title).weight(FontWeight::SEMI_BOLD).show(ui);
                body(ui);
            });
    });
}

fn buttons(ui: &mut Ui, state: &State, accent: &ButtonTheme) {
    let outlined = outlined(ui);
    let danger = danger(ui);
    row(ui, |ui| {
        Button::new()
            .label("Default")
            .disabled(state.disabled)
            .show(ui);
        for (label, theme) in [("Accent", accent), ("Outlined", &outlined)] {
            Button::new()
                .id_salt(label)
                .label(label)
                .style(theme)
                .disabled(state.disabled)
                .show(ui);
        }
        let delete = Button::new()
            .label("Danger")
            .style(&danger)
            .disabled(state.disabled)
            .show(ui);
        Tooltip::on(&delete, "It would delete something, and says so first").show(ui);
    });
}

/// A theme of our own: a clear button with an edge in the accent.
fn outlined(ui: &mut Ui) -> ButtonTheme {
    let accent = ui.theme().focus_ring.color;
    let look = |fill: f32, edge: f32| WidgetLook {
        chrome: Chrome::rounded(accent.with_alpha(fill), 9.0)
            .with_border(Border::new(accent.with_alpha(edge), 1.0)),
        text: TextStyleOverrides::NONE,
    };
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(0.0, 1.0),
            hovered: look(0.18, 1.0),
            active: look(0.35, 1.0),
            disabled: look(0.0, 0.35),
        },
        ..ui.theme_part::<WidgetsTheme>().button.clone()
    }
}

/// Another: red, and lighter as it is pressed.
fn danger(ui: &mut Ui) -> ButtonTheme {
    let base = ui.theme_part::<WidgetsTheme>().button.clone();
    let look = |light: f32| {
        let lighter = |channel: f32| channel + (1.0 - channel) * light;
        let fill = RgbaF32::new(lighter(RED.r), lighter(RED.g), lighter(RED.b), 1.0);
        WidgetLook {
            chrome: Chrome::rounded(fill, 9.0).with_border(Border::new(fill, 1.0)),
            text: TextStyleOverrides::NONE.with_color(INK_ON_COLOR),
        }
    };
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(0.0),
            hovered: look(0.12),
            active: look(0.24),
            disabled: base.unselected.disabled.clone(),
        },
        ..base
    }
}

fn values(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        ComboBox::new(&state.region, REGIONS, |region| *region)
            .size((180.0, Sizing::HUG))
            .show(ui)
            .on_change(ui, |region| Action::Controls(Edit::Region(region)));
        DragValue::new(state.fps)
            .range(24.0..=240.0)
            .speed(0.25)
            .suffix(" fps")
            .size((110.0, Sizing::HUG))
            .show(ui)
            .on_change(ui, |fps| Action::Controls(Edit::Fps(fps)));
        Checkbox::new(state.metered)
            .label("Treat as metered")
            .show(ui)
            .on_change(ui, |on| Action::Controls(Edit::Metered(on)));
    });
}

fn progress(ui: &mut Ui, state: &State) {
    let done = state.synced(ui.now());
    row(ui, |ui| {
        Button::new()
            .label("Sync")
            .disabled(done.is_some())
            .show(ui)
            .on_click(ui, |_| Action::Controls(Edit::Sync));
        if let Some(done) = done {
            // The bar follows the clock, so each frame asks for the next.
            ui.request_repaint();
            Spinner::new().size(16.0).show(ui);
            Text::new(fmt!(ui, "{:.0}%", 100.0 * done)).show(ui);
        }
    });
    ProgressBar::new(done.unwrap_or(0.0)).show(ui);
}

fn sections(ui: &mut Ui, state: &State) {
    let mut animated = ui.theme_part::<WidgetsTheme>().expander.clone();
    animated.defaults.transition = AnimationSpec::MEDIUM;
    Expander::new("Opens with an animation")
        .style(&animated)
        .start_open(true)
        .show(ui, |ui| {
            Text::new("The theme says how a section opens. The stock one opens it at once.")
                .size(SizeSpec::FILL_W)
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
        });
    Expander::new("Forgets its body while closed").show(ui, |ui| {
        TextEdit::new(&state.forgotten)
            .show(ui)
            .on_change(ui, |text| Action::Controls(Edit::Forgotten(text)));
    });
    Expander::new("Keeps its body while closed")
        .keep_body(true)
        .show(ui, |ui| {
            TextEdit::new(&state.kept)
                .show(ui)
                .on_change(ui, |text| Action::Controls(Edit::Kept(text)));
        });
    note(
        ui,
        "Select some text in both fields, then close and open them: one still has its selection.",
    );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::UVec2;
    use palantir::{Harness, Preference, Reduction};

    use crate::app::Showcase;
    use crate::pages;

    /// A sync takes 1.5 s, 15 frames of 100 ms, under reduced motion too, and again after.
    #[test]
    fn a_sync_takes_its_time_whatever_the_motion() {
        for motion in [Reduction::Unreduced, Reduction::Reduced] {
            let mut h = Harness::builder(UVec2::new(1000, 2400))
                .mono()
                .actions()
                .build();
            let mut app = Showcase::open(pages::named("Controls"), h.assets());
            app.window.preferences.motion = Preference::Fixed(motion);
            h.frame_app(&mut app);
            h.frame_app(&mut app);
            for _ in 0..2 {
                h.click("Sync");
                h.frame_app(&mut app);
                for _ in 0..14 {
                    h.advance(Duration::from_millis(100));
                    h.frame_app(&mut app);
                }
                let done = app.pages.controls.synced(h.window().now());
                let done = done.expect("it runs still");
                assert!((done - 14.0 / 15.0).abs() < 1e-6, "{motion:?}: {done}");
                h.advance(Duration::from_millis(100));
                h.frame_app(&mut app);
                let done = app.pages.controls.synced(h.window().now());
                assert_eq!(done, None, "{motion:?}");
            }
        }
    }
}
