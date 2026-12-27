//! When a frame is asked for again, and what a paint-only one may skip.

use crate::damage::Damage;
use crate::diagnostics::DebugOverlayConfig;
use crate::display::user_scale::UserScale;
use crate::host::harness::Harness;
use crate::image_registry::texture_limit::TextureLimit;
use crate::internals::paint_capture::PaintCall;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_policy::InputPolicy;
use crate::primitives::input::input_policy::InputSignal;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::primitives::preference::Preference;
use crate::primitives::reduction::Reduction;
use crate::renderer::frontend::encoder::Encoder;
use crate::renderer::render_plan::RenderPlan;
use crate::renderer::row_table::lut_row::LutRow;
use crate::renderer::row_table::{RowTable, SOFT_ROWS};
use crate::scene::layer::Layer;
use crate::scene::plane::Plane;
use crate::shape::Shape;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::FramePaint;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::internals::Ui;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recording;
use crate::ui::resources::UiResources;
use crate::ui::tests::support::{self, SURFACE};
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_settings::WindowSettings;
use crate::ui::window_settings::test_internals::Under;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel, text::Text};
use glam::{UVec2, Vec2};
use std::collections::HashSet;
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

/// Pin: enabling `frame_stats` records a Debug-layer readout, keeps damage `Partial` on a static
/// scene, and updates `fps_ema` after two frames. The readout is a row, its chip and the text leaf,
/// with the chip's fill as its one chrome row: a theme's panel chrome and rounded clip, which would
/// add rows, do not reach it.
#[test]
fn frame_stats_overlay_records_partial_damage() {
    let mut h = Harness::mono(SURFACE);
    let theme = h.ui_mut().theme_mut();
    theme.panel_chrome = Some(Chrome::new(RgbaF32::srgb(0.0, 0.0, 1.0)));
    theme.panel_clip = ClipMode::Rounded;
    h.edit_settings(|settings| {
        settings.debug_overlay = DebugOverlayConfig {
            frame_stats: true,
            ..settings.debug_overlay
        }
    });

    let mut body = |ui: &mut Ui| {
        Block::new()
            .id(WidgetId::from_hash("body"))
            .size(50.0)
            .show(ui);
    };
    h.frame(&mut body);
    assert_eq!(h.ui().frame_runtime.fps_ema, 0.0);
    let debug = &h.ui().forest.trees[Plane::base(Layer::Debug)];
    assert_eq!(debug.records.len(), 3, "row, chip and text leaf");
    assert_eq!(debug.chrome_table.len(), 1, "the chip's fill alone");

    let report = h
        .set_time(Duration::from_millis(16))
        .frame_recorded(&mut body);
    assert!(
        matches!(
            report.plan,
            Some(RenderPlan {
                damage: Damage::Partial(..),
                ..
            })
        ),
        "frame_stats should produce Partial damage on a static scene; got {:?}",
        report.plan,
    );
    assert_eq!(
        h.ui().frame_runtime.fps_ema,
        1.0 / Duration::from_millis(16).as_secs_f32(),
        "the first reading seeds fps_ema with the instantaneous rate",
    );

    h.edit_settings(|settings| {
        settings.debug_overlay = DebugOverlayConfig {
            frame_stats: false,
            ..settings.debug_overlay
        }
    });
    h.set_time(Duration::from_millis(32)).frame(&mut body);
    assert!(
        h.ui().forest.trees[Plane::base(Layer::Debug)]
            .records
            .is_empty(),
        "Debug layer must clear once frame_stats is turned off",
    );
}

