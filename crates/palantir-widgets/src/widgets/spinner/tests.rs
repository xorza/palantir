use crate::tests_kit::harness_kit::{self, Ui};
use std::f32::consts::TAU;
use std::time::Duration;

use glam::UVec2;
use glam::Vec2;

use crate::tests_kit::size_trio::SizeTrio;
use crate::theme::Theme;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::spinner::Spinner;
use crate::widgets::spinner::spinner_theme::SpinnerTheme;
use crate::widgets::spinner::{SpinnerCircle, comet};
use palantir_core::{ColorScheme, Configure, RgbaF32, Size, Sizing, Visibility, WidgetId};
use palantir_host::Harness;
use palantir_render::{DrawnPaint, DrawnPath};

/// The trace circle insets by half the stroke width (round caps), sits at the center of its
/// box, and degenerate sizes clamp at zero.
#[test]
fn spinner_circle_insets_by_half_width() {
    assert_eq!(
        SpinnerCircle::new(Vec2::splat(24.0), 24.0, 2.0),
        SpinnerCircle {
            center: Vec2::splat(12.0),
            radius: 11.0,
        }
    );
    assert_eq!(
        SpinnerCircle::new(Vec2::new(30.0, 40.0), 30.0, 2.0),
        SpinnerCircle {
            center: Vec2::new(15.0, 20.0),
            radius: 14.0,
        }
    );
    assert_eq!(SpinnerCircle::new(Vec2::splat(4.0), 4.0, 8.0).radius, 0.0);
    // The default sweep leaves a gap; a full turn would read as a static ring.
    assert!(Theme::stock(ColorScheme::Dark).widgets.spinner.sweep < TAU);
}

const SPIN: WidgetId = WidgetId::named("spin");

/// An arc a spinner drew.
#[derive(Clone, Copy, Debug)]
struct DrawnArc {
    center: Vec2,
    radius: f32,
    sweep: f32,
    width: f32,
}

/// The one arc the spinner [`SPIN`] drew, at rest: what it draws leaves its turn out.
fn arc(h: &Harness) -> DrawnArc {
    let drawn = h.drawn(SPIN);
    let [drawn] = &*drawn else {
        panic!("a spinner draws one arc: {drawn:?}");
    };
    match drawn.paint {
        DrawnPaint::Stroke {
            path:
                DrawnPath::Arc {
                    center,
                    radius,
                    start: _,
                    sweep,
                },
            width,
            ..
        } => DrawnArc {
            center,
            radius,
            sweep,
            width,
        },
        ref other => panic!("a spinner draws an arc, not {other:?}"),
    }
}

/// A window in a theme whose spinner is `spinner`.
fn themed(spinner: SpinnerTheme) -> Harness {
    let mut theme = harness_kit::theme();
    theme.widgets.spinner = spinner;
    harness_kit::themed(UVec2::new(200, 200), theme)
}

/// Sweep and stroke come from `WidgetsTheme::spinner`. The stroke width is `diameter * width_ratio`
/// floored at `min_stroke_width`.
#[test]
fn the_arc_follows_the_spinner_theme() {
    fn recorded(theme: SpinnerTheme, diameter: f32, width: Option<f32>) -> DrawnArc {
        let mut h = themed(theme);
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                let spinner = Spinner::new().id(SPIN).size(diameter);
                match width {
                    Some(px) => spinner.stroke_width(px),
                    None => spinner,
                }
                .show(ui);
            });
        });
        arc(&h)
    }

    let stock = Theme::stock(ColorScheme::Dark).widgets.spinner;
    let arc = recorded(stock.clone(), 50.0, None);
    assert_eq!(arc.sweep, stock.sweep, "sweep is themed");
    assert_eq!(arc.width, 50.0 * stock.width_ratio);

    let small = recorded(stock.clone(), 12.5, None).width;
    assert_eq!(small, 12.5 * stock.width_ratio);
    assert_ne!(arc.width, small);

    let tiny = stock.min_stroke_width / stock.width_ratio * 0.5;
    let floored = recorded(stock.clone(), tiny, None).width;
    assert_eq!(
        floored, stock.min_stroke_width,
        "tiny spinner floors at min_stroke_width, got {floored}"
    );

    // An explicit width replaces the derived one, floor included.
    let explicit = stock.min_stroke_width * 0.5;
    assert_eq!(
        recorded(stock.clone(), 50.0, Some(explicit)).width,
        explicit
    );

    let loud = SpinnerTheme {
        sweep: 1.0,
        width_ratio: 0.5,
        ..stock
    };
    let loud = recorded(loud, 50.0, None);
    assert_eq!((loud.sweep, loud.width), (1.0, 25.0));
    assert_ne!(arc.sweep, loud.sweep);
    assert_ne!(arc.width, loud.width);
}

