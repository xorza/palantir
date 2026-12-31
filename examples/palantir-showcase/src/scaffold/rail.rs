//! The rail the tour picks its pages from, on one inset grid: the band keeps every block
//! [`INSET`] from its edges, and an item's text sits [`INSET`] inside its pill, so every text of
//! the rail starts at twice the inset. The list's scrollbar paints in a gutter outside the pills
//! ([Apple HIG, Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)).

use palantir::{
    Align, Assets, Axis, BarMode, Button, ButtonTheme, Chrome, ColorScheme, Configure, Edit,
    FontWeight, Grid, GridCell, GridScope, IconHandle, IconSet, IconTable, Panel, Preference,
    RadioGroup, RadioLook, Reduction, Response, Scroll, SegmentedTheme, SizeSpec, Sizing,
    SlotDefaults, Spacing, StatefulLook, Text, TextStyleOverrides, Tooltip, Track, UiPreferences,
    VAlign, WidgetId, WidgetLook, WidgetsTheme,
};

use crate::action::{Action, Ui};
use crate::scaffold::tokens::M;
use crate::scaffold::tokens::Tokens;
use crate::shell_action::ShellAction;

/// The rail's width: room for a preference row's name beside its [`Segmented`] track. The longest
/// name, "Transparency", takes 78 px at the caption size; the track takes the rest,
/// 312 − 3 × [`INSET`] − 78 − [`NAME_GAP`] = 190 px: three segments of 62 px inside 2 px padding,
/// leaving 5.8 px each side of the Theme row's "Light" (32 px, after its 14.4 px icon and 4 px
/// gap).
pub(crate) const WIDTH: f32 = 312.0;
/// The inset of the rail's blocks from its edges, and of an item's text from its pill.
pub(crate) const INSET: f32 = M.space.md;
/// An item's height: macOS's medium sidebar row.
const ROW: f32 = 28.0;
/// How much of the accent tints the open item's pill at rest, hovered and pressed.
const PILL_TINT: [f32; 3] = [0.16, 0.22, 0.28];

/// The rail: a surround band of [`WIDTH`] holding `body` on the inset grid. Its right edge has
/// no inset, so the list's gutter reaches it; every other block takes [`block`]'s margin.
pub(crate) fn show(ui: &mut Ui, t: Tokens, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt("rail")
        .size((WIDTH, Sizing::FILL))
        .padding((INSET, M.space.lg, 0.0, INSET))
        .gap(INSET)
        .chrome(Chrome::new(t.surround))
        .show(ui, body);
}

/// A block of the rail outside the list, held off the right edge as the list's pills are. Its
/// controls span the pills' column; a label in it takes [`label`] to sit on the items' text.
#[track_caller]
pub(crate) fn block(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .auto_id()
        .size(SizeSpec::FILL_W)
        .margin((0.0, 0.0, INSET, 0.0))
        .gap(M.space.sm)
        .show(ui, body);
}

/// A small-caps label of a block, on the items' text column.
pub(crate) fn label(ui: &mut Ui, t: Tokens, text: &'static str) {
    Text::new(text)
        .id_salt(text)
        .style(&t.heading())
        .margin((INSET, 0.0, 0.0, 0.0))
        .show(ui);
}

/// The tour's name and what it is, its text on the items' column.
pub(crate) fn brand(ui: &mut Ui, t: Tokens, title: &'static str, subtitle: &'static str) {
    Panel::vstack()
        .id_salt("brand")
        .size(SizeSpec::FILL_W)
        .padding((INSET, 0.0, INSET, 0.0))
        .gap(M.space.xxs)
        .show(ui, |ui| {
            Text::new(title)
                .style(
                    &t.body()
                        .with_font_size(M.text.title)
                        .with_weight(FontWeight::BOLD),
                )
                .show(ui);
            Text::new(subtitle).style(&t.caption()).show(ui);
        });
}

/// The scrolling list of items under `id`, an arrow group so one Tab lands in it. Its right
/// padding is the gutter the overlay scrollbar paints in, outside the pills.
pub(crate) fn list(id: WidgetId) -> Scroll<'static> {
    Scroll::vertical()
        .id(id)
        .size(SizeSpec::FILL)
        .bar_mode(BarMode::Overlay)
        .padding((0.0, 0.0, INSET, 0.0))
        .gap(M.space.xxs)
        .arrow_focus(Axis::Y)
}

/// The looks of the list's items: the menu bar's flat titles at rest, and the open one on a
/// pill the accent tints, in the ink.
#[derive(Debug)]
pub(crate) struct Navigation {
    theme: ButtonTheme,
}

impl Navigation {
    pub(crate) fn new(theme: &WidgetsTheme, t: Tokens) -> Self {
        let pill = |tint: f32| WidgetLook {
            chrome: Chrome::rounded(t.accent.with_alpha(tint), M.radius.control),
            text: TextStyleOverrides::NONE.with_color(t.ink),
        };
        let [rest, hovered, pressed] = PILL_TINT;
        let unselected = theme.menu_bar.title.unselected.clone();
        Self {
            theme: ButtonTheme {
                selected: StatefulLook {
                    normal: pill(rest),
                    hovered: pill(hovered),
                    active: pill(pressed),
                    disabled: unselected.disabled.clone(),
                },
                unselected,
                defaults: SlotDefaults {
                    padding: Spacing::xy(INSET, 0.0),
                    ..theme.menu_bar.title.defaults
                },
            },
        }
    }

    /// One item of `label` under `id`, on its pill while `open`.
    pub(crate) fn item(
        &self,
        ui: &mut Ui,
        id: WidgetId,
        label: &'static str,
        open: bool,
    ) -> Response {
        Button::new()
            .id(id)
            .label(label)
            .style(&self.theme)
            .selected(open)
            .text_align(Align::LEFT)
            .size((Sizing::FILL, ROW))
            .show(ui)
    }
}

/// The tour's five preferences (scheme, motion, transparency, power, frame rate), each a grid row
/// of its name beside a [`Segmented`] track. The names' column hugs the longest, so the tracks
/// share both edges. A press sets one for every window. Kept apart from the pages, so no demo
/// reads as one of them.
pub(crate) fn preferences(ui: &mut Ui, t: Tokens, held: UiPreferences, icons: &SchemeIcons) {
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
                .margin((INSET, 0.0, 0.0, 0.0))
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