/// The soonest delayed repaint a record asks for is the one that wakes, as the record it starts
/// asks again: of 500 and 1500 ms, 500, and the record there, which asks nothing, leaves none. Nor
/// does one asked between frames, or in the discarded warmup, outlast the record after it.
#[test]
fn a_record_wakes_at_its_soonest_ask_and_drops_the_rest() {
    let ms = Duration::from_millis;
    let mut h = Harness::mono(SURFACE);
    let report = h.frame(|ui| {
        ui.request_repaint_after(ms(1500));
        ui.request_repaint_after(ms(500));
    });
    assert_eq!(report.repaint_at, Some(ms(500)));
    assert_eq!(h.set_time(ms(500)).frame(|_| {}).repaint_at, None);

    h.ui_mut().request_repaint_after(ms(100));
    assert_eq!(h.set_time(ms(510)).frame(|_| {}).repaint_at, None);

    let mut cold = Harness::cold(SURFACE);
    let report = cold.frame(|ui| {
        if ui.record_pass() == RecordPass::Warmup {
            ui.request_repaint_after(ms(100));
        }
    });
    assert_eq!(report.repaint_at, None);
}

/// A poll that asks for 100 ms in every record is one wake, 100 ms after the last record: records
/// at 0, 20, 40, 60 and 80 ms leave one at 180, and then ten frames, each a delay after the last,
/// end at 1080.
#[test]
fn a_poll_asked_in_every_record_wakes_once_a_delay() {
    let ms = Duration::from_millis;
    let poll = |ui: &mut Ui| ui.request_repaint_after(ms(100));
    let mut h = Harness::mono(SURFACE);
    for at in [0, 20, 40, 60, 80] {
        h.ui_mut().request_repaint();
        assert_eq!(
            h.set_time(ms(at)).frame(poll).repaint_at,
            Some(ms(at + 100))
        );
    }
    let mut wake = ms(180);
    let mut frames = Vec::new();
    while wake <= ms(1080) {
        frames.push(wake);
        wake = h
            .set_time(wake)
            .frame(poll)
            .repaint_at
            .expect("the poll asks again");
    }
    let want: Vec<Duration> = (1..=10).map(|n| ms(80 + 100 * n)).collect();
    assert_eq!(frames, want);
}

/// A paint-only frame runs no record, so it keeps the delayed repaint the last record asked for:
/// beside a caret that turns every 50 ms, an ask of 120 ms waits through the steps at 50 and 100.
#[test]
fn a_paint_only_frame_keeps_the_delayed_repaint() {
    let ms = Duration::from_millis;
    let mut h = Harness::mono(SURFACE);
    let mut frame = |at: u64| {
        let recorded = h.set_time(ms(at)).frame_recorded(|ui| {
            support::add_blink_shape(ui, ms(50));
            if ui.now() == Duration::ZERO {
                ui.request_repaint_after(ms(120));
            }
        });
        (recorded.processing, recorded.repaint_at)
    };
    assert_eq!(frame(0), (FrameProcessing::SingleLayout, Some(ms(50))));
    assert_eq!(frame(50), (FrameProcessing::PaintOnly, Some(ms(100))));
    assert_eq!(frame(100), (FrameProcessing::PaintOnly, Some(ms(120))));
    assert_eq!(frame(120), (FrameProcessing::SingleLayout, Some(ms(150))));
}

/// An animation's step and a delayed repaint less than one refresh apart are one frame, at the
/// later of them: a step at 500 ms beside an ask at 512 is a record at 512 at 60 Hz, 16.67 ms, and
/// a painted frame and then a record at 240 Hz, 4.17 ms. An ask at 490, ahead of the step, waits
/// for it at 60 Hz.
#[test]
fn a_step_and_a_delayed_repaint_within_a_refresh_are_one_frame() {
    let ms = Duration::from_millis;
    let frames = |hz: u32, after: u64| {
        let mut h = Harness::builder(SURFACE)
            .mono()
            .refresh_millihertz(NonZeroU32::new(hz * 1000).unwrap())
            .build();
        let mut frame = |at: Duration| {
            h.set_time(at).frame_recorded(|ui| {
                support::add_blink_shape(ui, ms(500));
                if ui.now() == Duration::ZERO {
                    ui.request_repaint_after(ms(after));
                }
            })
        };
        let mut woke = Vec::new();
        let mut next = frame(Duration::ZERO).repaint_at;
        while let Some(at) = next.filter(|&at| at < ms(1000)) {
            let recorded = frame(at);
            woke.push((at, recorded.processing));
            next = recorded.repaint_at;
        }
        woke
    };
    assert_eq!(frames(60, 512), [(ms(512), FrameProcessing::SingleLayout)]);
    assert_eq!(
        frames(240, 512),
        [
            (ms(500), FrameProcessing::PaintOnly),
            (ms(512), FrameProcessing::SingleLayout)
        ]
    );
    assert_eq!(frames(60, 490), [(ms(500), FrameProcessing::SingleLayout)]);
}

