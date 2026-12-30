//! Drag: a night's pictures, carried to the tray that keeps them or the one that does not.

use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::{
    Align, Block, Border, Canvas, CanvasScope, Chrome, Configure, CursorIcon, Drag, DragPhase,
    Panel, PointerButton, Response, RgbaF32, Sense, Text, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::change;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

/// Which way a picture moves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Along {
    Both,
    X,
    Y,
}
const ALONGS: [Choice<Along>; 3] = [
    choice!("Both", Along::Both),
    choice!("X", Along::X),
    choice!("Y", Along::Y),
];

#[derive(Debug)]
pub(crate) struct DragDemo {
    along: Along,
    snap: f32,
    returns: bool,
    cursor: bool,
    shots: [Shot; 4],
}

impl Default for DragDemo {
    fn default() -> Self {
        Self {
            along: Along::Both,
            snap: 0.0,
            returns: true,
            cursor: true,
            shots: [
                Shot::at(0.0, 0.0),
                Shot::at(104.0, 0.0),
                Shot::at(0.0, 96.0),
                Shot::at(104.0, 96.0),
            ],
        }
    }
}

type OnDrag = fn(Response, &mut Ui, PointerButton, fn(Drag) -> Action) -> Response;

impl Demo for DragDemo {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Respond,
            seen_in: &[Page::Develop, Page::Patchbay],
            apis: &[
                api!(Sense::DRAG),
                api!(Response::on_drag as OnDrag),
                api!(DragPhase::Stopped),
                api!(Recorder::request_cursor),
                api!(CursorIcon::Grabbing),
            ],
        }),
        label: "Drag",
        blurb: "What a widget is carried by since the press, and what lies under the pointer to take it.",
        gestures: &[Gesture::Act("drag")],
        source: source!("src/demos/respond/drag.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "To a tray",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Anywhere",
            set: |d| {
                *d = Self {
                    returns: false,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "On a grid",
            set: |d| {
                *d = Self {
                    returns: false,
                    snap: 24.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Along one axis",
            set: |d| {
                *d = Self {
                    along: Along::X,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(along), &ALONGS);
        let snap = Number {
            range: 0.0..=48.0,
            step: 8.0,
            unit: " px",
        };
        inspector.number(field!(snap), snap);
        inspector.flag(field!(returns));
        inspector.flag(field!(cursor));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let carry = Carry {
            along: self.along,
            snap: self.snap,
            returns: self.returns,
        };
        let board = Canvas::new().size((BOARD.x, BOARD.y));
        board.show(ui, |ui, canvas| {
            let over = self.shots.iter().find_map(|shot| shot.carried?.over);
            for tray in Tray::ALL {
                let held = self.shots.iter().filter(|shot| shot.tray == Some(tray));
                tray.show(ui, canvas, k, held.count(), over == Some(tray));
            }
            for (idx, shot) in self.shots.iter().enumerate() {
                let picture = picture(ui, canvas, k, idx, shot);
                if self.cursor && picture.is_pressed() {
                    ui.request_cursor(CursorIcon::Grabbing);
                } else if self.cursor && picture.is_hovered() {
                    ui.request_cursor(CursorIcon::Grab);
                }
                picture.on_drag(ui, PointerButton::Left, move |drag| carry.step(idx, drag));
            }
            ghost(ui, canvas, k, &self.shots);
        });
    }
}

/// How a picture moves by a drag.
#[derive(Clone, Copy, Debug)]
struct Carry {
    along: Along,
    snap: f32,
    returns: bool,
}

impl Carry {
    /// A step of the drag of the picture at `idx`.
    fn step(self, idx: usize, drag: Drag) -> Action {
        change(move |demo: &mut DragDemo| {
            let travel = match self.along {
                Along::Both => drag.travel,
                Along::X => Vec2::new(drag.travel.x, 0.0),
                Along::Y => Vec2::new(0.0, drag.travel.y),
            };
            // A hover stays with the widget that holds the press; `over` is what lies under the
            // pointer.
            let over = Tray::of(drag.over, &demo.shots);
            let shot = &mut demo.shots[idx];
            let to = snapped(shot.at + travel, self.snap);
            shot.carried = (!drag.is_ended()).then_some(Carried { to, over });
            if drag.phase == DragPhase::Stopped && (over.is_some() || !self.returns) {
                (shot.at, shot.tray) = (to, over);
            }
        })
    }
}

const BOARD: Vec2 = Vec2::new(480.0, 260.0);
const PICTURE: Vec2 = Vec2::new(92.0, 72.0);
const TRAY: Vec2 = Vec2::new(200.0, 122.0);

/// One picture of the night.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shot {
    at: Vec2,
    carried: Option<Carried>,
    tray: Option<Tray>,
}

/// Where a picture on its way would land now, and in what.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Carried {
    to: Vec2,
    over: Option<Tray>,
}

impl Shot {
    const fn at(x: f32, y: f32) -> Self {
        Self {
            at: Vec2::new(x, y),
            carried: None,
            tray: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tray {
    Keep,
    Reject,
}

impl Tray {
    const ALL: [Self; 2] = [Self::Keep, Self::Reject];

    fn id(self) -> WidgetId {
        WidgetId::from_hash(("showcase::drag::tray", self as u8))
    }

    /// The tray that `under` is, or that the picture `under` lies in.
    fn of(under: Option<WidgetId>, shots: &[Shot]) -> Option<Self> {
        let under = under?;
        let lies_in = || {
            let shot = (0..shots.len()).find(|&idx| shot_id(idx) == under)?;
            shots[shot].tray
        };
        Self::ALL
            .into_iter()
            .find(|tray| tray.id() == under)
            .or_else(lies_in)
    }

    fn show(self, ui: &mut Ui, canvas: &mut CanvasScope, k: Kit, count: usize, lit: bool) {
        let (name, y) = match self {
            Self::Keep => ("Keep", 0.0),
            Self::Reject => ("Reject", BOARD.y - TRAY.y),
        };
        let border = if lit { k.t.ink } else { k.t.border };
        let chrome = Chrome::rounded(k.t.ground, M.radius.card);
        canvas.at(ui, Vec2::new(BOARD.x - TRAY.x, y), |ui| {
            Panel::zstack()
                .id(self.id())
                .size((TRAY.x, TRAY.y))
                .padding(M.space.sm)
                .child_align(Align::BOTTOM_LEFT)
                .sense(Sense::HOVER)
                .chrome(chrome.with_border(Border::new(border, M.stroke.fine)))
                .show(ui, |ui| {
                    let label = fmt!(ui, "{name} {count}");
                    Text::new(label).style(&k.t.caption()).show(ui);
                })
        });
    }
}

fn shot_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::drag::shot", idx))
}

/// Inside the board, on the nearest line of a grid `snap` wide.
fn snapped(to: Vec2, snap: f32) -> Vec2 {
    let on_grid = if snap > 0.0 {
        (to / snap).round() * snap
    } else {
        to
    };
    on_grid.clamp(Vec2::ZERO, BOARD - PICTURE)
}

/// The picture where it lies, faint while it is carried.
fn picture(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit, idx: usize, shot: &Shot) -> Response {
    let alpha = if shot.carried.is_some() { 0.25 } else { 1.0 };
    canvas.at(ui, shot.at, |ui| {
        Block::new()
            .id(shot_id(idx))
            .size((PICTURE.x, PICTURE.y))
            .sense(Sense::DRAG)
            .chrome(face(k, idx, alpha))
            .show(ui)
    })
}

/// The picture on its way, over the others. It senses nothing, so the pointer meets what it is
/// carried over.
fn ghost(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit, shots: &[Shot]) {
    for (idx, shot) in shots.iter().enumerate() {
        if let Some(Carried { to, .. }) = shot.carried {
            canvas.at(ui, to, |ui| {
                Block::new()
                    .id_salt(("ghost", idx))
                    .size((PICTURE.x, PICTURE.y))
                    .chrome(face(k, idx, 1.0).with_border(Border::new(k.t.ink, M.stroke.line)))
                    .show(ui)
            });
        }
    }
}

fn face(k: Kit, idx: usize, alpha: f32) -> Chrome {
    let hues: [RgbaF32; 4] = [
        k.swatch.teal,
        k.swatch.orange,
        k.swatch.violet,
        k.swatch.lime,
    ];
    let hue = hues[idx % hues.len()];
    Chrome::rounded(hue.with_alpha(hue.a * alpha), M.radius.control)
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, PointerButton};

    use crate::demos::respond::drag::{DragDemo, Shot, Tray, shot_id, snapped};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::demo;

    fn first(shell: &mut Shell) -> Shot {
        demo::<DragDemo, _>(shell, |drag| drag.shots[0])
    }

    /// Dropped on a tray a picture stays there, also on one that lies in it; dropped on the open
    /// board it goes back.
    #[test]
    fn a_picture_stays_where_a_tray_takes_it() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Drag, h.assets());
        h.session(&mut shell).settle().unwrap();
        let center =
            |h: &Harness<Action>, id| h.shown().response_for(id).layout_rect.unwrap().center();
        let open = center(&h, Tray::Keep.id()) - Vec2::new(125.0, 0.0);
        for (from, to, tray) in [
            (0, open, None),
            (0, center(&h, Tray::Reject.id()), Some(Tray::Reject)),
            (0, center(&h, Tray::Keep.id()), Some(Tray::Keep)),
        ] {
            let before = first(&mut shell);
            let start = center(&h, shot_id(from));
            h.press(start, PointerButton::Left);
            h.frame_app(&mut shell);
            h.hover(to);
            h.frame_app(&mut shell);
            assert!(first(&mut shell).carried.is_some(), "{tray:?}: on its way");
            h.release(PointerButton::Left);
            h.session(&mut shell).settle().unwrap();
            let after = first(&mut shell);
            assert_eq!((after.tray, after.carried), (tray, None));
            if tray.is_none() {
                assert_eq!(after.at, before.at, "it goes back");
            }
        }
        let shots = demo::<DragDemo, _>(&mut shell, |drag| drag.shots);
        assert_eq!(Tray::of(Some(shot_id(0)), &shots), Some(Tray::Keep));
        assert_eq!(Tray::of(Some(shot_id(1)), &shots), None);
        assert_eq!(Tray::of(None, &shots), None);
    }

    /// The board is 480 × 260 and a picture 92 × 72, so its corner goes to 388 × 188 at most.
    #[test]
    fn a_picture_lands_on_the_grid_inside_the_board() {
        let to = Vec2::new(29.0, 47.0);
        assert_eq!(snapped(to, 0.0), to);
        assert_eq!(snapped(to, 24.0), Vec2::new(24.0, 48.0));
        let far = Vec2::new(900.0, -30.0);
        assert_eq!(snapped(far, 24.0), Vec2::new(388.0, 0.0));
    }
}
