//! What a person sets for the whole tour, at the rail's foot: the preferences, the accent, the UI
//! scale and the diagnostics.

use palantir::{
    Align, Assets, Axis, Block, Border, Button, ButtonTheme, Checkbox, Chrome, ColorScheme,
    Configure, Edit, FontFamily, Grid, GridCell, GridScope, IconHandle, IconSet, IconTable,
    Justify, Palette, Panel, PopupTrigger, Preference, RadioGroup, RadioLook, Reduction, Response,
    SegmentedTheme, Sense, Separator, Shortcut, SizeSpec, Sizing, Spacing, Text, Tooltip, Track,
    UiPreferences, UserScale, VAlign, Vsync, WidgetId, WidgetsTheme, WindowSettings, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::look::appearance::{Appearance, SEEDS};
use crate::look::kit::Kit;
use crate::look::tokens::{M, Tokens};
use crate::shell::shell_action::{Overlay, Rescale, ShellAction};
use crate::shell::shortcuts::{
    DAMAGE_RECTS, DIM_UNDAMAGED, FRAME_STATS, SCALE_DOWN, SCALE_RESET, SCALE_UP,
};

/// The edge of an accent swatch.
const SWATCH: f32 = 20.0;
/// The dot of the accent in the rail's row.
const DOT: f32 = 12.0;

/// The panel's width: a name's column, whose longest, "Transparency", takes 78 px, beside tracks of
/// three segments.
const PANEL_W: f32 = 300.0;

/// The rail's last row: the scheme that shows and the accent, and behind it everything a person sets
/// for the whole tour.
pub(super) fn show(ui: &mut Ui, app: &AppState, k: Kit, row: &ButtonTheme) {
    let AppState {
        settings,
        appearance,
        scheme_icons,
        ..
    } = app;
    let scheme = ui.color_scheme();
    Panel::zstack()
        .id_salt("appearance")
        .size(SizeSpec::FILL_W)
        .show(ui, |ui| {
            let trigger = Button::new()
                .id(row_id())
                .label("Appearance")
                .style(row)
                .text_align(Align::LEFT)
                .size((Sizing::FILL, 28.0))
                .show(ui);
            Panel::hstack()
                .id_salt("shown")
                .align(Align::RIGHT)
                .margin((0.0, 0.0, M.space.md, 0.0))
                .gap(M.space.sm)
                .child_align(VAlign::Center)
                .show(ui, |ui| {
                    Text::new(match scheme {
                        ColorScheme::Light => "Light",
                        ColorScheme::Dark => "Dark",
                    })
                    .style(&k.t.caption())
                    .show(ui);
                    Block::new()
                        .size((DOT, DOT))
                        .chrome(Chrome::rounded(k.t.accent, DOT / 2.0))
                        .show(ui);
                });
            PopupTrigger::on(&trigger)
                .padding(M.space.lg)
                .gap(M.space.md)
                .show(ui, |ui| {
                    Panel::vstack()
                        .size((PANEL_W, Sizing::HUG))
                        .gap(M.space.md)
                        .show(ui, |ui| {
                            preferences(ui, k.t, settings.preferences, scheme_icons);
                            accent_row(ui, k, appearance);
                            ui_scale_row(ui, k, settings.user_scale);
                            Separator::horizontal().show(ui);
                            diagnostics(ui, settings);
                        });
                });
        });
}

/// The rail's Appearance row.
pub(super) fn row_id() -> WidgetId {
    WidgetId::from_hash("showcase::rail::appearance")
}

/// The stock accent, then each seed of [`SEEDS`], as the shown scheme solves it; the one in use
/// is ringed in the ink.
fn accent_row(ui: &mut Ui, k: Kit, look: &Appearance) {
    let scheme = ui.color_scheme();
    let cur = look.seed();
    Panel::hstack()
        .id_salt("accents")
        .size(SizeSpec::FILL_W)
        .justify(Justify::SpaceBetween)
        .show(ui, |ui| {
            let stock = (None, Palette::stock(scheme).accent);
            let seeds = SEEDS
                .iter()
                .zip(look.seed_accents(scheme))
                .map(|(&seed, &accent)| (Some(seed), accent));
            for (idx, (seed, accent)) in [stock].into_iter().chain(seeds).enumerate() {
                let ring = if seed == cur {
                    Border::new(k.t.ink, M.stroke.line)
                } else {
                    Border::NONE
                };
                Block::new()
                    .id(accent_id(idx))
                    .size(SWATCH)
                    .sense(Sense::CLICK)
                    .focusable(true)
                    .chrome(Chrome::rounded(accent, SWATCH / 2.0).with_border(ring))
                    .show(ui)
                    .on_click(ui, move |_| Action::Shell(ShellAction::SetSeed(seed)));
            }
        });
}

/// The id of the accent swatch at `idx`: the stock accent, then each seed of [`SEEDS`].
pub(super) fn accent_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::rail::accent", idx))
}