/// Anim-only fast path: a lone paint-anim quantum wake skips record and post-record and emits
/// `FrameProcessing::PaintOnly`.
#[test]
fn paint_only_fast_path_fires_on_animation_quantum_boundary() {
    fn body(ui: &mut Ui, half: Duration) {
        Panel::hstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("blinker"))
                .size(20.0)
                .show(ui);
            support::add_blink_shape(ui, half);
        });
    }

    let half = Duration::from_millis(500);

    let mut h = Harness::mono(SURFACE);

    let r0 = h.frame_recorded(|ui| body(ui, half));
    assert_eq!(r0.processing, FrameProcessing::SingleLayout);
    assert_eq!(r0.repaint_at, Some(half));
    let (rendered, recorded) = (h.ui().render_frame_idx(), h.ui().record_frame_idx());

    let r1 = h.set_time(half).frame_recorded(|ui| body(ui, half));
    assert_eq!(r1.processing, FrameProcessing::PaintOnly);

    // `record_frame_idx` must not count the painted frame, or retained state stamping it reads an
    // idle blink as a skipped surface.
    assert_eq!(h.ui().render_frame_idx(), rendered + 1);
    assert_eq!(h.ui().record_frame_idx(), recorded);

    match r1.plan {
        Some(RenderPlan {
            damage: Damage::Partial(damage),
            ..
        }) => {
            let rects: Vec<_> = damage.region.iter_rects().collect();
            assert_eq!(rects.len(), 1, "expected single damage rect, got {rects:?}");
            let r = rects[0];
            assert_eq!(
                r,
                Rect::new(0.0, 0.0, 4.0, 12.0),
                "PaintOnly damage is the anim's tight rect",
            );
        }
        other => panic!("expected RenderPlan::Partial on PaintOnly, got {other:?}"),
    }
    assert_eq!(r1.repaint_at, Some(half + half));
    let r2 = h.set_time(half + half).frame_recorded(|ui| body(ui, half));
    assert_eq!(r2.processing, FrameProcessing::PaintOnly);

    // A pending close request vetoes the fast path: the app reads `close_requested` only during record.
    h.request_close();
    let r3 = h.set_time(half * 3).frame_recorded(|ui| body(ui, half));
    assert_eq!(r3.processing, FrameProcessing::SingleLayout);
    let r4 = h.set_time(half * 4).frame_recorded(|ui| body(ui, half));
    assert_eq!(r4.processing, FrameProcessing::PaintOnly);

    assert_eq!(h.ui().render_frame_idx(), rendered + 4);
    assert_eq!(h.ui().record_frame_idx(), recorded + 1);
}