/// A spinner of no sweep, or of no radius under a stroke as wide as it, draws no arc, as the dot
/// its cap would paint is the comet's transparent tail, and schedules no turn.
#[test]
fn a_spinner_of_no_length_draws_nothing() {
    let stock = Theme::stock(ColorScheme::Dark).widgets.spinner;
    for (label, sweep, width) in [
        ("no sweep", 0.0, None),
        ("no radius", stock.sweep, Some(24.0)),
    ] {
        let mut h = themed(SpinnerTheme {
            sweep,
            ..stock.clone()
        });
        let report = h.frame(|ui| {
            let spinner = Spinner::new().id(SPIN).size(24.0);
            match width {
                Some(px) => spinner.stroke_width(px),
                None => spinner,
            }
            .show(ui);
        });
        assert_eq!(h.drawn(SPIN), [], "{label}");
        assert_eq!(report.repaint_at, None, "{label}");
    }
    assert_eq!(
        comet().stops[0].color().a,
        0.0,
        "the comet's tail is transparent"
    );
}

/// Comet trail: transparent white tail, opaque white head, so the stroke color, which they multiply, sets
/// the hue, and a translucent one keeps its alpha at the head.
#[test]
fn comet_fades_tail_to_head() {
    let ramp = comet();
    assert_eq!(ramp.stops.len(), 2);
    let (tail, head) = (ramp.stops[0], ramp.stops[1]);
    assert_eq!((tail.offset(), head.offset()), (0.0, 1.0));
    assert_eq!(tail.color(), RgbaF32::new(1.0, 1.0, 1.0, 0.0));
    assert_eq!(head.color(), RgbaF32::WHITE);
}

/// A spinner sizes as a leaf: an explicit size or `HUG` replaces the box, and the default is
/// the theme's diameter square. A fixed size draws the arc across its shorter side, centered:
/// 30 × 40 draws a 30 px arc around (15, 20); `HUG` draws the theme's.
#[test]
fn a_fixed_size_sets_the_box_and_the_arc() {
    let stock = Theme::stock(ColorScheme::Dark).widgets.spinner;
    let trio = SizeTrio::of(
        (Sizing::fixed(30.0), Sizing::fixed(40.0)),
        |ui, id, size| {
            let mut spinner = Spinner::new().id(id);
            if let Some(size) = size {
                spinner = spinner.size(size);
            }
            spinner.show(ui);
        },
    );
    assert_eq!(
        trio,
        SizeTrio {
            sized: Size::new(30.0, 40.0),
            hug: Size::ZERO,
            default: Size::new(stock.diameter, stock.diameter),
        }
    );

    let sized = |size: (Sizing, Sizing)| {
        let mut h = harness_kit::mono(UVec2::new(200, 200));
        h.frame(|ui| {
            Spinner::new().id(SPIN).size(size).show(ui);
        });
        arc(&h)
    };
    let width = (30.0 * stock.width_ratio).max(stock.min_stroke_width);
    let fixed = sized((Sizing::fixed(30.0), Sizing::fixed(40.0)));
    assert_eq!(fixed.center, Vec2::new(15.0, 20.0));
    assert_eq!(fixed.radius, (30.0 - width) * 0.5);
    let hug = sized((Sizing::HUG, Sizing::HUG));
    let theme_width = (stock.diameter * stock.width_ratio).max(stock.min_stroke_width);
    assert_eq!(hug.radius, (stock.diameter - theme_width) * 0.5);
}

