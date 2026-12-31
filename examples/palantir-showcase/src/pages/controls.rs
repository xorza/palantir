//! Form controls in one composition. The left column is a settings form: "Airplane mode"
//! cascade-disables the network group, and Apply starts a fake sync. The
//! right column demos ButtonTheme styling and a progress bar; below, `Expander` disclosure.

use std::time::Duration;

use palantir::{
    AnimationSpec, Axis, Border, Button, ButtonTheme, Checkbox, Chrome, ComboBox, Configure,
    DragValue, Expander, ExpanderTheme, Panel, ProgressBar, RadioGroup, RgbaF32, Separator,
    SizeSpec, Sizing, Slider, SlotDefaults, Spinner, Stack, StatefulLook, Switch, Text, TextEdit,
    TextStyleOverrides, Tooltip, WidgetId, WidgetLook, WidgetsTheme, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::Col;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

static REGIONS: [&str; 5] = [
    "Europe",
    "North America",
    "South America",
    "Asia",
    "Oceania",
];

/// How long the pretended sync takes.
const SYNC: Duration = Duration::from_millis(1500);

/// The form's radio group: when updates download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Updates {
    Automatic,
    Ask,
    Never,
}

/// The form's field, its checkbox and its first button, on screen at the first scroll, which a
/// bench's input aims at.
pub(crate) fn device_name_id() -> WidgetId {
    WidgetId::from_hash("showcase::controls::device_name")
}

pub(crate) fn metered_id() -> WidgetId {
    WidgetId::from_hash("showcase::controls::metered")
}

pub(crate) fn apply_id() -> WidgetId {
    WidgetId::from_hash("showcase::controls::apply")
}

/// What a person does at the form, past its fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlsAction {
    /// Start the pretended sync.
    Sync,
    /// Put the form as the page opened with it.
    Reset,
}