/// A `PaintOnly` frame must not clear the record store: retained `ShapeRecord`s' payload indices
/// would dangle and panic the encoder. Pinned with a retained gradient, text and an animated shape
/// forcing PaintOnly on frame 1.
#[test]
fn paint_only_preserves_record_store_for_retained_shapes() {
    fn body(ui: &mut Ui, half: Duration) {
        Panel::hstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("grad_bg"))
                .size(50.0)
                .chrome(Chrome::NONE.with_fill(Gradient::horizontal([
                    RgbaF32::srgb(1.0, 0.0, 0.0),
                    RgbaF32::srgb(0.0, 0.0, 1.0),
                ])))
                .show(ui);
            let label = ui.fmt(format_args!("retained {}", 7));
            Text::new(label)
                .id(WidgetId::from_hash("retained-text"))
                .show(ui);
            support::add_blink_shape(ui, half);
        });
    }

    let half = Duration::from_millis(500);

    let mut h = Harness::mono(SURFACE);

    let r0 = h.frame_recorded(|ui| body(ui, half));
    assert_eq!(r0.processing, FrameProcessing::SingleLayout);
    {
        let store = &h.ui().forest.record_store;
        assert_eq!(store.text.interned().all(), "retained 7");
    }

    let r1 = h.set_time(half).frame_recorded(|ui| body(ui, half));
    assert_eq!(r1.processing, FrameProcessing::PaintOnly);

    assert_eq!(
        h.ui().forest.record_store.gradients.records.len(),
        1,
        "PaintOnly must preserve gradient payloads so retained \
         LoweredBrush::Gradient indices remain valid",
    );
    {
        let store = &h.ui().forest.record_store;
        assert_eq!(
            store.text.interned().all(),
            "retained 7",
            "PaintOnly must preserve bytes referenced by retained text",
        );
    }

    let _ = h.encode_paint();
}

/// Window a's ramp, idle past the grace two display frames later, gives its row to window b's
/// 255th ramp; a's next frame, paint-only, resolves its gradient again rather than draw b's row.
#[test]
fn paint_only_reresolves_gradient_after_other_window_evicts_its_row() {
    fn rows(
        frames: &WindowFrames<Infallible>,
        encoder: &mut Encoder,
        table: &mut RowTable,
    ) -> Vec<LutRow> {
        let plan = RenderPlan {
            clear: frames.ui().theme().window_bg,
            damage: Damage::Full,
        };
        encoder
            .capture(frames.ui().frame_scene(), plan, table)
            .calls
            .iter()
            .filter_map(|command| match command {
                PaintCall::Fill(payload, _) if payload.paint.fill.lut_row != LutRow::FALLBACK => {
                    Some(payload.paint.fill.lut_row)
                }
                _ => None,
            })
            .collect()
    }

    fn window_a(ui: &mut Ui, half: Duration) {
        Panel::hstack().size(20.0).show(ui, |ui| {
            ui.add_shape(
                Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
                Gradient::horizontal([RgbaF32::hex(0xff0000), RgbaF32::hex(0x0000ff)]),
            );
            support::add_blink_shape(ui, half);
        });
    }

    let shared = UiResources::isolated_mono();
    let mut encoder = Encoder::default();
    let mut table = RowTable::default();
    let mut a = support::ui_with_shared(&shared);
    let mut b = support::ui_with_shared(&shared);
    let half = Duration::from_millis(500);

    a.frame(|ui| window_a(ui, half));
    let original_row = rows(a.frames(), &mut encoder, &mut table)[0];
    table.advance_to(2);

    b.frame(|ui| {
        Panel::hstack().size(20.0).show(ui, |ui| {
            for idx in 0..SOFT_ROWS - 1 {
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
                    Gradient::horizontal([
                        RgbaF32::from_srgba8(SrgbaU8::rgb(
                            idx as u8,
                            (idx >> u8::BITS) as u8,
                            (idx >> (u8::BITS * 2)) as u8,
                        )),
                        RgbaF32::WHITE,
                    ]),
                );
            }
        });
    });
    let b_rows: HashSet<LutRow> = rows(b.frames(), &mut encoder, &mut table)
        .into_iter()
        .collect();
    assert_eq!(b_rows.len(), (SOFT_ROWS - 1) as usize);
    assert!(b_rows.contains(&original_row));
    table.advance_to(4);

    let report = a.set_time(half).frame_recorded(|ui| window_a(ui, half));
    assert_eq!(report.processing, FrameProcessing::PaintOnly);
    let resolved_row = rows(a.frames(), &mut encoder, &mut table)[0];
    assert_ne!(
        resolved_row, original_row,
        "PaintOnly must resolve retained gradient content after its old row is reused",
    );
}

