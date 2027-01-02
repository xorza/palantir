//! GPU view: raw wgpu inside a widget. Drag the cube to turn it.

use std::time::Duration;

use palantir::glam::Mat4;
use palantir::{
    Assets, Configure, Drag, DragPhase, GpuPainter, GpuView, PointerButton, Sizing, Switch,
    WidgetId,
};

use crate::cube_renderer::CubePaint;
use crate::demo::{Demo, Source};

type Ui = palantir::Ui<Edit>;

const VIEW_ID: WidgetId = WidgetId::named("showcase::gpu_view::view");

const SOURCE: Source = Source {
    file: "pages/gpu_view.rs",
    text: include_str!("gpu_view.rs"),
};
const PAINT_SOURCE: Source = Source {
    file: "cube_renderer.rs",
    text: include_str!("../cube_renderer.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    cube: Cube,
    painter: GpuPainter<CubePaint>,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    /// Let the cube turn on its own, or hold it.
    Spin(bool),
    /// A step of a drag that turns it.
    Orbit(Drag),
}

impl State {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        Self {
            cube: Cube::default(),
            painter: assets.load_painter(CubePaint),
        }
    }

    pub(crate) fn update(&mut self, edit: Edit, now: Duration) {
        self.cube.update(edit, now);
    }
}

const CUBE: Demo = Demo::new("A cube", SOURCE, "pub(crate) fn view")
    .about("Drag it. It is drawn into a texture that palantir then lays out as it does a picture.")
    .whole(440.0);
const PAINT: Demo = Demo::new("What paints it", PAINT_SOURCE, "impl GpuPaint for CubePaint").about(
    "What it builds on the device serves every view, and each view keeps its own matrix and depth. The rest is plain wgpu.",
);

pub(crate) fn show(ui: &mut Ui, state: &State) {
    let is_turning = state.cube.spin.is_turning();
    CUBE.show_with(
        ui,
        |ui| view(ui, state),
        |ui| {
            Switch::new(is_turning)
                .label("Turn on its own")
                .show(ui)
                .on_change(ui, Edit::Spin);
        },
    );
    PAINT.show_code(ui);
}

pub(crate) fn view(ui: &mut Ui, state: &State) {
    if state.cube.spin.is_turning() {
        ui.request_repaint();
    }
    // A cube at rest has the same turn in the next frame, so it keeps its picture.
    GpuView::new(&state.painter, state.cube.model(ui.now()))
        .id(VIEW_ID)
        .size(Sizing::FILL)
        .show(ui)
        .on_drag(ui, PointerButton::Left, Edit::Orbit);
}

/// Where the cube stands.
#[derive(Debug)]
struct Cube {
    spin: Spin,
    turn: Turn,
    /// The turn at the press of the drag under way, which its travel adds to.
    anchor: Turn,
}

/// The cube's turn on its own, a function of the clock: the frames it sat out add nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spin {
    Still { angle: f32 },
    Turning { from: f32, since: Duration },
}

impl Spin {
    /// Slow, about 34° a second.
    const RADIANS_PER_SECOND: f32 = 0.6;

    const fn is_turning(self) -> bool {
        matches!(self, Self::Turning { .. })
    }

    fn angle(self, now: Duration) -> f32 {
        match self {
            Self::Still { angle } => angle,
            Self::Turning { from, since } => {
                from + Self::RADIANS_PER_SECOND * now.saturating_sub(since).as_secs_f32()
            }
        }
    }

    /// Turning or still from `now` on, at the angle it has.
    fn set_turning(&mut self, turning: bool, now: Duration) {
        if turning == self.is_turning() {
            return;
        }
        let angle = self.angle(now);
        *self = if turning {
            Self::Turning {
                from: angle,
                since: now,
            }
        } else {
            Self::Still { angle }
        };
    }
}

/// How far a drag has turned the cube, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    yaw: f32,
    pitch: f32,
}

impl Default for Cube {
    fn default() -> Self {
        let turn = Turn {
            yaw: 0.6,
            pitch: 0.5,
        };
        Self {
            // A view at rest asks for no frame.
            spin: Spin::Still { angle: 0.0 },
            turn,
            anchor: turn,
        }
    }
}