/// The UI-scale stepper: `−  100%  +`. The readout only reads: a scrubbable value would
/// re-lay-out under the pointer mid-drag.
fn ui_scale_row(ui: &mut Ui, k: Kit, scale: UserScale) {
    let title = &ui.theme_part::<WidgetsTheme>().menu_bar.title;
    let step = ButtonTheme {
        selected: title.unselected.clone(),
        ..title.clone()
    };
    Panel::hstack()
        .id_salt("ui scale")
        .size(SizeSpec::FILL_W)
        .gap(M.space.xs)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new("UI scale")
                .style(&k.t.caption())
                .size(SizeSpec::FILL_W)
                .show(ui);
            Button::new()
                .style(&step)
                .label("−")
                .show(ui)
                .on_click(ui, |_| Action::Shell(ShellAction::Rescale(Rescale::Down)));
            // Fixed width, mono: the readout's width changes between 90% and 100%.
            Text::new(fmt!(ui, "{}%", scale.percent()))
                .family(FontFamily::MONO)
                .font_size(M.text.caption)
                .size((34.0, Sizing::HUG))
                .text_align(Align::CENTER)
                .show(ui);
            let up = Button::new()
                .style(&step)
                .label("+")
                .show(ui)
                .on_click(ui, |_| Action::Shell(ShellAction::Rescale(Rescale::Up)));
            Tooltip::on(
                &up,
                fmt!(
                    ui,
                    "UI scale: {} and {}, {} resets",
                    SCALE_UP,
                    SCALE_DOWN,
                    SCALE_RESET
                ),
            )
            .show(ui);
        });
}

/// The debug overlays and vsync, each overlay with its key.
fn diagnostics(ui: &mut Ui, settings: &WindowSettings) {
    for (overlay, name, key) in [
        (Overlay::DamageRects, "Damage rects", DAMAGE_RECTS),
        (Overlay::DimUndamaged, "Dim undamaged", DIM_UNDAMAGED),
        (Overlay::FrameStats, "Frame stats", FRAME_STATS),
    ] {
        let label = fmt!(ui, "{name}  {}", Shortcut::key(key));
        Checkbox::new(overlay.is_on(settings.debug_overlay))
            .id_salt(name)
            .label(label)
            .show(ui)
            .on_change(ui, move |_| {
                Action::Shell(ShellAction::ToggleOverlay(overlay))
            });
    }
    // Turning vsync off shows in the frame stats as the rate leaving the refresh cap.
    Checkbox::new(settings.vsync == Vsync::On)
        .label("Vsync")
        .show(ui)
        .on_change(ui, |on| {
            let vsync = if on { Vsync::On } else { Vsync::Off };
            Action::Shell(ShellAction::SetVsync(vsync))
        });
}