/// A new device makes each window record on its next frame, though only an animation woke it, so
/// the app's record can upload its images again; the frame after paints only. The limit is the new
/// device's.
#[test]
fn a_new_device_makes_each_window_record_once() {
    fn body(ui: &mut Ui, half: Duration) {
        Panel::hstack().auto_id().show(ui, |ui| {
            support::add_blink_shape(ui, half);
        });
    }

    let shared = UiResources::isolated_mono();
    let mut a = support::ui_with_shared(&shared);
    let mut b = support::ui_with_shared(&shared);
    let half = Duration::from_millis(500);
    a.frame(|ui| body(ui, half));
    b.frame(|ui| body(ui, half));
    assert_eq!(
        a.set_time(half)
            .frame_recorded(|ui| body(ui, half))
            .processing,
        FrameProcessing::PaintOnly
    );

    let limit = NonZeroU32::new(4096).unwrap();
    shared.attach_device(TextureLimit::from_device(limit));
    for ui in [&mut a, &mut b] {
        let processing = |ui: &mut Harness, at| {
            ui.set_time(at)
                .frame_recorded(|ui| body(ui, half))
                .processing
        };
        assert_eq!(processing(ui, half * 2), FrameProcessing::SingleLayout);
        assert_eq!(processing(ui, half * 3), FrameProcessing::PaintOnly);
    }
    assert_eq!(a.assets().max_image_dimension(), Some(limit));
}

/// A repaint request beside a due animation wake records (`SingleLayout`) instead of `PaintOnly`.
#[test]
fn paint_only_skipped_when_widget_requested_repaint() {
    fn body(ui: &mut Ui, half: Duration) {
        Panel::hstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("blinker"))
                .size(20.0)
                .show(ui);
            support::add_blink_shape(ui, half);
        });
    }

    let half = Duration::from_millis(500);

    let mut h = Harness::mono(SURFACE);

    let r0 = h.frame(|ui| {
        body(ui, half);
        ui.request_repaint();
    });
    assert!(r0.repaint_requested);

    let r1 = h.set_time(half).frame_recorded(|ui| body(ui, half));
    assert_eq!(r1.processing, FrameProcessing::SingleLayout);
}

/// A window whose blink runs forever paints each due step without the app. A follow of another
/// window's frame, asked between two steps, makes the next step run the app and lead no window;
/// the step after it paints alone again.
#[test]
fn a_follow_beside_an_animation_wake_runs_the_app_once_and_leads_none() {
    let half = Duration::from_millis(500);
    let mut h = Harness::mono(SURFACE);
    let mut step = |k: u32, follow: bool| {
        if follow {
            h.ui_mut()
                .window
                .frame_runtime
                .request_follow(FrameCause::Driven);
        }
        let frame = h.set_time(half * k).frame_recorded(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                support::add_blink_shape(ui, half);
            });
        });
        assert!(
            !frame.repaint_requested(),
            "step {k}: a follow owes no frame"
        );
        (frame.processing, frame.leads)
    };
    let driven = Some(FrameCause::Driven);
    assert_eq!(step(0, false), (FrameProcessing::SingleLayout, driven));
    assert_eq!(step(1, false), (FrameProcessing::PaintOnly, None));
    assert_eq!(step(2, true), (FrameProcessing::SingleLayout, None));
    assert_eq!(step(3, false), (FrameProcessing::PaintOnly, None));
}

/// A frame that only follows leads where it updated or freed an image, which another window may
/// draw, and not where it changed none.
#[test]
fn a_followed_frame_leads_where_it_changed_an_image() {
    let image = Image::blank(UVec2::ONE);
    let mut h = Harness::mono(SURFACE);
    let held = h.assets().load_image(&image).unwrap();
    let mut spare = Some(h.assets().load_image(&image).unwrap());
    let mut follow = |app: &mut dyn FnMut()| {
        h.ui_mut()
            .window
            .frame_runtime
            .request_follow(FrameCause::Driven);
        h.frame_recorded(|_| app()).leads
    };
    let driven = Some(FrameCause::Driven);
    assert_eq!(follow(&mut || ()), None);
    assert_eq!(follow(&mut || held.update(&image).unwrap()), driven);
    assert_eq!(follow(&mut || ()), None, "the update led once");
    assert_eq!(follow(&mut || drop(spare.take())), driven);
    assert_eq!(follow(&mut || ()), None);
}

