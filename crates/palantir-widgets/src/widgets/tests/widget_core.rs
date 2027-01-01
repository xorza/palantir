//! The node setters and ids as each bundled widget hands them to its `Widget`, which
//! `widget_core`'s own tests cannot name.

use glam::{UVec2, Vec2};

use crate::domain;
use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::tests_kit::panics;
use crate::widgets::button::Button;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::grid::Grid;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::panel::Panel;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::zoom_config::ZoomConfig;
use crate::widgets::separator::Separator;
use crate::widgets::slider::Slider;
use crate::widgets::spinner::Spinner;
use palantir_core::widget::ConfigureDefaults;
use palantir_core::{Configure, RgbaF32, Sense, Size, Sizing, Spacing, TranslateScale, WidgetId};
use palantir_host::Harness;

/// The id `button` records under, alone in a window.
fn id_of(button: Button<'_>) -> WidgetId {
    let mut h = harness_kit::mono(UVec2::new(200, 100));
    let mut button = Some(button);
    let mut id = None;
    h.frame(|ui| {
        if let Some(button) = button.take() {
            id = Some(button.show(ui).id);
        }
    });
    id.expect("a frame that recorded")
}

#[test]
fn widget_specific_node_setters_reach_the_inner_node() {
    let transform = TranslateScale::new(Vec2::new(4.0, 5.0), 2.0);
    let mut panel = Panel::hstack().transform(transform);
    let mut grid = Grid::new().transform(transform);
    assert_eq!(panel.configure().authored().transform(), transform);
    assert_eq!(grid.configure().authored().transform(), transform);

    let mut item = MenuItem::new("Open").disabled(false);
    assert!(!item.configure().authored().disabled());

    let mut scroll = Scroll::both().zoom_config(ZoomConfig::default());
    assert_eq!(
        scroll.configure().authored().sense(),
        Sense::SCROLL | Sense::PINCH,
    );
}

/// `id_salt(...)` overrides `auto_id`: the same key on different lines gives the same id, and
/// another key another.
#[test]
fn id_salt_overrides_auto_id() {
    let first = id_of(Button::unlabeled().id_salt("k"));
    let again = id_of(Button::unlabeled().id_salt("k"));
    assert_eq!(first, again);
    assert_ne!(first, id_of(Button::unlabeled().id_salt("j")));
}

/// [`Configure::auto_id`] takes the id again from its own call site: two buttons of one helper
/// share the helper's line, and `.auto_id()` on two lines of the caller tells them apart.
#[test]
fn auto_id_redirects_to_call_site() {
    fn helper() -> Button<'static> {
        Button::unlabeled().auto_id()
    }
    assert_eq!(id_of(helper()), id_of(helper()));
    let a = id_of(helper().auto_id());
    let b = id_of(helper().auto_id());
    assert_ne!(a, b);
}

/// A themed fallback faces the same check as an authored value, in every build: padding edges are
/// lengths, margin edges offsets. A non-finite edge, or one past an f16 lane as 70000 is, never
/// gets that far: `Spacing` refuses it where it is built.
#[test]
fn spacings_validate_their_kinds_authored_or_themed() {
    type Case = (&'static str, fn() -> Panel);
    let lane = "a spacing lane must be finite and round to within ±65504 in f16";
    let cases: &[Case] = &[
        (domain::LENGTH_RULE, || {
            Panel::vstack().default_padding(-1.0)
        }),
        (domain::LENGTH_RULE, || {
            Panel::vstack().padding(Spacing::new(0.0, 0.0, 0.0, -2.0))
        }),
    ];
    for &(rule, build) in cases {
        panics::assert_with(rule, build);
    }
    let unbuilt: &[fn()] = &[
        || drop(Panel::vstack().default_padding(f32::NAN)),
        || drop(Panel::vstack().padding(Spacing::new(0.0, 0.0, 0.0, f32::INFINITY))),
        || drop(Panel::vstack().margin(Spacing::new(f32::NEG_INFINITY, 0.0, 0.0, 0.0))),
        || drop(Panel::vstack().default_padding(70000.0)),
        || drop(Panel::vstack().padding(70000.0)),
        || drop(Panel::vstack().default_margin(70000.0)),
        || drop(Panel::vstack().margin(70000.0)),
        || drop(Scroll::vertical().content_margin(70000.0)),
        || drop(Scroll::vertical().inset(70000.0)),
    ];
    for &build in unbuilt {
        panics::assert_with(lane, build);
    }
    // A negative margin is an offset, so it is taken.
    let _ = Panel::vstack().margin(-4.0);
}

/// A widget reads its own `disabled` and that of what is around it from this frame's record, ahead
/// of the cascade: as it is disabled, and as it is enabled again.
#[test]
fn a_widget_reads_this_frames_disabled() {
    let id = WidgetId::from_hash("self-disabled");
    let mut h = harness_kit::mono(UVec2::new(200, 100));
    let record = |ui: &mut Ui, disabled: bool| {
        let panel = Panel::vstack()
            .id(id)
            .sense(Sense::CLICK)
            .disabled(disabled);
        let shown = panel.show(ui, |ui| Button::unlabeled().auto_id().show(ui).disabled);
        [shown.disabled, shown.inner]
    };
    for disabled in [false, true, false] {
        let mut shown = Vec::new();
        h.frame(|ui| shown.push(record(ui, disabled)));
        assert_eq!(shown[0], [disabled; 2], "in the first record");
    }
}

/// One axis set leaves the other at the widget's own default, in a 400 × 300 column. A spinner is
/// round, so the side that is set sizes the other.
#[test]
fn an_axis_set_alone_keeps_the_default_of_the_other() {
    let mut theme = harness_kit::theme();
    theme.widgets.slider.knob_diameter = 20.0;
    theme.widgets.progress_bar.thickness = 6.0;
    theme.widgets.separator.thickness = 2.0;
    theme.widgets.color_picker.swatch_size = 22.0;
    theme.widgets.spinner.diameter = 24.0;
    let mut h: Harness = harness_kit::themed(UVec2::new(400, 300), theme);
    let red = RgbaF32::srgb(1.0, 0.0, 0.0);
    let ids = h.record_value(|ui| {
        let column = Panel::vstack().auto_id().size(Sizing::FILL);
        column
            .show(ui, |ui| {
                [
                    Slider::new(0.5, 0.0..=1.0).width(50.0).show(ui).id,
                    Slider::new(0.5, 0.0..=1.0).height(30.0).show(ui).id,
                    ProgressBar::new(0.5).width(50.0).show(ui).id,
                    ProgressBar::new(0.5).height(9.0).show(ui).id,
                    Separator::horizontal().width(50.0).show(ui).id,
                    Separator::horizontal().height(9.0).show(ui).id,
                    ColorSwatch::new(red).width(50.0).show(ui).id,
                    ColorSwatch::new(red).height(9.0).show(ui).id,
                    Spinner::new().width(50.0).show(ui).id,
                    Spinner::new().height(9.0).show(ui).id,
                    Spinner::new().size((50.0, 9.0)).show(ui).id,
                ]
            })
            .inner
    });
    let sizes = ids.map(|id| {
        let Size { w, h } = h.layout_rect(id).unwrap().size;
        (w, h)
    });
    assert_eq!(
        sizes,
        [
            (50.0, 20.0),
            (400.0, 30.0),
            (50.0, 6.0),
            (400.0, 9.0),
            (50.0, 2.0),
            (400.0, 9.0),
            (50.0, 22.0),
            (22.0, 9.0),
            (50.0, 50.0),
            (9.0, 9.0),
            (50.0, 9.0),
        ]
    );
}