/// The tour's five preferences (scheme, motion, transparency, power, frame rate), each a grid row
/// of its name beside a [`Segmented`] track. The names' column hugs the longest, so the tracks
/// share both edges. A press sets one for every window.
fn preferences(ui: &mut Ui, t: Tokens, held: UiPreferences, icons: &SchemeIcons) {
    Grid::new()
        .id_salt("preferences")
        .cols(&[Track::HUG, Track::FILL])
        .rows(&[Track::HUG; 5])
        .gap(NAME_GAP)
        .line_gap(M.space.sm)
        .size(SizeSpec::FILL_W)
        .show(ui, |grid| {
            let track = Segmented::new(&grid.ui().theme_part(), t);
            preference_rows(grid, &track, held, icons);
        });
}

/// The rows of [`preferences`], each setting its preference.
fn preference_rows(
    grid: &mut GridScope<'_, Ui>,
    track: &Segmented,
    held: UiPreferences,
    icons: &SchemeIcons,
) {
    let ui = grid.ui();
    let system = ui.system_reductions();
    let saves_power = ui.reductions().power.is_reduced();
    let follows_scheme = match ui.system_color_scheme() {
        Some(ColorScheme::Light) => "Follows the system, light now",
        Some(ColorScheme::Dark) => "Follows the system, dark now",
        None => "Follows the system, which reports no scheme: dark until it does",
    };
    track
        .row(
            grid,
            PreferenceRow {
                row: 0,
                label: "Theme",
                choices: [
                    (Preference::System, "Auto"),
                    (Preference::Fixed(ColorScheme::Light), "Light"),
                    (Preference::Fixed(ColorScheme::Dark), "Dark"),
                ],
                icons: Some([icons.auto, icons.light, icons.dark]),
                cur: held.scheme,
                follows: follows_scheme,
            },
        )
        .on_change(grid.ui(), |v| Action::Shell(ShellAction::SetScheme(v)));
    track
        .row(
            grid,
            PreferenceRow {
                row: 1,
                label: "Motion",
                choices: REDUCE,
                icons: None,
                cur: held.motion,
                follows: if saves_power {
                    "Follows the system, transitions snap under reduced power"
                } else {
                    follows_reduction(system.motion.is_reduced())
                },
            },
        )
        .on_change(grid.ui(), |v| Action::Shell(ShellAction::SetMotion(v)));
    track
        .row(
            grid,
            PreferenceRow {
                row: 2,
                label: "Transparency",
                choices: REDUCE,
                icons: None,
                cur: held.transparency,
                follows: if saves_power {
                    "Follows the system, less now under reduced power"
                } else {
                    follows_reduction(system.transparency.is_reduced())
                },
            },
        )
        .on_change(grid.ui(), |v| {
            Action::Shell(ShellAction::SetTransparency(v))
        });
    track
        .row(
            grid,
            PreferenceRow {
                row: 3,
                label: "Power",
                choices: REDUCE,
                icons: None,
                cur: held.power,
                follows: follows_reduction(system.power.is_reduced()),
            },
        )
        .on_change(grid.ui(), |v| Action::Shell(ShellAction::SetPower(v)));
    track
        .row(
            grid,
            PreferenceRow {
                row: 4,
                label: "Frame rate",
                choices: REDUCE,
                icons: None,
                cur: held.frame_rate,
                follows: if saves_power {
                    "Follows the power, 30 Hz now"
                } else {
                    "Follows the power, full now"
                },
            },
        )
        .on_change(grid.ui(), |v| Action::Shell(ShellAction::SetFrameRate(v)));
}

/// The choices of a [`Preference<Reduction>`] under the name of what it reduces: "Less", not "On"
/// under a "Reduce …" name, so the segment says what it does without the name.
const REDUCE: [(Preference<Reduction>, &str); 3] = [
    (Preference::System, "Auto"),
    (Preference::Fixed(Reduction::Unreduced), "Full"),
    (Preference::Fixed(Reduction::Reduced), "Less"),
];

/// What following the system shows now, where the system asks for a reduction or not.
const fn follows_reduction(reduced: bool) -> &'static str {
    if reduced {
        "Follows the system, less now"
    } else {
        "Follows the system, full now"
    }
}