/// At an anim-only wake the classifier picks `PaintOnly`. Under `InputPolicy::OnDelta` an inert
/// pointer move doesn't disqualify it; under `Always` it upgrades to `SingleLayout`. Action input
/// (click / key / IME) always upgrades.
#[test]
fn input_policy_routes_paint_only_gate() {
    fn body(ui: &mut Ui, half: Duration) {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("inert"))
                    .size(80.0)
                    .show(ui);
                support::add_blink_shape(ui, half);
            });
    }

    let half = Duration::from_millis(500);

    {
        let mut h = Harness::mono(SURFACE);
        h.ui_mut().set_input_policy(InputPolicy::OnDelta);
        let r0 = h.frame_recorded(|ui| body(ui, half));
        assert_eq!(r0.processing, FrameProcessing::SingleLayout);

        h.hover(Vec2::new(40.0, 40.0));
        assert_eq!(
            h.ui().input.signal_since_last_frame(),
            InputSignal::Inert,
            "an inert pointer move registers as Inert",
        );

        let r1 = h.set_time(half).frame_recorded(|ui| body(ui, half));
        assert_eq!(
            r1.processing,
            FrameProcessing::PaintOnly,
            "OnDelta + inert pointer move + anim wake → PaintOnly",
        );

        assert_eq!(h.ui().input.signal_since_last_frame(), InputSignal::None);
    }

    {
        let mut h = Harness::mono(SURFACE);
        h.ui_mut().set_input_policy(InputPolicy::Always);
        let _ = h.frame(|ui| body(ui, half));

        h.hover(Vec2::new(40.0, 40.0));
        let r1 = h.set_time(half).frame_recorded(|ui| body(ui, half));
        assert_eq!(
            r1.processing,
            FrameProcessing::SingleLayout,
            "Always + any input forces SingleLayout",
        );
    }

    {
        use crate::primitives::identity::widget_id::WidgetId;
        let mut h = Harness::mono(SURFACE);
        h.ui_mut().set_input_policy(InputPolicy::OnDelta);
        let _ = h.frame(|ui| body(ui, half));
        h.ui_mut()
            .window
            .input
            .set_focus(WidgetId::from_hash("editor"));

        h.key(Key::Enter);
        assert_eq!(
            h.ui().input.signal_since_last_frame(),
            InputSignal::Repaint,
            "KeyDown with focus held must raise the signal to Repaint",
        );
        let r1 = h.set_time(half).frame_recorded(|ui| body(ui, half));
        assert_ne!(
            r1.processing,
            FrameProcessing::PaintOnly,
            "OnDelta must not pick PaintOnly on action input",
        );
    }
}

/// The fps EMA reads the true frame delta; the `MAX_ANIMATION_DT` clamp is for the animation
/// integrator only. Hand-computed: sample 1 at 1 s → inst 1.0 seeds the EMA; sample 2 after a 2 s
/// stall → inst 0.5, EMA = 1.0·0.9 + 0.5·0.1 = 0.95. The clamp would record both stalls as 10 fps
/// (EMA 10.0).
#[test]
fn fps_ema_reads_unclamped_frame_delta() {
    let mut h = Harness::mono(SURFACE);
    let mut noop = |_: &mut Ui| {};
    h.frame(&mut noop);
    h.set_time(Duration::from_secs(1)).frame(&mut noop);
    assert_eq!(h.ui().frame_runtime.fps_ema, 1.0);
    h.set_time(Duration::from_secs(3)).frame(&mut noop);
    assert_eq!(h.ui().frame_runtime.fps_ema, 1.0f32 * 0.9 + 0.5 * 0.1);
}

/// `Ui::request_relayout` outside a record pass is a caller error, not a silently dropped no-op;
/// inside a record it stays legal.
#[test]
#[should_panic(expected = "outside a record pass")]
fn request_relayout_between_frames_is_a_caller_error() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|_| {});
    h.ui_mut().request_relayout();
}