impl ControlsAction {
    pub(crate) fn apply(self, app: &mut AppState) {
        let state = &mut app.pages.controls;
        match self {
            Self::Sync => state.syncing = Some(app.now),
            Self::Reset => *state = State::default(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct State {
    device_name: String,
    airplane: bool,
    wifi: bool,
    bluetooth: bool,
    metered: bool,
    region: &'static str,
    updates: Updates,
    volume: f64,
    fps: i64,
    /// When the last sync started.
    syncing: Option<Duration>,
    progress: f32,
    /// Each disclosure demo holds one, so the state a collapsed body keeps or loses is visible.
    skipped_note: String,
    kept_note: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            device_name: String::new(),
            airplane: false,
            wifi: true,
            bluetooth: false,
            metered: false,
            region: REGIONS[0],
            updates: Updates::Automatic,
            volume: 0.6,
            fps: 120,
            syncing: None,
            progress: 0.4,
            skipped_note: String::from("type here"),
            kept_note: String::from("type here"),
        }
    }
}

impl State {
    /// How far the sync under way is at `now`, by the clock and not by an animation, which reduced
    /// motion snaps to its end.
    fn synced(&self, now: Duration) -> Option<f32> {
        let passed = now.saturating_sub(self.syncing?);
        (passed < SYNC).then(|| passed.div_duration_f32(SYNC))
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    let themes = Themes {
        accent: app.appearance.accent_button(ui.color_scheme()),
        outlined: outlined_style(k, &ui.theme_part::<WidgetsTheme>().button),
        danger: danger_style(k, &ui.theme_part::<WidgetsTheme>().button),
    };

    let s = &app.pages.controls;
    scaffold::cols(ui, |ui, col| match col {
        Col::Left => Section::new("Settings form")
            .apis(&[api!(Panel::<Stack>::disabled)])
            .show(ui, k, |ui| form(ui, k, s, &themes)),
        Col::Right => side(ui, k, s, &themes),
    });
    Section::new("Disclosure")
        .apis(&[api!(Expander::start_open), api!(Expander::keep_body)])
        .show(ui, k, |ui| disclosure(ui, k, s));
}

/// The three things an [`Expander`] decides: whether it starts open, whether its reveal animates,
/// and whether its body keeps recording while closed. A closed body that is not recorded loses
/// its widgets' state, as palantir sweeps unrecorded state.
fn disclosure(ui: &mut Ui, k: Kit, s: &State) {
    let animated = animated_expander(&ui.theme_part::<WidgetsTheme>().expander);
    scaffold::cols(ui, |ui, col| match col {
        Col::Left => {
            Expander::new("Open by default")
                .start_open(true)
                .show(ui, |ui| {
                    scaffold::note(
                        ui,
                        k,
                        "A plain section. The reveal snaps, as the stock expander theme \
                         sets no animation.",
                    );
                });
            Expander::new("Animated reveal")
                .style(&animated)
                .show(ui, |ui| {
                    scaffold::note(
                        ui,
                        k,
                        "The same widget with an animation on its theme. The first open \
                         snaps — there is no measured height to tween against yet — and every \
                         one after it animates.",
                    );
                });
        }
        Col::Right => {
            Expander::new("Skips its body")
                .start_open(true)
                .show(ui, |ui| {
                    TextEdit::new(&s.skipped_note)
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                        .on_change(ui, |v| {
                            Action::set(|pages| &mut pages.controls.skipped_note, v)
                        });
                });
            Expander::new("Keeps its body")
                .start_open(true)
                .keep_body(true)
                .show(ui, |ui| {
                    TextEdit::new(&s.kept_note)
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                        .on_change(ui, |v| {
                            Action::set(|pages| &mut pages.controls.kept_note, v)
                        });
                });
            scaffold::note(
                ui,
                k,
                "Click into both fields, collapse both, then reopen: the upper field's caret \
                 and selection are gone with its state row, and the lower one's are not.",
            );
        }
    });
}

fn animated_expander(base: &ExpanderTheme) -> ExpanderTheme {
    ExpanderTheme {
        defaults: SlotDefaults {
            transition: AnimationSpec::MEDIUM,
            ..base.defaults
        },
        ..base.clone()
    }
}

#[derive(Debug)]
struct Themes {
    accent: ButtonTheme,
    outlined: ButtonTheme,
    danger: ButtonTheme,
}

fn form(ui: &mut Ui, k: Kit, s: &State, themes: &Themes) {
    Panel::vstack()
        .size((360.0, Sizing::HUG))
        .padding(M.space.lg)
        .gap(M.space.md)
        .chrome(k.t.card())
        .show(ui, |ui| {
            group(ui, k, "DEVICE");
            TextEdit::new(&s.device_name)
                .id(device_name_id())
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| {
                    Action::set(|pages| &mut pages.controls.device_name, v)
                });

            Separator::horizontal().show(ui);
            group(ui, k, "NETWORK");
            Switch::new(s.airplane)
                .label("Airplane mode")
                .show(ui)
                .on_change(ui, |v| Action::set(|pages| &mut pages.controls.airplane, v));
            Panel::vstack()
                .size(SizeSpec::FILL_W)
                .gap(M.space.md)
                .disabled(s.airplane)
                .show(ui, |ui| {
                    Switch::new(s.wifi)
                        .label("Wi-Fi")
                        .show(ui)
                        .on_change(ui, |v| Action::set(|pages| &mut pages.controls.wifi, v));
                    Switch::new(s.bluetooth)
                        .label("Bluetooth")
                        .show(ui)
                        .on_change(ui, |v| {
                            Action::set(|pages| &mut pages.controls.bluetooth, v)
                        });
                    Checkbox::new(s.metered)
                        .id(metered_id())
                        .label("Treat as metered")
                        .show(ui)
                        .on_change(ui, |v| Action::set(|pages| &mut pages.controls.metered, v));
                    scaffold::row(ui, |ui| {
                        Text::new("Region").style(&k.t.caption()).show(ui);
                        ComboBox::new(&s.region, REGIONS, |text| *text)
                            .size((170.0, Sizing::HUG))
                            .show(ui)
                            .on_change(ui, |v| Action::set(|pages| &mut pages.controls.region, v));
                    });
                });

            Separator::horizontal().show(ui);
            group(ui, k, "UPDATES");
            RadioGroup::new(&s.updates)
                .axis(Axis::X)
                .gap(M.space.md)
                .show(ui, |ui, options| {
                    for (value, label) in [
                        (Updates::Automatic, "Automatic"),
                        (Updates::Ask, "Ask"),
                        (Updates::Never, "Never"),
                    ] {
                        options.option(value).label(label).show(ui);
                    }
                })
                .on_change(ui, |v| Action::set(|pages| &mut pages.controls.updates, v));

            Separator::horizontal().show(ui);
            group(ui, k, "AUDIO & VIDEO");
            scaffold::row(ui, |ui| {
                Slider::new(s.volume, 0.0..=1.0)
                    .size((Sizing::fill(1.0), Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |v| Action::set(|pages| &mut pages.controls.volume, v));
                let volume = fmt!(ui, "{:.0}%", s.volume * 100.0);
                Text::new(volume)
                    .style(&k.t.caption())
                    .min_size((36.0, 0.0))
                    .show(ui);
            });
            scaffold::row(ui, |ui| {
                DragValue::new(s.fps)
                    .speed(0.25)
                    .range(24.0..=240.0)
                    .decimals(0)
                    .suffix(" fps")
                    .size((110.0, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |v| Action::set(|pages| &mut pages.controls.fps, v));
                Text::new("drag to scrub, click to type")
                    .style(&k.t.caption())
                    .show(ui);
            });

            Separator::horizontal().show(ui);
            Panel::hstack().gap(M.space.sm).show(ui, |ui| {
                Button::new()
                    .id(apply_id())
                    .label("Apply")
                    .style(&themes.accent)
                    .show(ui)
                    .on_click(ui, |_| Action::Controls(ControlsAction::Sync));
                Button::new()
                    .style(&themes.outlined)
                    .label("Reset")
                    .show(ui)
                    .on_click(ui, |_| Action::Controls(ControlsAction::Reset));
                let delete = Button::new()
                    .style(&themes.danger)
                    .label("Delete profile")
                    .show(ui);
                Tooltip::on(
                    &delete,
                    "Deletes the profile. No undo — hence the danger theme.",
                )
                .show(ui);
            });

            // The bar shows only while a sync runs, so the form holds no empty track at rest.
            let Some(frac) = s.synced(ui.now()) else {
                return;
            };
            ui.request_repaint();
            ProgressBar::new(frac).show(ui);
            scaffold::row(ui, |ui| {
                Spinner::new().size(16.0).show(ui);
                let percent = fmt!(ui, "syncing {:.0}%", frac * 100.0);
                Text::new(percent).style(&k.t.caption()).show(ui);
            });
        });
}

fn side(ui: &mut Ui, k: Kit, s: &State, themes: &Themes) {
    Section::new("Button themes")
        .apis(&[api!(type ButtonTheme), api!(ButtonTheme::accent)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The default and palantir's accent, then an outlined and a danger ButtonTheme of \
                 the page's own, each beside its disabled look.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    Button::new().label("default").show(ui);
                    Button::new().label("disabled").disabled(true).show(ui);
                });
                scaffold::row(ui, |ui| {
                    Button::new().style(&themes.accent).label("accent").show(ui);
                    Button::new()
                        .style(&themes.accent)
                        .label("disabled")
                        .disabled(true)
                        .show(ui);
                });
                scaffold::row(ui, |ui| {
                    Button::new()
                        .style(&themes.outlined)
                        .label("outlined")
                        .show(ui);
                    Button::new()
                        .style(&themes.outlined)
                        .label("disabled")
                        .disabled(true)
                        .show(ui);
                });
                scaffold::row(ui, |ui| {
                    Button::new().style(&themes.danger).label("danger").show(ui);
                    Button::new()
                        .style(&themes.danger)
                        .label("disabled")
                        .disabled(true)
                        .show(ui);
                });
            });
        });

