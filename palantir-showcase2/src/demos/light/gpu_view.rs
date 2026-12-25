//! GPU view: a cube that raw wgpu draws, in the page like any widget.

use std::cell::RefCell;
use std::rc::Rc;

use palantir::glam::{Mat4, Vec2};
use palantir::{
    Configure, GpuFrameCtx, GpuInitCtx, GpuPaint, GpuView, Sense, SizeSpec, Ui, WidgetId,
};

use crate::app_state::AppState;
use crate::cube_renderer::CubeRenderer;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::stage::inspector::{Inspector, Number};
use crate::stage::{self, Demo, Preset};

/// The cube, which the framework calls to paint after the page's record returned.
#[derive(Debug, Default)]
struct Cube {
    renderer: CubeRenderer,
    turn: Turn,
    /// How fast it turns on its own, radians a second.
    speed: f32,
}

/// How far the cube is turned, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    yaw: f32,
    pitch: f32,
}

impl Default for Turn {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.5,
        }
    }
}

impl Turn {
    /// Turned on by `travel` px, 0.01 rad a px.
    fn by(self, travel: Vec2) -> Self {
        Self {
            yaw: self.yaw + travel.x * 0.01,
            pitch: (self.pitch + travel.y * 0.01).clamp(-1.5, 1.5),
        }
    }
}

impl GpuPaint for Cube {
    fn init(&mut self, ctx: &GpuInitCtx<'_>) {
        self.renderer.init(ctx);
    }

    fn paint(&mut self, ctx: &mut GpuFrameCtx<'_>) {
        // By the time that passed, which is none on the first paint.
        self.turn.yaw += self.speed * ctx.dt.as_secs_f32();
        let Turn { yaw, pitch } = self.turn;
        let model = Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(pitch);
        self.renderer.paint(ctx, model);
    }
}

#[derive(Debug, Default)]
pub(crate) struct Cubes {
    cube: Rc<RefCell<Cube>>,
    /// The turn at the press of the drag under way, which its travel adds to.
    pressed: Turn,
    speed: f32,
}

impl Demo for Cubes {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Light,
            seen_in: &[],
            apis: &[
                api!(GpuView::new::<Cube>),
                api!(GpuView::repaint),
                api!(type GpuPaint),
            ],
        }),
        label: "GPU view",
        blurb: "Your own wgpu passes in a widget, clipped, stacked and repainted with the page, and idle at rest.",
        gestures: &[Gesture::Act("drag")],
        source: source!("src/demos/light/gpu_view.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "At rest",
            set: |d| d.speed = 0.0,
        },
        Preset {
            name: "Turning",
            set: |d| d.speed = 0.6,
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        let speed = Number {
            range: 0.0..=3.0,
            step: 0.1,
            unit: " rad/s",
        };
        inspector.number("speed", &mut self.speed, speed);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, _k: Kit) {
        let drag = ui.response_for(view_id()).left.drag;
        if drag.started() {
            self.pressed = self.cube.borrow().turn;
        }
        if let Some(travel) = drag.delta() {
            self.cube.borrow_mut().turn = self.pressed.by(travel);
        }
        self.cube.borrow_mut().speed = self.speed;
        let turning = self.speed > 0.0;
        if turning {
            ui.request_repaint();
        }
        GpuView::new(&self.cube)
            .id(view_id())
            .repaint(turning || drag.is_live())
            .sense(Sense::DRAG)
            .size(SizeSpec::FILL)
            .show(ui);
    }
}

fn view_id() -> WidgetId {
    WidgetId::from_hash("showcase::gpu_view::view")
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{Harness, InputEvent, PointerButton, PointerKind};

    use crate::demos::light::gpu_view::{Cubes, Turn, view_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::demo;

    /// A drag of (100, -20) px turns the cube by its travel, 0.01 rad a px, from yaw 0.6 to 1.6
    /// and pitch 0.5 to 0.3, in one frame or in ten; frames with the pointer still turn it no
    /// more, and a second drag goes on from there.
    #[test]
    fn a_drag_turns_the_cube_by_its_travel_whatever_the_frames() {
        for moves in [1_u8, 10] {
            let mut h = Harness::builder(UVec2::new(1000, 800)).mono().build();
            let mut shell = Shell::open(Page::GpuView);
            h.frame_app(&mut shell);
            h.frame_app(&mut shell);
            let mut drag = |h: &mut Harness| {
                let start = h.ui().response_for(view_id()).layout_rect.unwrap().center();
                h.on_input(InputEvent::PointerMoved(start));
                h.on_input(InputEvent::PointerPressed {
                    button: PointerButton::Left,
                    kind: PointerKind::Mouse,
                });
                h.frame_app(&mut shell);
                for step in 1..=moves {
                    let share = f32::from(step) / f32::from(moves);
                    let to = start + Vec2::new(100.0, -20.0) * share;
                    h.on_input(InputEvent::PointerMoved(to));
                    h.frame_app(&mut shell);
                }
                for _ in 0..3 {
                    h.frame_app(&mut shell);
                }
                h.on_input(InputEvent::PointerReleased(PointerButton::Left));
                h.frame_app(&mut shell);
                demo::<Cubes, _>(h.ui_mut(), |cubes| cubes.cube.borrow().turn)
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
