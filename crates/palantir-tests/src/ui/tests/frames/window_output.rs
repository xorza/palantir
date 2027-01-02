//! What a window hands its host, and what the host's facts read as.

use std::convert::Infallible;

use glam::{IVec2, UVec2};

use crate::ui::tests::support::SURFACE;
use palantir_core::internals::Ui;
use palantir_core::parts::{ImeArea, RecorderParts, WindowParts, WindowPlace};
use palantir_core::{
    Configure, Image, Size, SystemScale, TextShaper, UserScale, WidgetId, WindowCommand,
    WindowGeometry, WindowPlacement, WindowToken,
};
use palantir_host::Harness;
use palantir_widgets::Panel;

/// Where the host says the window of `h` sits, to say it anew.
fn place_mut(h: &mut Harness) -> &mut WindowPlace {
    &mut WindowParts::of_mut(&mut RecorderParts::of_mut(h.ui_mut()).window).place
}

/// `open_window` / `close_window` requests reach the host after the frame that filed them, once:
/// the harness drains them as a host does, and a quiet frame files nothing more.
#[test]
fn window_requests_reach_the_host_after_the_frame() {
    use palantir_core::WindowConfig;

    let mut h = Harness::mono(SURFACE);
    let open = WindowToken(7);
    let close = WindowToken(3);

    h.command(|commands| {
        commands.open_window(open, WindowConfig::new("inspector"));
        commands.close_window(close);
    });
    h.frame(|_| {});
    let filed = [
        WindowCommand::Open {
            token: open,
            config: WindowConfig::new("inspector"),
        },
        WindowCommand::Close(close),
    ];
    assert_eq!(h.window_commands(), filed);
    h.frame(|_| {});
    assert!(
        h.window_commands().is_empty(),
        "a quiet frame files nothing"
    );

    assert!(h.ui().is_window_open(open));
    assert!(!h.ui().is_window_open(close), "only `open` is live");

    let placed = WindowPlacement {
        desktop_pos: Some(IVec2::new(-120, 48)),
        maximized: true,
    };
    place_mut(&mut h).placement = placed;
    let geometry = h.ui().geometry();
    assert_eq!(
        geometry.inner_size,
        Size::new(SURFACE.x as f32, SURFACE.y as f32),
        "no restored size: the live one"
    );
    assert_eq!(geometry.placement, placed);
    // A maximized window persists the size it returns to, not the screen it fills.
    place_mut(&mut h).restored_size = Some(Size::new(640.0, 360.0));
    let restored = h.ui().geometry();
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

/// A close request goes with the frame that takes it, and where the window sits stays: a maximized
/// window that returns to 640 × 360 at (−120, 48) reads so after that frame, and the next one closes
/// nothing.
#[test]
fn the_windows_place_outlasts_a_frame_and_its_close_request_does_not() {
    let mut h = Harness::mono(SURFACE);
    let place = WindowPlace {
        placement: WindowPlacement {
            desktop_pos: Some(IVec2::new(-120, 48)),
            maximized: true,
        },
        restored_size: Some(Size::new(640.0, 360.0)),
    };
    *place_mut(&mut h) = place;
    h.request_close();
    h.frame(|_| {});
    assert_eq!(
        h.window_commands(),
        [WindowCommand::Close(Harness::<Infallible>::WINDOW)]
    );
    assert_eq!(
        h.ui().geometry(),
        WindowGeometry {
            inner_size: Size::new(640.0, 360.0),
            placement: place.placement,
        }
    );
    h.frame(|_| {});
    assert_eq!(h.window_commands(), []);
}

/// The window reads its size at a 2x scale, where 200 physical px are 100 logical, and the
/// clipboard is the shared one.
#[test]
fn the_window_reads_the_hosts_facts_and_the_shared_clipboard() {
    let mut h = Harness::builder(SURFACE)
        .shaper(TextShaper::mono())
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    h.frame(|_| {});
    assert_eq!(
        h.window().geometry().inner_size,
        Size::new(SURFACE.x as f32 / 2.0, SURFACE.y as f32 / 2.0)
    );
    place_mut(&mut h).restored_size = Some(Size::new(320.5, 180.5));
    assert_eq!(h.window().geometry().inner_size, Size::new(320.5, 180.5));

    h.command(|commands| commands.copy_text("through a command"));
    assert_eq!(h.clipboard_text().as_deref(), Some("through a command"));
    assert_eq!(h.clipboard_image(), None);
    let image = Image::from_srgba8(UVec2::ONE, vec![1, 2, 3, 4]).unwrap();
    h.command(|commands| commands.copy_image(image.clone()));
    assert_eq!(h.clipboard_image(), Some(image));
    assert_eq!(h.clipboard_text(), None);
}

/// `window_geometry` answers in the window manager's logical pixels, so a persisted geometry
/// reopens the same window whatever the user scale: a 200×200 surface at dpr 2 is 100×100 to the
/// platform at any scale, while dividing by the product would shrink it 20% per launch at 125%. A
/// restored size takes the same division, exact: 641 × 361 physical px at dpr 2 is 320.5 × 180.5,
/// which reopens at the same 641 × 361.
#[test]
fn window_geometry_reports_the_platform_space_not_the_ui_space() {
    let mut h = Harness::builder(SURFACE)
        .shaper(TextShaper::mono())
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    h.frame(|_| {});
    assert_eq!(h.ui().geometry().inner_size, Size::new(100.0, 100.0));
    place_mut(&mut h).restored_size = Some(Size::new(320.5, 180.5));
    assert_eq!(h.ui().geometry().inner_size, Size::new(320.5, 180.5));
    place_mut(&mut h).restored_size = None;

    let mut zoomed = Harness::builder(SURFACE)
        .shaper(TextShaper::mono())
        .system_scale(SystemScale::new(2.0).unwrap())
        .build();
    zoomed.edit_settings(|settings| settings.user_scale = UserScale::new(1.25).unwrap());
    zoomed.frame(|_| {});
    assert_eq!(
        zoomed.ui().display().logical_size().w,
        80.0,
        "the UI is laid out in the scaled space",
    );
    assert_eq!(
        zoomed.ui().geometry().inner_size,
        Size::new(100.0, 100.0),
        "and the platform hears the unscaled one",
    );
}

/// IME is a level asked for each pass, like the cursor, by a caret in the space of the focused widget
/// or of a part of it, which the frame's own layout places: 10,20 in a widget 30 down is 10,50, and
/// moves with it in the frame that moves it. A widget the frame does not record, and one that does
/// not hold the focus, have it off; a non-offset caret panics where passed.
#[test]
fn request_ime_is_a_per_pass_level() {
    use palantir_core::Rect;
    use palantir_core::internals::{domain, panic_probe};

    let caret = Rect::new(10.0, 20.0, 2.0, 16.0);
    let down = |y: f32| Some(Rect::new(10.0, 20.0 + y, 2.0, 16.0));
    let [a, b] = ["a", "b"].map(WidgetId::from_hash);
    let record = |ui: &mut Ui, id: WidgetId, y: f32| {
        Panel::zstack()
            .id(id)
            .size(20.0)
            .margin((0.0, y, 0.0, 0.0))
            .focusable(true)
            .show(ui, |ui| {
                Panel::zstack()
                    .id(id.with("part"))
                    .size(5.0)
                    .margin((0.0, 7.0, 0.0, 0.0))
                    .show(ui, |_| {});
            });
    };
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().focus(a);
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

    // The host sees which widget composes, a part of it standing for it, also a part new this frame;
    // the asks of others change nothing, ahead of its own or after it.
    let part = |id: WidgetId| id.with("part");
    for (owner, by, y) in [
        (a, a, 0.0),
        (b, b, 0.0),
        (b, part(b), 7.0),
        (a, part(a), 7.0),
    ] {
        let other = if owner == a { b } else { a };
        h.ui_mut().focus(owner);
        for shown in [false, true] {
            h.frame(|ui| {
                ui.request_ime_area(part(other), caret);
                record(ui, owner, 30.0);
                ui.request_ime_area(by, caret);
                if shown {
                    ui.request_ime_area(other, caret);
                    ui.request_ime_area(part(other), caret);
                }
                record(ui, other, 60.0);
            });
            let rect = down(30.0 + y).unwrap();
            assert_eq!(
                WindowParts::of(h.ui()).placed_ime_area(),
                Some(ImeArea { owner, rect }),
                "{by:?}, others shown before: {shown}"
            );
        }
        h.frame(|ui| {
            ui.request_ime_area(other, caret);
            record(ui, owner, 30.0);
            record(ui, other, 60.0);
        });
        assert_eq!(
            WindowParts::of(h.ui()).placed_ime_area(),
            None,
            "the focused one asks not"
        );
    }

    panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| ui.request_ime_area(a, Rect::new(f32::NAN, 0.0, 2.0, 16.0)));
    });
}