impl Cube {
    fn model(&self, now: Duration) -> Mat4 {
        Mat4::from_rotation_y(self.spin.angle(now) + self.turn.yaw)
            * Mat4::from_rotation_x(self.turn.pitch)
    }

    fn update(&mut self, edit: Edit, now: Duration) {
        match edit {
            Edit::Spin(on) => self.spin.set_turning(on, now),
            Edit::Orbit(drag) => self.orbit(drag),
        }
    }

    /// Turn by a drag's travel since its press, 0.01 rad a px.
    fn orbit(&mut self, drag: Drag) {
        if drag.phase == DragPhase::Started {
            self.anchor = self.turn;
        }
        let travel = drag.travel;
        self.turn = Turn {
            yaw: self.anchor.yaw + travel.x * 0.01,
            pitch: (self.anchor.pitch + travel.y * 0.01).clamp(-1.5, 1.5),
        };
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::{UVec2, Vec2};
    use palantir::{Harness, InputEvent, PointerButton, PointerKind, TextShaper};

    use crate::app::{Action, Showcase};
    use crate::pages;
    use crate::pages::gpu_view::{Spin, Turn, VIEW_ID};

    /// Turned on after a rest of 60 s the cube goes on from the angle it had, 0.6 rad a second:
    /// 1.2 rad 2 s later, the same after a rest at that angle, and 0.6 more a second after that.
    #[test]
    fn a_rest_adds_nothing_to_the_spin() {
        let at = Duration::from_secs;
        let near = |angle: f32, want: f32| assert!((angle - want).abs() < 1e-6, "{angle} {want}");
        let mut spin = Spin::Still { angle: 0.0 };
        spin.set_turning(true, at(60));
        near(spin.angle(at(60)), 0.0);
        near(spin.angle(at(62)), 1.2);
        spin.set_turning(true, at(61));
        near(spin.angle(at(62)), 1.2);
        spin.set_turning(false, at(62));
        near(spin.angle(at(500)), 1.2);
        spin.set_turning(true, at(500));
        near(spin.angle(at(501)), 1.8);
    }

    /// A drag of (100, -20) px turns the cube by its travel, 0.01 rad a px, from yaw 0.6 to 1.6
    /// and pitch 0.5 to 0.3, in one frame or in ten; frames with the pointer still turn it no
    /// more, and a second drag goes on from there.
    #[test]
    fn a_drag_turns_the_cube_by_its_travel_whatever_the_frames() {
        for moves in [1_u8, 10] {
            let mut h = Harness::builder(UVec2::new(1000, 800))
                .shaper(TextShaper::mono())
                .actions()
                .build();
            let mut app = Showcase::open(pages::named("GPU view"), h.assets());
            h.frame_app(&mut app);
            h.frame_app(&mut app);
            let mut drag = |h: &mut Harness<Action>| {
                let start = h
                    .shown()
                    .response_for(VIEW_ID)
                    .layout_rect
                    .unwrap()
                    .center();
                h.on_input(InputEvent::PointerMoved(start));
                h.on_input(InputEvent::PointerPressed {
                    button: PointerButton::Left,
                    kind: PointerKind::Mouse,
                });
                h.frame_app(&mut app);
                for step in 1..=moves {
                    let share = f32::from(step) / f32::from(moves);
                    let to = start + Vec2::new(100.0, -20.0) * share;
                    h.on_input(InputEvent::PointerMoved(to));
                    h.frame_app(&mut app);
                }
                for _ in 0..3 {
                    h.frame_app(&mut app);
                }
                h.on_input(InputEvent::PointerReleased(PointerButton::Left));
                h.frame_app(&mut app);
                app.pages.gpu_view.cube.turn
            };
            let near = |turn: Turn, yaw: f32, pitch: f32| {
                assert!((turn.yaw - yaw).abs() < 1e-5, "{moves} moves: {turn:?}");
                assert!((turn.pitch - pitch).abs() < 1e-5, "{moves} moves: {turn:?}");
            };
            near(drag(&mut h), 1.6, 0.3);
            near(drag(&mut h), 2.6, 0.1);
        }
    }
}
