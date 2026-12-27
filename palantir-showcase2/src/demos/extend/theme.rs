//! Theme: a set of controls in a theme made here, from an accent and a few sizes.

use std::time::Duration;

use palantir::Recording;
use palantir::{
    AnimationSpec, Assets, Axis, Button, ButtonTheme, Checkbox, ColorScheme, Configure, Easing,
    FocusRingTheme, LoadedTheme, Metrics, Palette, Panel, ProgressBar, RadioGroup, RadioLook,
    RgbaF32, SizeSpec, Sizing, Slider, Switch, Text, TextEdit, Theme, ThemeEffectError, VAlign,
    WidgetId, Window, WindowSettings,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::appearance;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Number, field};
use crate::stage::{self, Demo, Preset};

#[derive(Debug)]
pub(crate) struct Themes {
    accent: RgbaF32,
    radius: f32,
    border: f32,
    fade_ms: f32,
    ring: f32,
    planet: Planet,
}

impl Default for Themes {
    fn default() -> Self {
        Self {
            accent: RgbaF32::hex(0x3b82f6),
            radius: 10.0,
            border: 1.0,
            fade_ms: 120.0,
            ring: M.stroke.line,
            planet: Planet::default(),
        }
    }
}

impl Demo for Themes {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[],
            apis: &[
                api!(type WindowSettings),
                api!(type Palette),
                api!(type Metrics),
                api!(Theme::from_parts),
                api!(ButtonTheme::accent),
                api!(type FocusRingTheme),
                api!(Window::theme),
                api!(
                    Assets::load_theme
                        as fn(&mut Assets, Theme) -> Result<LoadedTheme, ThemeEffectError>
                ),
            ],
        }),
        label: "Theme",
        blurb: "A palette and a few sizes make every widget's look; one can wear its own.",
        gestures: &[Gesture::Act("click"), Gesture::Act("Tab")],
        source: source!("src/demos/extend/theme.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Soft",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Square",
            set: |d| {
                *d = Self {
                    accent: RgbaF32::hex(0xf97316),
                    radius: 0.0,
                    border: 2.0,
                    fade_ms: 0.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Pills",
            set: |d| {
                *d = Self {
                    accent: RgbaF32::hex(0xec4899),
                    radius: 16.0,
                    border: 0.0,
                    fade_ms: 240.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Wide focus ring",
            set: |d| {
                *d = Self {
                    ring: 4.0,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let px = |range| Number {
            range,
            step: 0.5,
            unit: " px",
        };
        inspector.color(field!(accent));
        inspector.number(field!(radius), px(0.0..=16.0));
        inspector.number(field!(border), px(0.0..=3.0));
        let fade = Number {
            range: 0.0..=600.0,
            step: 20.0,
            unit: " ms",
        };
        inspector.number(field!(fade_ms), fade);
        inspector.group("The whole window");
        inspector.number(field!(ring), px(0.0..=4.0));
    }

    fn prepare(&mut self, app: &mut AppState) {
        // The framework draws the ring, from the window's theme: the tour's own.
        app.appearance.set_ring_width(self.ring);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let made = Made {
            scheme: ui.color_scheme(),
            accent: self.accent,
            radius: self.radius,
            border: self.border,
            fade_ms: self.fade_ms,
        };
        // Built when a value changes and kept in the window, not built at each record.
        ui.with_state(kept_id(), |ui, kept: &mut Option<Kept>| {
            if kept.as_ref().is_none_or(|kept| kept.made != made) {
                *kept = Some(Kept::of(made));
            }
            // An app hands its theme to `Assets::load_theme` and every widget wears it; here each
            // takes its slot by `style`, and the page around them stays as it is.
            let kept = kept.as_ref().expect("built above");
            controls(ui, k, kept, &self.planet);
        });
    }
}

/// What the theme was built from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Made {
    scheme: ColorScheme,
    accent: RgbaF32,
    radius: f32,
    border: f32,
    fade_ms: f32,
}

#[derive(Debug)]
struct Kept {
    made: Made,
    theme: Theme,
    accent: ButtonTheme,
}

impl Kept {
    fn of(made: Made) -> Self {
        // Moved to where white or black text on it can be read.
        let accent = appearance::accent_for(made.accent, made.scheme);
        let mut palette = Palette::stock(made.scheme).clone();
        palette.accent = accent;
        palette.border_focused = accent;
        let mut metrics = Metrics::DEFAULT;
        metrics.radius.control = made.radius;
        metrics.stroke.hairline = made.border;
        let fade = Duration::from_secs_f32(made.fade_ms / 1000.0);
        metrics.transition = AnimationSpec::duration(fade, Easing::OutCubic);
        Self {
            theme: Theme::from_parts(&palette, &metrics),
            accent: ButtonTheme::accent(&palette, &metrics),
            made,
        }
    }
}

fn kept_id() -> WidgetId {
    WidgetId::from_hash("showcase::theme::kept")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    Clear,
    Red,
    Blue,
}

/// What the controls set.
#[derive(Debug)]
struct Planet {
    name: String,
    filter: Filter,
    gain: f32,
    tracks: bool,
    darks: bool,
}

impl Default for Planet {
    fn default() -> Self {
        Self {
            name: String::from("Jupiter"),
            filter: Filter::Red,
            gain: 0.6,
            tracks: true,
            darks: true,
        }
    }
}

/// The planet's field at `slot` takes `value`.
fn planet_set<T: 'static>(slot: fn(&mut Planet) -> &mut T, value: T) -> Action {
    stage::change(move |demo: &mut Themes| *slot(&mut demo.planet) = value)
}

fn controls(ui: &mut Ui, k: Kit, kept: &Kept, planet: &Planet) {
    let Kept { theme, accent, .. } = kept;
    Panel::vstack()
        .size((Sizing::fixed(380.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(k.t.card())
        .show(ui, |ui| {
            Text::new("Planet session").style(&k.t.strong()).show(ui);
            TextEdit::new(&planet.name)
                .style(&theme.text_edit)
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| planet_set(|p| &mut p.name, v.to_owned()));
            RadioGroup::new(&planet.filter)
                .look(RadioLook::Segment(Some(&theme.segmented)))
                .axis(Axis::X)
                .size(SizeSpec::FILL_W)
                .show(ui, |ui, options| {
                    for (filter, label) in [
                        (Filter::Clear, "Clear"),
                        (Filter::Red, "Red"),
                        (Filter::Blue, "Blue"),
                    ] {
                        options.option(filter).label(label).show(ui);
                    }
                })
                .on_change(ui, |v| planet_set(|p| &mut p.filter, v));
            Slider::new(planet.gain, 0.0..=1.0)
                .style(&theme.slider)
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| planet_set(|p| &mut p.gain, v));
            ProgressBar::new(planet.gain)
                .style(&theme.progress_bar)
                .show(ui);
            row(ui, "marks", |ui| {
                Switch::new(planet.tracks)
                    .style(&theme.switch)
                    .label("Track it")
                    .show(ui)
                    .on_change(ui, |v| planet_set(|p| &mut p.tracks, v));
                Checkbox::new(planet.darks)
                    .style(&theme.checkbox)
                    .label("Take darks")
                    .show(ui)
                    .on_change(ui, |v| planet_set(|p| &mut p.darks, v));
            });
            row(ui, "answers", |ui| {
                Button::new().label("Start").style(accent).show(ui);
                Button::new().label("Preview").style(&theme.button).show(ui);
            });
        });
}

fn row(ui: &mut Ui, salt: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(salt)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, body);
}
