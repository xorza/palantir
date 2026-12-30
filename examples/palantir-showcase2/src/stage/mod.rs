//! A feature's page: one large stage, an inspector at its side, presets under it, and its own code
//! with the values in it.

pub(crate) mod inspector;
pub(crate) mod lexer;
pub(crate) mod listing;
pub(crate) mod ruler;
pub(crate) mod stage_action;

use std::fmt::{self, Debug, Formatter};
use std::num::NonZeroU16;

use palantir::{
    Align, BarMode, Button, Canvas, Chrome, ClipMode, Commands, Configure, Grid, GridCell,
    GridScope, Panel, Scroll, SizeSpec, Track, WidgetId,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::Entry;
use crate::look::kit::Kit;
use crate::look::quiet::Quiet;
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Pass, Pen, Shown};
use crate::stage::listing::Listing;
use crate::stage::stage_action::StageAction;

/// The code box's most height: twelve lines and its padding.
const CODE_H_MAX: f32 = 260.0;
const CODE: &str = "showcase::stage::code";
const INSPECTOR_W: f32 = 264.0;

/// A feature: what its stage shows, and the knobs that set it, which are its fields.
pub(crate) trait Demo: Default + Debug + 'static {
    const ENTRY: &'static Entry;
    /// The first is what the page opens on; one alone shows no row of presets.
    const PRESETS: &'static [Preset<Self>];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>);

    /// Ahead of the records: move what moves by the clock, and tell the app what a knob sets of it.
    /// The code under the stage starts with it.
    fn prepare(&mut self, _app: &mut AppState) {}

    /// What the page shows, and the code under it, word for word.
    fn stage(&self, ui: &mut Ui, app: &AppState, k: Kit);
}

/// A named setting of a demo's knobs, every one of them.
pub(crate) struct Preset<D> {
    pub(crate) name: &'static str,
    pub(crate) set: fn(&mut D),
}

impl<D> Debug for Preset<D> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("Preset")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// What the person did last: picked a preset, or changed a knob.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Marked {
    Preset(usize),
    Knob(&'static str),
}

impl Marked {
    const fn knob(self) -> Option<&'static str> {
        match self {
            Self::Knob(field) => Some(field),
            Self::Preset(_) => None,
        }
    }
}

/// One demo's page.
#[derive(Debug)]
struct StageState<D> {
    demo: D,
    listing: Listing,
    /// The knobs' values, as this frame's inspector draws them.
    values: Vec<Shown>,
    marked: Marked,
    #[cfg(test)]
    shake: Option<inspector::test_internals::Shake<D>>,
}

impl<D: Demo> Default for StageState<D> {
    fn default() -> Self {
        const { assert!(!D::PRESETS.is_empty(), "a page opens on its first preset") };
        let mut demo = D::default();
        (D::PRESETS[0].set)(&mut demo);
        Self {
            demo,
            listing: Listing::of(D::ENTRY.source, Some("prepare"), "stage"),
            values: Vec::new(),
            marked: Marked::Preset(0),
            #[cfg(test)]
            shake: None,
        }
    }
}

impl<D: Demo> StageState<D> {
    fn prepare(&mut self, app: &mut AppState) {
        self.demo.prepare(app);
        self.values.clear();
        self.demo.knobs(&mut Inspector {
            demo: &self.demo,
            pass: Pass::Read(&mut self.values),
            #[cfg(test)]
            shake: self.shake.as_mut(),
        });
    }

    /// The code with the knobs' values in it.
    fn code(app: &mut AppState) -> String {
        let state = app.demos.state::<Self>();
        state.listing.text(&state.values)
    }

