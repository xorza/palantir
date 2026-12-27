//! Raw-wgpu demo: a slowly auto-rotating colored cube rendered through a [`GpuView`]; drag to orbit.
//! [`CubeRenderer`] holds the wgpu, and this page its turn and continuous repaint.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::cube_renderer::CubeRenderer;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use palantir::glam::{Mat4, Vec2};
use palantir::{
    Configure, GpuFrameCtx, GpuInitCtx, GpuPaint, GpuView, Sense, SizeSpec, Switch, WidgetId,
};

/// The app's persistent renderer; `'static` so it can live behind the framework's `Rc<RefCell<…>>`.
#[derive(Debug)]
struct Cube {
    renderer: CubeRenderer,
    spin: Spin,
    /// The frame's time, which the page sets for the paint after its record.
    now: Duration,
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
            renderer: CubeRenderer::default(),
            // A view at rest asks for no frame.
            spin: Spin::Still { angle: 0.0 },
            now: Duration::ZERO,
            turn,
            anchor: turn,
        }
    }
}

impl Cube {
    /// Turn by a drag that has traveled `travel` px since its press, 0.01 rad a px.
    fn orbit(&mut self, travel: Vec2) {
        self.turn = Turn {
            yaw: self.anchor.yaw + travel.x * 0.01,
            pitch: (self.anchor.pitch + travel.y * 0.01).clamp(-1.5, 1.5),
        };
    }
}

impl GpuPaint for Cube {
    fn init(&mut self, ctx: &GpuInitCtx<'_>) {
        self.renderer.init(ctx);
    }

    fn paint(&mut self, ctx: &mut GpuFrameCtx<'_>) {
        let model = Mat4::from_rotation_y(self.spin.angle(self.now) + self.turn.yaw)
            * Mat4::from_rotation_x(self.turn.pitch);
        self.renderer.paint(ctx, model);
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    app.with_page::<Rc<RefCell<Cube>>, _>(|_, cube| view(ui, k, cube));
}

fn view_id() -> WidgetId {
    WidgetId::from_hash("showcase::gpu_view::view")
}

fn view(ui: &mut Ui, k: Kit, cube: &Rc<RefCell<Cube>>) {
    Section::new("Cube")
        .apis(&[api!(type GpuView), api!(type GpuPaint)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Drawn with raw wgpu into an off-screen texture the framework owns, then \
             composited as an ordinary image — so clipping, rounded corners, z-order and \
             partial repaint all come for free. It clears to transparent, so the page shows \
             around the cube. Drag inside the view to orbit it.",
            );
            Switch::new(cube.borrow().spin.is_turning())
                .label("Spin")
                .show(ui)
                .on_change(ui, |turning| {
                    Action::app(move |app| {
                        let cube = app.pages.state::<Rc<RefCell<Cube>>>();
                        cube.borrow_mut().spin.set_turning(turning, app.now);
                    })
                });
            cube.borrow_mut().now = ui.now();
        });
    let spinning = cube.borrow().spin.is_turning();
    if spinning {
        ui.request_repaint();
    }

    let id = view_id();
    let drag = ui.response_for(id).left.drag;
    if let Some(travel) = drag.delta() {
        let mut cube = cube.borrow_mut();
        if drag.started() {
            cube.anchor = cube.turn;
        }
        cube.orbit(travel);
    }
    // GpuView doesn't sense by default: opt into drag so `Response` reports the orbit delta. A cube
    // at rest keeps its texture through a frame something else brings.
    GpuView::new(cube)
        .id(id)
        .repaint(spinning || drag.is_live())
        .sense(Sense::DRAG)
        .size(SizeSpec::FILL)
        .show(ui);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use crate::action::{Action, Ui};
    use palantir::glam::{UVec2, Vec2};
    use palantir::{
        ColorScheme, Configure, Harness, InputEvent, Palette, Panel, PointerButton, PointerKind,
        SizeSpec,
    };

    use crate::pages::gpu_view::{Cube, Spin, Turn, view, view_id};
    use crate::scaffold::kit::Kits;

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
        let k = Kits::default().kit(ColorScheme::Dark, &Palette::DARK);
        for moves in [1_u8, 10] {
            let cube = Rc::new(RefCell::new(Cube::default()));
            let mut record = |ui: &mut Ui| {
                Panel::vstack()
                    .auto_id()
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| view(ui, k, &cube));
            };
            let mut h = Harness::builder(UVec2::new(1000, 800))
                .mono()
                .actions()
                .build();
            h.prime(2, &mut record);
            let mut drag = |h: &mut Harness<Action>| {
                let start = h.ui().response_for(view_id()).layout_rect.unwrap().center();
                h.on_input(InputEvent::PointerMoved(start));
                h.on_input(InputEvent::PointerPressed {
                    button: PointerButton::Left,
                    kind: PointerKind::Mouse,
                });
                h.frame(&mut record);
                for step in 1..=moves {
                    let share = f32::from(step) / f32::from(moves);
                    let to = start + Vec2::new(100.0, -20.0) * share;
                    h.on_input(InputEvent::PointerMoved(to));
                    h.frame(&mut record);
                }
                h.prime(3, &mut record);
                h.on_input(InputEvent::PointerReleased(PointerButton::Left));
                h.frame(&mut record);
                cube.borrow().turn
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