/// So is a tracked size, which would be tracked by no pass.
#[test]
#[should_panic(expected = "Recorder::tracked_size outside a record pass")]
fn a_tracked_size_between_frames_is_a_caller_error() {
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().tracked_size(WidgetId::from_hash("tracked"));
}

#[test]
fn request_relayout_during_record_is_honored() {
    let mut h = Harness::mono(SURFACE);
    let mut asked = false;
    let report = h.frame_recorded(|ui| {
        if !asked {
            asked = true;
            ui.request_relayout();
        }
    });
    assert_eq!(
        report.processing,
        FrameProcessing::DoubleLayout,
        "the request re-runs this frame's record",
    );
}

/// The record-pass gate is frame-level, not per-layer: `Ui::layer` pushes a layer without opening a
/// node, which a per-layer gate would reject.
#[test]
fn request_relayout_is_legal_from_a_layer_scope_with_nothing_recorded_yet() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        ui.layer(Layer::Popup).show(|ui| {
            ui.request_relayout();
        });
    });
}

/// A frame whose record says another setting shows it whole and asks for no other, and one that
/// says the held settings paints nothing, so an app that says them in every record idles. With no
/// theme transition, so a scheme pick owes no blend of its own.
#[test]
fn a_changed_setting_shows_in_its_own_frame_and_a_held_one_idles() {
    type Set = (&'static str, fn(&mut WindowSettings));
    let sets: [Set; 6] = [
        ("user scale", |settings| {
            settings.user_scale = UserScale::new(1.5).unwrap();
        }),
        ("debug overlay", |settings| {
            settings.debug_overlay.damage_rect = true;
        }),
        ("scheme", |settings| {
            settings.preferences.scheme = Preference::Fixed(ColorScheme::Light);
        }),
        ("motion", |settings| {
            settings.preferences.motion = Preference::Fixed(Reduction::Reduced);
        }),
        ("transparency", |settings| {
            settings.preferences.transparency = Preference::Fixed(Reduction::Reduced);
        }),
        ("power", |settings| {
            settings.preferences.power = Preference::Fixed(Reduction::Reduced);
        }),
    ];
    for (name, set) in sets {
        let mut h = Harness::mono(SURFACE);
        support::set_still_themes(&mut h);
        let mut app = Under {
            settings: h.ui().held_settings(),
            record: |ui: &mut Ui| {
                support::blue_frame(ui, "steady");
            },
        };
        h.frame_app(&mut app);
        assert_eq!(h.frame_app(&mut app).paint, FramePaint::Skip, "{name}");

        set(&mut app.settings);
        let moved = h.frame_app(&mut app);
        assert!(!moved.repaint_requested, "{name}: shown at once");
        let held = h.frame_app(&mut app);
        assert!(!held.repaint_requested, "{name}: held");
        assert_eq!(held.paint, FramePaint::Skip, "{name}: held");
    }
}

/// A record that says another scale lays out and paints under it in that frame: a 100 × 60 surface
/// at 1.25 is 80 × 48 logical, and the frame repaints whole.
#[test]
fn a_changed_scale_lays_out_in_its_own_frame() {
    let mut h = Harness::mono(UVec2::new(100, 60));
    let fill = WidgetId::from_hash("fill");
    let mut seen = Vec::new();
    let mut app = Under {
        settings: WindowSettings::default(),
        record: |ui: &mut Ui| {
            seen.push(ui.display().logical_size());
            Block::new().id(fill).size(SizeSpec::FILL).show(ui);
        },
    };
    h.frame_app(&mut app);
    app.settings.user_scale = UserScale::new(1.25).unwrap();
    let report = h.frame_app(&mut app);
    assert_eq!(report.paint, FramePaint::Full);
    assert!(!report.repaint_requested);
    assert_eq!(seen, [Size::new(100.0, 60.0), Size::new(80.0, 48.0)]);
    assert_eq!(h.rect(fill), Some(Rect::new(0.0, 0.0, 80.0, 48.0)));
}