    Section::new("Progress")
        .apis(&[api!(ProgressBar::new)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A bar for work whose share is known, set here by hand. The Motion page holds the \
                 spinner, for work whose share is not.",
            );
            scaffold::well(ui, k, |ui| {
                Knob {
                    label: "done",
                    range: 0.0..=1.0,
                    step: 0.01,
                    unit: "",
                }
                .show(ui, k, s.progress)
                .on_change(ui, |v| Action::set(|pages| &mut pages.controls.progress, v));
                ProgressBar::new(s.progress).show(ui);
            });
        });
}

fn group(ui: &mut Ui, k: Kit, label: &'static str) {
    Text::new(label)
        .id_salt(label)
        .style(&k.t.caption())
        .show(ui);
}

/// Transparent fill, accent border. The border is the stock button's hairline, so every theme of
/// the page sizes a label alike.
fn outlined_style(k: Kit, base: &ButtonTheme) -> ButtonTheme {
    let accent = k.t.accent;
    let border = Border::new(accent, M.stroke.hairline);
    let chrome =
        |fill: RgbaF32, border| Chrome::rounded(fill, M.radius.control).with_border(border);
    ButtonTheme {
        unselected: StatefulLook {
            normal: WidgetLook::new(chrome(RgbaF32::TRANSPARENT, border)),
            hovered: WidgetLook::new(chrome(accent.with_alpha(0.18), border)),
            active: WidgetLook::new(chrome(accent.with_alpha(0.35), border)),
            disabled: WidgetLook {
                chrome: chrome(
                    RgbaF32::TRANSPARENT,
                    Border::new(accent.with_alpha(0.35), M.stroke.hairline),
                ),
                text: TextStyleOverrides::NONE.with_color(k.t.ink_faint),
            },
        },
        ..base.clone()
    }
}