#[derive(Clone, Copy, Debug)]
enum InvisibleSpinnerCase {
    Hidden,
    Collapsed,
    HiddenAncestor,
}

fn show_spinner_case(ui: &mut Ui, case: InvisibleSpinnerCase) {
    match case {
        InvisibleSpinnerCase::Hidden => {
            Spinner::new()
                .id(WidgetId::from_hash("spinner"))
                .visibility(Visibility::Hidden)
                .show(ui);
        }
        InvisibleSpinnerCase::Collapsed => {
            Spinner::new()
                .id(WidgetId::from_hash("spinner"))
                .visibility(Visibility::Collapsed)
                .show(ui);
        }
        InvisibleSpinnerCase::HiddenAncestor => {
            Panel::hstack()
                .id(WidgetId::from_hash("hidden-parent"))
                .visibility(Visibility::Hidden)
                .show(ui, |ui| {
                    Spinner::new().id(WidgetId::from_hash("spinner")).show(ui);
                });
        }
    }
}

/// A spinner nobody sees draws nothing and asks for no frame.
#[test]
fn an_invisible_spinner_schedules_no_frame() {
    for case in [
        InvisibleSpinnerCase::Hidden,
        InvisibleSpinnerCase::Collapsed,
        InvisibleSpinnerCase::HiddenAncestor,
    ] {
        let mut h = harness_kit::mono(UVec2::new(100, 100));
        let report = h.frame(|ui| {
            show_spinner_case(ui, case);
        });
        assert_eq!(h.drawn(WidgetId::from_hash("spinner")), [], "{case:?}");
        assert_eq!(report.repaint_at, None, "{case:?}");
    }
}

/// Hiding a spinner stops its turn in that frame, and showing it again resumes it in that one.
#[test]
fn a_spin_stops_while_hidden_and_resumes_when_shown() {
    let mut h = harness_kit::mono(UVec2::new(100, 100));
    for (ms, visibility, arc_count) in [
        (0, Visibility::Visible, 1),
        (16, Visibility::Hidden, 0),
        (32, Visibility::Visible, 1),
    ] {
        let at = Duration::from_millis(ms);
        // A change of state records a frame, where a turn alone would only paint.
        h.command(|commands| commands.change_state::<()>(SPIN, |()| {}));
        h.set_time(at);
        let report = h.frame(|ui| {
            Spinner::new().id(SPIN).visibility(visibility).show(ui);
        });
        assert_eq!(h.drawn(SPIN).len(), arc_count, "{ms} ms");
        let repaint_at = (arc_count == 1).then_some(at);
        assert_eq!(report.repaint_at, repaint_at, "{ms} ms");
    }
}

/// A spinner out of view schedules no frame, as its turns paint nothing:
/// clipped by a scroll viewport, and past the surface edge with no clip on its branch. A
/// scroll that shows it records, and that frame schedules its turn at once.
#[test]
fn a_spinner_out_of_view_schedules_no_frame() {
    let scroll = WidgetId::from_hash("scroll");
    let in_scroll = |ui: &mut Ui| {
        Scroll::vertical()
            .id(scroll)
            .size((100.0, 50.0))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("above"))
                    .size((100.0, 200.0))
                    .show(ui);
                Spinner::new().id(WidgetId::from_hash("spinner")).show(ui);
            });
    };
    let mut h = harness_kit::mono(UVec2::new(100, 100));
    let clipped = h.frame(in_scroll);
    assert_eq!(clipped.repaint_at, None, "the viewport clips the spinner");

    h.command(|commands| Scroll::set_offset(commands, scroll, Vec2::new(0.0, 200.0)));
    let shown_at = Duration::from_millis(16);
    let shown = h.set_time(shown_at).frame(in_scroll);
    assert_eq!(shown.repaint_at, Some(shown_at), "scrolled into view");

    let mut h = harness_kit::mono(UVec2::new(100, 100));
    let below = h.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("column"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("above"))
                    .size((100.0, 150.0))
                    .show(ui);
                Spinner::new().id(WidgetId::from_hash("spinner")).show(ui);
            });
    });
    assert_eq!(below.repaint_at, None, "the surface edge hides the spinner");
}