    fn show(&self, ui: &mut Ui, app: &AppState, k: Kit) {
        let scheme = ui.color_scheme();
        Grid::new()
            .id_salt(D::ENTRY.label)
            .size(SizeSpec::FILL)
            .cols(&[Track::FILL, Track::fixed(INSPECTOR_W)])
            .rows(&[
                Track::fill(2.0),
                Track::HUG,
                Track::FILL.with_max(CODE_H_MAX),
            ])
            .gap(M.space.lg)
            .line_gap(M.space.md)
            .show(ui, |ui, grid| {
                let quiet = app.appearance.quiet(scheme);
                self.presets(ui, grid, quiet);
                self.inspector(ui, grid, k, quiet);
                // A canvas that fills has no least size, so a demo too wide for its stage is cut
                // there and leaves the page as it is.
                grid.cell(ui, GridCell::at(0, 0), |ui| {
                    Canvas::new()
                        .id_salt("stage")
                        .size(SizeSpec::FILL)
                        .chrome(surface(k))
                        .clip(ClipMode::Rounded)
                        .show(ui, |ui, _| {
                            Panel::zstack()
                                .size(SizeSpec::FILL)
                                .child_align(Align::CENTER)
                                .show(ui, |ui| self.demo.stage(ui, app, k));
                        })
                });
                grid.cell(
                    ui,
                    GridCell::at(2, 0).with_span(NonZeroU16::MIN, BOTH),
                    |ui| {
                        Panel::zstack()
                            .id(WidgetId::from_hash(CODE))
                            .size(SizeSpec::FILL)
                            .show(ui, |ui| {
                                let marked = self.marked.knob();
                                self.listing.show(ui, k, &self.values, marked, Self::code);
                            })
                    },
                );
            });
    }

    fn presets(&self, ui: &mut Ui, grid: &mut GridScope, quiet: &Quiet) {
        if D::PRESETS.len() == 1 {
            return;
        }
        grid.cell(ui, GridCell::at(1, 0), |ui| {
            Panel::wrap_hstack()
                .id_salt("presets")
                .size(SizeSpec::FILL_W)
                .gap(M.space.sm)
                .line_gap(M.space.sm)
                .show(ui, |ui| {
                    for (idx, preset) in D::PRESETS.iter().enumerate() {
                        Button::new()
                            .id_salt(preset.name)
                            .label(preset.name)
                            .style(&quiet.preset)
                            .selected(self.marked == Marked::Preset(idx))
                            .show(ui)
                            .on_click(ui, move |_| {
                                change_page(move |state: &mut Self| {
                                    (preset.set)(&mut state.demo);
                                    state.marked = Marked::Preset(idx);
                                })
                            });
                    }
                })
        });
    }

    fn inspector(&self, ui: &mut Ui, grid: &mut GridScope, k: Kit, quiet: &Quiet) {
        grid.cell(
            ui,
            GridCell::at(0, 1).with_span(BOTH, NonZeroU16::MIN),
            |ui| {
                Scroll::vertical()
                    .id_salt("inspector")
                    .size(SizeSpec::FILL)
                    .bar_mode(BarMode::Overlay)
                    .chrome(surface(k))
                    .padding(M.space.lg)
                    .gap(M.space.md)
                    .show(ui, |ui| {
                        self.demo.knobs(&mut Inspector {
                            demo: &self.demo,
                            pass: Pass::Draw(Pen {
                                ui,
                                k: &k,
                                quiet,
                                marked: self.marked,
                                drew: false,
                            }),
                            #[cfg(test)]
                            shake: None,
                        });
                    })
            },
        );
    }
}

const BOTH: NonZeroU16 = NonZeroU16::new(2).expect("two is not zero");

fn surface(k: Kit) -> Chrome {
    Chrome::rounded(k.t.surround, M.radius.card)
}

pub(crate) fn prepare<D: Demo>(app: &mut AppState) {
    app.with_demo::<StageState<D>, _>(|app, state| state.prepare(app));
}

pub(crate) fn show<D: Demo>(ui: &mut Ui, app: &AppState, k: Kit) {
    app.demos.get::<StageState<D>>().show(ui, app, k);
}

/// Demo `D` as it stands on its page.
pub(crate) fn demo<D: Demo>(app: &mut AppState) -> &mut D {
    &mut app.demos.state::<StageState<D>>().demo
}

/// A change of demo `D` as it stands on its page.
pub(crate) fn change<D: Demo>(change: impl FnOnce(&mut D) + 'static) -> Action {
    ask(|app, _| change(demo(app)))
}

/// A change that reaches past one demo, or asks something of the window.
pub(crate) fn ask(change: impl FnOnce(&mut AppState, &mut Commands<Action>) + 'static) -> Action {
    Action::Stage(StageAction::new(change))
}

/// A change of demo `D`'s page.
fn change_page<D: Demo>(change: impl FnOnce(&mut StageState<D>) + 'static) -> Action {
    ask(|app, _| change(app.demos.state()))
}

