//! Window requests a frame queues, and the close veto's one-frame life.

use crate::display::system_scale::SystemScale;
use crate::display::user_scale::UserScale;
use crate::host::harness::Harness;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::Ui;
use crate::ui::tests::support::SURFACE;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::window::ime_area::ImeArea;
use crate::window::window_commands::WindowCommand;
use crate::window::window_frame_state::WindowPlace;
use crate::window::window_geometry::WindowGeometry;
use crate::window::window_placement::WindowPlacement;
use crate::window::window_token::WindowToken;
use glam::IVec2;

/// `open_window` / `close_window` requests reach the host after the frame that filed them, once:
/// the harness drains them as a host does, and a quiet frame files nothing more.
#[test]
fn window_requests_reach_the_host_after_the_frame() {
    use crate::window::window_config::WindowConfig;

    let mut h = Harness::mono(SURFACE);
    let open = WindowToken(7);
    let close = WindowToken(3);

    h.frame(|ui| {
        ui.open_window(open, WindowConfig::new("inspector"));
        ui.close_window(close);
    });
    let seen = |h: &Harness| -> Vec<String> {
        h.window_commands()
            .iter()
            .map(|command| match command {
                WindowCommand::Open { token, config } => format!("open {token:?} {}", config.title),
                WindowCommand::Close(token) => format!("close {token:?}"),
            })
            .collect()
    };
    let filed = ["open WindowToken(7) inspector", "close WindowToken(3)"];
    assert_eq!(seen(&h), filed);
    assert!(
        h.ui().host.window_requests.commands.seen().is_empty(),
        "drained"
    );

    h.frame(|_| {});
    assert!(seen(&h).is_empty(), "a quiet frame files nothing");

    // `is_window_open` polls the host-refreshed live set, not the pending queues.
    assert!(
        !h.ui().is_window_open(open),
        "empty live set ⇒ nothing open"
    );
    h.ui().resources.windows().add(open);
    assert!(h.ui().is_window_open(open));
    assert!(!h.ui().is_window_open(close), "only `open` is live");

    let placed = WindowPlacement {
        desktop_pos: Some(IVec2::new(-120, 48)),
        maximized: true,
    };
    h.ui_mut().host.window_frame.place.placement = placed;
    let geometry = h.ui().window_geometry();
    assert_eq!(
        geometry.inner_size,
        Size::new(SURFACE.x as f32, SURFACE.y as f32),
        "no restored size: the live one"
    );
    assert_eq!(geometry.placement, placed);
    // A maximized window persists the size it returns to, not the screen it fills.
    h.ui_mut().host.window_frame.place.restored_size = Some(Size::new(640.0, 360.0));
    let restored = h.ui().window_geometry();
    assert_eq!(restored.inner_size, Size::new(640.0, 360.0));
    let config = WindowConfig::new("restored").with_geometry(restored);
    assert_eq!(
        (config.inner_size, config.placement),
        (Some(Size::new(640.0, 360.0)), placed),
    );
    assert_eq!(
        restored,
        WindowGeometry {
            inner_size: Size::new(640.0, 360.0),
            placement: placed
        }
    );
}

/// The OS-close veto protocol: [`Ui::close_requested`] reflects the host's `close_requested` fact,
/// [`Ui::keep_open`] sets the veto, and the host's drain after the frame resolves them: a vetoed
/// request closes nothing, an ignored one closes the window.
#[test]
fn close_request_veto_protocol() {
    let mut h = Harness::mono(SURFACE);

    assert!(
        !h.frame_value(|ui| ui.close_requested()),
        "no close pending ⇒ close_requested() false"
    );

    // Host signals a close; an app that vetoes keeps the window open.
    h.request_close();
    let requested = h.frame_value(|ui| {
        ui.keep_open();
        ui.close_requested()
    });
    assert!(requested, "host signaled close ⇒ close_requested() true");
    assert!(
        h.window_commands().is_empty(),
        "a vetoed request must NOT resolve to a close"
    );
    assert!(
        !h.ui().host.window_requests.close_vetoed,
        "the drain spent the veto"
    );
    assert!(
        !h.frame_value(|ui| ui.close_requested()),
        "one frame reads one request"
    );

    // Same signal, app ignores it: a real close.
    h.request_close();
    assert!(h.frame_value(|ui| ui.close_requested()));
    assert!(
        matches!(h.window_commands(), [WindowCommand::Close(WindowToken(0))]),
        "an un-vetoed request must resolve to a close"
    );
}

/// What a host says of one frame goes with it, and where the window sits stays: a maximized window
/// that returns to 640 × 360 at (−120, 48) reads so after a frame that took a close request, and
/// the request is gone.
#[test]
fn the_windows_place_outlasts_a_frame_and_its_edges_do_not() {
    let mut h = Harness::mono(SURFACE);
    let place = WindowPlace {
        placement: WindowPlacement {
            desktop_pos: Some(IVec2::new(-120, 48)),
            maximized: true,
        },
        restored_size: Some(Size::new(640.0, 360.0)),
    };
    h.ui_mut().host.window_frame.place = place;
    h.ui_mut().host.window_frame.edges.shown_again = true;
    h.request_close();
    let requested = h.frame_value(|ui| {
        ui.keep_open();
        ui.close_requested()
    });
    assert!(requested);
    assert_eq!(
        h.ui().window_geometry(),
        WindowGeometry {
            inner_size: Size::new(640.0, 360.0),
            placement: place.placement,
        }
    );
    assert!(!h.ui().close_requested());
    assert!(!h.ui().host.window_frame.edges.shown_again);
}