/// The space between a preference's name and its track.
const NAME_GAP: f32 = M.space.sm;
/// A segment's height, inside the track's padding.
const SEGMENT: f32 = 20.0;

/// One preference's row: its label, three choices with their text and optional icons, the one
/// held now, and the tooltip on the first, which follows the system.
#[derive(Clone, Copy, Debug)]
struct PreferenceRow<T> {
    row: u16,
    label: &'static str,
    choices: [(T, &'static str); 3],
    icons: Option<[IconHandle; 3]>,
    cur: T,
    follows: &'static str,
}

/// The preference rows' track: the stock segmented look at the caption size, with no padding in a
/// segment, so the widest choice fits its third of the track.
#[derive(Debug)]
struct Segmented {
    style: SegmentedTheme,
    t: Tokens,
}

impl Segmented {
    fn new(theme: &WidgetsTheme, t: Tokens) -> Self {
        let mut style = theme.segmented.clone();
        let segment = &mut style.segment;
        for pack in [&mut segment.selected, &mut segment.unselected] {
            for look in pack.each_mut() {
                look.text = look.text.with_font_size(M.text.caption);
            }
        }
        segment.defaults.padding = Spacing::ZERO;
        Self { style, t }
    }

    /// `spec`'s row: its label beside a segment per choice, its current one checked. The track is a
    /// radio group, so one Tab lands in it and an arrow picks (WAI-ARIA APG, Radio Group). The first
    /// segment follows the system, and its tooltip says what that shows now.
    fn row<T: Copy + PartialEq + 'static>(
        &self,
        grid: &mut GridScope<'_, Ui>,
        spec: PreferenceRow<T>,
    ) -> Response<Edit<T>> {
        let PreferenceRow {
            row,
            label,
            choices,
            icons,
            cur,
            follows,
        } = spec;
        grid.cell(GridCell::at(row, 0), |ui| {
            Text::new(label)
                .id_salt(label)
                .style(&self.t.caption())
                .align(VAlign::Center)
                .show(ui)
        });
        grid.cell(GridCell::at(row, 1), |ui| {
            RadioGroup::new(&cur)
                .look(RadioLook::Segment(Some(&self.style)))
                .axis(Axis::X)
                .id_salt((label, "track"))
                .size(SizeSpec::FILL_W)
                .show(ui, |ui, options| {
                    for (idx, (choice, text)) in choices.into_iter().enumerate() {
                        let mut option = options.option(choice).label(text);
                        if let Some(icons) = icons {
                            option = option.icon(icons[idx]);
                        }
                        let segment = option.size((Sizing::FILL, SEGMENT)).show(ui);
                        if idx == 0 {
                            Tooltip::on(&segment, follows).show(ui);
                        }
                    }
                })
        })
    }
}

/// The Theme row's icons, a monitor for the system's scheme, a sun for light and a moon for
/// dark, as most theme switchers mark the three: single-color outlines, so each takes its
/// label's ink.
#[derive(Debug)]
pub(crate) struct SchemeIcons {
    #[expect(dead_code, reason = "held so its icons stay loaded")]
    set: IconSet,
    auto: IconHandle,
    light: IconHandle,
    dark: IconHandle,
}

impl SchemeIcons {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        let set = assets.load_icons(
            IconTable::from_svgs([
                ("auto", MONITOR_SVG),
                ("light", SUN_SVG),
                ("dark", MOON_SVG),
            ])
            .expect("the bundled icons are readable SVGs with distinct names"),
        );
        let handle = |name| set.by_name(name).expect("bundled icon");
        Self {
            auto: handle("auto"),
            light: handle("light"),
            dark: handle("dark"),
            set,
        }
    }
}

const MONITOR_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<rect x="3" y="4" width="18" height="12" rx="2" fill="none" stroke="#fff" stroke-width="2"/>
<path d="M8 20h8M12 16v4" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

const SUN_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<circle cx="12" cy="12" r="4" fill="none" stroke="#fff" stroke-width="2"/>
<path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

const MOON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" fill="none" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>
</svg>"##;