#[cfg(test)]
pub(crate) mod test_internals {
    use palantir::glam::UVec2;
    use palantir::{Harness, WidgetId};

    use crate::entry::{Entry, PageKind};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::{self, CODE, Demo, StageState};

    /// What every feature holds, checked on a demo of any type.
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct DemoCheck {
        pub(crate) entry: &'static Entry,
        /// Panics where the demo of the page breaks it.
        pub(crate) check: fn(Page),
    }

    impl DemoCheck {
        pub(crate) const fn of<D: Demo>() -> Self {
            Self {
                entry: D::ENTRY,
                check: check::<D>,
            }
        }
    }

    /// What `read` finds in the open page's demo.
    pub(crate) fn demo<D: Demo, R>(shell: &mut Shell, read: impl FnOnce(&mut D) -> R) -> R {
        read(stage::demo(&mut shell.app))
    }

    /// Set demo `D` as its preset `name` does.
    pub(crate) fn set_preset<D: Demo>(shell: &mut Shell, name: &str) {
        let preset = D::PRESETS
            .iter()
            .find(|preset| preset.name == name)
            .expect("the demo has the preset");
        demo(shell, preset.set);
    }

    /// Whether the page `source` names the last part of `api` in its code. Its imports and its list
    /// of APIs are none, as `api!` takes both.
    fn uses(source: &str, api: &str) -> bool {
        let name = api.rsplit("::").next().expect("a split has a part");
        let mut skipped_to = None;
        for line in source.lines().map(str::trim) {
            if skipped_to.is_none() {
                if line.starts_with("use ") {
                    skipped_to = Some(";");
                } else if line.starts_with("apis: &[") {
                    skipped_to = Some("],");
                } else if line.contains(name) {
                    return true;
                }
            }
            if skipped_to.is_some_and(|end| line.ends_with(end)) {
                skipped_to = None;
            }
        }
        false
    }

    #[test]
    fn an_import_or_the_list_is_no_use_of_an_api() {
        let page = "use palantir::{\n    Button, Modal,\n};\nuse palantir::Theme;\n\
                    Feature {\n    apis: &[\n        api!(type Modal),\n\
                    \x20       api!(Button::label as fn(Button, [f32; 9]) -> Button),\n    ],\n}\n\
                    Feature {\n    apis: &[api!(type Theme)],\n}\n\
                    Button::new().show(ui);\n";
        for (api, used) in [
            ("Button", true),
            ("Button::new", true),
            ("Button::label", false),
            ("Modal", false),
            ("Theme", false),
        ] {
            assert_eq!(uses(page, api), used, "{api}");
        }
    }

    /// The code uses each API the entry lists, and in every preset it names every knob drawn.
    fn check<D: Demo>(page: Page) {
        let label = D::ENTRY.label;
        let PageKind::Feature(feature) = D::ENTRY.kind else {
            panic!("{label} is no feature");
        };
        let unused: Vec<&str> = feature
            .apis
            .iter()
            .copied()
            .filter(|api| !uses(D::ENTRY.source.text, api))
            .collect();
        assert!(
            unused.is_empty(),
            "{label} lists {unused:?} and never uses them"
        );
        // The window's least size.
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(page, h.assets());
        for preset in D::PRESETS {
            demo(&mut shell, preset.set);
            h.frame_app(&mut shell);
            let state = shell.app.demos.get::<StageState<D>>();
            assert!(!state.values.is_empty(), "{label} has no knob");
            for shown in &state.values {
                assert!(
                    state.listing.fields().any(|field| field == shown.field),
                    "{label}: {}'s knob {} is not in the code",
                    preset.name,
                    shown.field
                );
            }
            let code = h.shown().response_for(WidgetId::from_hash(CODE));
            let code = code.layout_rect.expect("the page laid out");
            // The rail's 232 px and the page's 24 px of padding at each side.
            assert_eq!(code.size.w, 720.0, "{label}: {} is too wide", preset.name);
        }
        // Any setting a person can reach draws: 64 of them, each knob at an end or its middle.
        for _ in 0..64 {
            let state = shell.app.demos.state::<StageState<D>>();
            state.shake.get_or_insert_default().apply(&mut state.demo);
            h.frame_app(&mut shell);
        }
    }
}