/// The red swatch under the swatch ink, which it holds 4.5:1 against; hovered and pressed it
/// moves toward white, which only raises that contrast. A hairline of its own fill borders it, as
/// palantir's accent button does, so it sizes a label as the stock button does.
fn danger_style(k: Kit, base: &ButtonTheme) -> ButtonTheme {
    let red = k.swatch.red;
    let ink = scaffold::on_swatch_style().color;
    let look = |toward_white: f32| {
        let fill = RgbaF32::new(
            red.r + (1.0 - red.r) * toward_white,
            red.g + (1.0 - red.g) * toward_white,
            red.b + (1.0 - red.b) * toward_white,
            1.0,
        );
        WidgetLook {
            chrome: Chrome::rounded(fill, M.radius.control)
                .with_border(Border::new(fill, M.stroke.hairline)),
            text: TextStyleOverrides::NONE.with_color(ink),
        }
    };
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(0.0),
            hovered: look(0.12),
            active: look(0.24),
            disabled: base.unselected.disabled.clone(),
        },
        ..base.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::UVec2;
    use palantir::{
        AnimationSpec, ColorScheme, ExpanderTheme, Harness, Preference, Reduction, SlotDefaults,
        Theme,
    };

    use crate::pages::controls::animated_expander;
    use crate::shell::Shell;

    /// Apply runs a sync of 1.5 s, 15 frames of 100 ms, under reduced motion too, and again after.
    #[test]
    fn a_sync_takes_its_time_whatever_the_motion() {
        for motion in [Reduction::Unreduced, Reduction::Reduced] {
            let mut h = Harness::builder(UVec2::new(1000, 1600))
                .mono()
                .actions()
                .build();
            let page = Shell::page_idx("Controls").expect("the tour has the page");
            let mut shell = Shell::open(page, h.assets());
            shell.app.settings.preferences.motion = Preference::Fixed(motion);
            h.frame_app(&mut shell);
            h.frame_app(&mut shell);
            let synced = |shell: &Shell| shell.app.pages.controls.synced(shell.app.now);
            for _ in 0..2 {
                h.click("Apply");
                h.frame_app(&mut shell);
                for _ in 0..14 {
                    h.advance(Duration::from_millis(100));
                    h.frame_app(&mut shell);
                }
                let frac = synced(&shell).expect("it runs still");
                assert!((frac - 14.0 / 15.0).abs() < 1e-6, "{motion:?}: {frac}");
                h.advance(Duration::from_millis(100));
                h.frame_app(&mut shell);
                assert_eq!(synced(&shell), None, "{motion:?}");
            }
        }
    }

    /// The theme the page shows sets every lane but the reveal's transition.
    #[test]
    fn the_animated_expander_changes_its_transition_alone() {
        let dark = Theme::stock(ColorScheme::Dark).widgets.expander;
        let animated = animated_expander(&dark);
        assert_eq!(animated.defaults.transition, AnimationSpec::MEDIUM);
        assert_ne!(dark.defaults.transition, AnimationSpec::MEDIUM);
        let without = ExpanderTheme {
            defaults: SlotDefaults {
                transition: dark.defaults.transition,
                ..animated.defaults
            },
            ..animated
        };
        assert_eq!(without, dark);

        let light = Theme::stock(ColorScheme::Light).widgets.expander;
        assert_ne!(
            animated_expander(&light).looks,
            animated_expander(&dark).looks
        );
    }
}