/// The `Ui` reads the host's facts at a 2x scale, where 200 physical px are 100 logical, then a
/// close, and the shared clipboard.
#[test]
fn the_ui_reads_the_hosts_facts_and_the_shared_clipboard() {
    let mut h = Harness::builder(SURFACE)
        .mono()
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    h.frame(|_| {});
    h.ui_mut().host.window_frame.place.restored_size = Some(Size::new(320.5, 180.5));
    assert!(!h.ui().close_requested());
    h.request_close();
    assert!(h.ui().close_requested());
    assert_eq!(h.ui().window_geometry().inner_size, Size::new(320.5, 180.5),);
    h.ui_mut().host.window_frame.edges.close_requested = false;

    h.ui().clipboard().set_text("through the ui");
    assert_eq!(
        h.ui().clipboard().text().unwrap().as_deref(),
        Some("through the ui"),
    );
}

/// `window_geometry` answers in the window manager's logical pixels, so a persisted geometry
/// reopens the same window whatever the user scale: a 200×200 surface at dpr 2 is 100×100 to the
/// platform at any scale, while dividing by the product would shrink it 20% per launch at 125%. A
/// restored size takes the same division, exact: 641 × 361 physical px at dpr 2 is 320.5 × 180.5,
/// which reopens at the same 641 × 361.
#[test]
fn window_geometry_reports_the_platform_space_not_the_ui_space() {
    let mut h = Harness::builder(SURFACE)
        .mono()
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    h.frame(|_| {});
    assert_eq!(h.ui().window_geometry().inner_size, Size::new(100.0, 100.0));
    h.ui_mut().host.window_frame.place.restored_size = Some(Size::new(320.5, 180.5));
    assert_eq!(h.ui().window_geometry().inner_size, Size::new(320.5, 180.5));
    h.ui_mut().host.window_frame.place.restored_size = None;

    let mut zoomed = Harness::builder(SURFACE)
        .mono()
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    zoomed
        .ui_mut()
        .set_user_scale(UserScale::new(1.25).unwrap());
    zoomed.frame(|_| {});
    assert_eq!(
        zoomed.ui().display().logical_size().w,
        80.0,
        "the UI is laid out in the scaled space",
    );
    assert_eq!(
        zoomed.ui().window_geometry().inner_size,
        Size::new(100.0, 100.0),
        "and the platform hears the unscaled one",
    );
}

/// IME is a level asked for each pass, like the cursor, by a caret in the asking widget's space,
/// which the frame's own layout places: 10,20 in a widget 30 down is 10,50, and moves with it in the
/// frame that moves it. A widget the frame does not record has it off; a non-offset caret panics
/// where passed.
#[test]
fn request_ime_is_a_per_pass_level() {
    use crate::internals::panic_probe;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::math::domain;

    let caret = Rect::new(10.0, 20.0, 2.0, 16.0);
    let down = |y: f32| Some(Rect::new(10.0, 20.0 + y, 2.0, 16.0));
    let [a, b] = ["a", "b"].map(WidgetId::from_hash);
    let record = |ui: &mut Ui, id: WidgetId, y: f32| {
        Panel::zstack()
            .id(id)
            .size(Sizing::fixed(20.0))
            .margin((0.0, y, 0.0, 0.0))
            .show(ui, |_| {});
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        assert_eq!(ui.ime_area(), None, "each pass starts with it off");
        ui.request_ime_area(a, caret);
        assert_eq!(ui.ime_area(), None, "no layout holds the widget yet");
        record(ui, a, 30.0);
    });
    assert_eq!(h.ui().ime_area(), down(30.0), "it outlives the frame");
    h.frame(|ui| {
        ui.request_ime_area(a, caret);
        assert_eq!(ui.ime_area(), down(30.0), "the layout before places it");
        record(ui, a, 45.0);
    });
    assert_eq!(h.ui().ime_area(), down(45.0), "this frame's layout does");
    h.frame(|ui| record(ui, a, 45.0));
    assert_eq!(
        h.ui().ime_area(),
        None,
        "a pass that does not ask turns it off"
    );
    h.frame(|ui| ui.request_ime_area(a, caret));
    assert_eq!(h.ui().ime_area(), None, "the frame records no such widget");

    // The host sees which widget composes.
    for owner in [a, b] {
        h.frame(|ui| {
            record(ui, owner, 30.0);
            ui.request_ime_area(owner, caret);
        });
        let rect = down(30.0).unwrap();
        assert_eq!(h.ui().placed_ime_area(), Some(ImeArea { owner, rect }));
    }

    panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| ui.request_ime_area(a, Rect::new(f32::NAN, 0.0, 2.0, 16.0)));
    });
}
