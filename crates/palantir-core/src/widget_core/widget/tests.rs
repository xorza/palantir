use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::key_scope::KeyScope;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::layout::visibility::Visibility;
use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
use crate::scene::node::Node;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Ident;
use crate::widget_core::widget::Widget;
use crate::widget_core::widget::internals::id_recipe;
use glam::{BVec2, Vec2};

/// The `default_*` family fills in only where the caller stayed silent (the trait's half of "explicit wins, the theme fills the rest"). A `#[track_caller]` auto id must not count as set, or `default_id` is unreachable.
#[test]
fn default_setters_fill_only_where_the_caller_stayed_silent() {
    let fallback_id = WidgetId::from_hash("fallback");
    let caller_id = WidgetId::from_hash("caller");
    let fallback_padding = Spacing::all(4.0);
    let caller_padding = Spacing::all(9.0);

    let filled = Widget::new()
        .default_id(fallback_id)
        .default_padding(fallback_padding)
        .default_min_width(10.0)
        .default_max_size(Size::new(200.0, 300.0));
    assert!(matches!(filled.ident, Ident::Recipe(IdRecipe::Verbatim(v)) if v == fallback_id));
    assert_eq!(filled.node.padding, Some(fallback_padding));
    assert_eq!(filled.authored().min_width(), Some(10.0));
    assert_eq!(filled.authored().max_height(), Some(300.0));

    // Caller spoke first: every default is a no-op, including the deliberate zero.
    let kept = Widget::new()
        .id(caller_id)
        .padding(caller_padding)
        .min_size(Size::ZERO)
        .max_size(Size::new(50.0, 60.0))
        .default_id(fallback_id)
        .default_padding(fallback_padding)
        .default_min_width(10.0)
        .default_max_size(Size::new(200.0, 300.0));
    assert!(matches!(kept.ident, Ident::Recipe(IdRecipe::Verbatim(v)) if v == caller_id));
    assert_eq!(kept.node.padding, Some(caller_padding));
    assert_eq!(
        kept.authored().min_width(),
        Some(0.0),
        "an explicit zero survives"
    );
    assert_eq!(kept.authored().max_height(), Some(60.0));

    // The rest of the family: each fills a silent field as its setter would, and leaves a set one.
    let authored = |widget: Widget| {
        widget
            .size(30.0)
            .margin(3.0)
            .align(Align::CENTER)
            .clip(ClipMode::Rect)
    };
    let defaulted = |widget: Widget| {
        widget
            .default_size(30.0)
            .default_margin(3.0)
            .default_align(Align::CENTER)
            .default_clip(ClipMode::Rect)
    };
    let other = Widget::new()
        .size(40.0)
        .margin(4.0)
        .align(Align::BOTTOM_RIGHT)
        .clip(ClipMode::Rounded);
    let set = other.node;
    assert_eq!(defaulted(Widget::new()).node, authored(Widget::new()).node);
    assert_eq!(defaulted(other).node, set);

    // `id_salt` is explicit too, so it blocks the fallback the same way.
    let salted = Widget::new().id_salt("row").default_id(fallback_id);
    assert!(matches!(
        salted.ident,
        Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Hash(_)))
    ));
}

#[test]
fn builder_setters_cover_the_complete_external_node_surface() {
    use crate::primitives::layout::sizing::Sizing;

    let id = WidgetId::from_hash("complete-configuration-surface");
    let size: SizeSpec = (Sizing::fixed(40.0), Sizing::fixed(30.0)).into();
    let min_size = Size::new(10.0, 12.0);
    let max_size = Size::new(100.0, 120.0);
    let padding = Spacing::new(1.0, 2.0, 3.0, 4.0);
    let margin = Spacing::new(5.0, 6.0, 7.0, 8.0);
    let align = Align::new(HAlign::Right, VAlign::Bottom);
    let sense = Sense::CLICK | Sense::DRAG;
    let transform = TranslateScale::new(Vec2::new(11.0, 12.0), 1.5);

    let widget = Widget::new()
        .id(id)
        .size(size)
        .min_size(min_size)
        .max_size(max_size)
        .padding(padding)
        .margin(margin)
        .align(align)
        .sense(sense)
        .disabled(true)
        .focusable(true)
        .tab_stop(false)
        .arrow_focus(Axis::Y)
        .tab_idx(-3)
        .input_scope(KeyFilter::TEXT_FIELD)
        .visibility(Visibility::Hidden)
        .clip(ClipMode::Rect)
        .transform(transform);

    assert!(matches!(widget.ident, Ident::Recipe(IdRecipe::Verbatim(value)) if value == id));
    assert_eq!(widget.authored().width(), Some(size.w()));
    assert_eq!(widget.authored().height(), Some(size.h()));
    assert_eq!(widget.authored().min_width(), Some(min_size.w));
    assert_eq!(widget.authored().min_height(), Some(min_size.h));
    assert_eq!(widget.authored().max_width(), Some(max_size.w));
    assert_eq!(widget.authored().max_height(), Some(max_size.h));
    assert_eq!(widget.authored().padding(), Some(padding));
    assert_eq!(widget.authored().margin(), Some(margin));
    assert_eq!(widget.authored().align(), align);
    assert_eq!(widget.authored().sense(), sense);
    assert!(widget.authored().disabled());
    assert!(widget.authored().focusable());
    assert!(!widget.authored().tab_stop());
    assert_eq!(widget.authored().arrow_focus(), Some(Axis::Y));
    assert_eq!(widget.authored().tab_idx(), -3);
    assert_eq!(
        widget.authored().input_scope(),
        KeyFilter::TEXT_FIELD.into()
    );
    assert_eq!(widget.authored().visibility(), Visibility::Hidden);
    assert_eq!(widget.authored().clip(), Some(ClipMode::Rect));
    assert_eq!(widget.authored().transform(), transform);
}

/// The other half of [`builder_setters_cover_the_complete_external_node_surface`]: every reader answers the untouched default on an unconfigured widget.
#[test]
fn authored_readers_answer_the_defaults_before_anything_is_set() {
    let widget = Widget::new();

    assert_eq!(widget.authored().width(), None);
    assert_eq!(widget.authored().height(), None);
    assert_eq!(widget.authored().min_width(), None);
    assert_eq!(widget.authored().min_height(), None);
    assert_eq!(widget.authored().max_width(), None);
    assert_eq!(widget.authored().max_height(), None);
    assert_eq!(widget.authored().padding(), None);
    assert_eq!(widget.authored().margin(), None);
    assert_eq!(widget.authored().clip(), None);
    assert_eq!(widget.authored().align(), Align::default());
    assert_eq!(widget.authored().sense(), Sense::NONE);
    assert!(!widget.authored().disabled());
    assert!(!widget.authored().focusable());
    assert!(widget.authored().tab_stop());
    assert_eq!(widget.authored().arrow_focus(), None);
    assert_eq!(widget.authored().tab_idx(), 0);
    assert_eq!(widget.authored().input_scope(), KeyScope::default());
    assert_eq!(widget.authored().visibility(), Visibility::Visible);
    assert_eq!(widget.authored().transform(), TranslateScale::IDENTITY);
}

/// A setter of one axis writes that axis alone, one of both writes the two, and a default fills
/// each axis the caller left unset.
#[test]
fn each_axis_is_sized_on_its_own() {
    type Sized = [Option<f32>; 6];
    fn sized(widget: &Widget) -> Sized {
        let authored = widget.authored();
        [
            authored.width().and_then(Sizing::fixed_value),
            authored.height().and_then(Sizing::fixed_value),
            authored.min_width(),
            authored.min_height(),
            authored.max_width(),
            authored.max_height(),
        ]
    }
    let set = Some;
    let cases: [(Widget, Sized); 9] = [
        (
            Widget::new().width(3.0),
            [set(3.0), None, None, None, None, None],
        ),
        (
            Widget::new().height(3.0),
            [None, set(3.0), None, None, None, None],
        ),
        (
            Widget::new().min_width(3.0),
            [None, None, set(3.0), None, None, None],
        ),
        (
            Widget::new().min_height(3.0),
            [None, None, None, set(3.0), None, None],
        ),
        (
            Widget::new().max_width(3.0),
            [None, None, None, None, set(3.0), None],
        ),
        (
            Widget::new().max_height(3.0),
            [None, None, None, None, None, set(3.0)],
        ),
        (
            Widget::new()
                .size((3.0, 4.0))
                .min_size((1.0, 2.0))
                .max_size((5.0, 6.0)),
            [set(3.0), set(4.0), set(1.0), set(2.0), set(5.0), set(6.0)],
        ),
        // The height the size set stays under a later width.
        (
            Widget::new().size((3.0, 4.0)).width(7.0),
            [set(7.0), set(4.0), None, None, None, None],
        ),
        (
            Widget::new()
                .width(3.0)
                .min_height(2.0)
                .max_width(5.0)
                .default_size((8.0, 9.0))
                .default_min_size((1.0, 1.0))
                .default_max_size((6.0, 7.0)),
            [set(3.0), set(9.0), set(1.0), set(2.0), set(5.0), set(7.0)],
        ),
    ];
    for (n, (widget, want)) in cases.iter().enumerate() {
        assert_eq!(sized(widget), *want, "case {n}");
    }
}

/// A split, and which half of its node each setter lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Half {
    Frame,
    Body,
    /// The one the caller split, a frame or a body.
    Split,
}

/// The body of a split hugs where the frame does and fills it elsewhere, and is no larger than the
/// frame may be: its maximum, and where it is fixed that size within its bounds.
#[test]
fn a_split_body_is_sized_as_its_frame() {
    const INF: f32 = f32::INFINITY;
    let fixed = (Sizing::fixed(80.0), Sizing::HUG);
    let wide = (Sizing::FILL, Sizing::HUG);
    for (size, min, max, body_size, body_max) in [
        (fixed, (0.0, 0.0), (INF, INF), wide, (80.0, INF)),
        (fixed, (0.0, 0.0), (60.0, 50.0), wide, (60.0, 50.0)),
        (fixed, (95.0, 10.0), (INF, INF), wide, (95.0, INF)),
        (wide, (0.0, 0.0), (60.0, INF), wide, (60.0, INF)),
        (wide, (0.0, 0.0), (INF, INF), wide, (INF, INF)),
    ] {
        let mut frame = Widget::new().size(size).min_size(min).max_size(max);
        let whole = frame.node;
        let body = frame.split_body(WidgetId::from_hash("body")).node;
        assert_eq!(frame.node, whole);
        for (body, size, max) in [
            (body.width, body_size.0, body_max.0),
            (body.height, body_size.1, body_max.1),
        ] {
            assert_eq!((body.size, body.min()), (Some(size), None));
            assert_eq!(body.max().unwrap_or(INF), max);
        }
        assert_eq!(body.align, Align::STRETCH);
    }
}

/// What a caller sets on a widget goes, exactly, to one node of the two a split leaves: its place
/// and its size to the frame, what lays out its children to the body, and its input to the one
/// that keeps its id. The size and its bounds reach the body too, as
/// [`a_split_body_is_sized_as_its_frame`] says. Each row's expectation is the bare split with only that field changed, so a
/// field given to both, to the wrong one or to neither fails.
#[test]
fn a_split_gives_each_setting_to_one_half() {
    type Row = (&'static str, fn(Widget) -> Widget, Half, fn(&mut Node));
    let rows: [Row; 17] = [
        (
            "min_size",
            |w| w.min_size(Size::new(10.0, 20.0)),
            Half::Frame,
            |n| {
                n.width.set_min(10.0);
                n.height.set_min(20.0);
            },
        ),
        (
            "padding",
            |w| w.padding(4.0),
            Half::Body,
            |n| n.padding = Some(Spacing::all(4.0)),
        ),
        (
            "margin",
            |w| w.margin(-2.0),
            Half::Frame,
            |n| n.margin = Some(Spacing::all(-2.0)),
        ),
        (
            "align",
            |w| w.align(Align::CENTER),
            Half::Frame,
            |n| n.align = Align::CENTER,
        ),
        (
            "sense",
            |w| w.sense(Sense::CLICK),
            Half::Split,
            |n| n.flags.set_sense(Sense::CLICK),
        ),
        (
            "disabled",
            |w| w.disabled(true),
            Half::Split,
            |n| n.flags.set_disabled(true),
        ),
        (
            "focusable",
            |w| w.focusable(true),
            Half::Split,
            |n| n.flags.set_focusable(true),
        ),
        (
            "tab_stop",
            |w| w.tab_stop(false),
            Half::Split,
            |n| n.flags.set_tab_stop(false),
        ),
        (
            "arrow_focus",
            |w| w.arrow_focus(Axis::Y),
            Half::Split,
            |n| n.flags.set_arrow_focus(Some(Axis::Y)),
        ),
        (
            "tab_idx",
            |w| w.tab_idx(-3),
            Half::Split,
            |n| n.tab_idx = -3,
        ),
        (
            "input_scope",
            |w| w.input_scope(KeyFilter::ALL),
            Half::Split,
            |n| n.set_key_scope(KeyFilter::ALL.into()),
        ),
        (
            "visibility",
            |w| w.visibility(Visibility::Hidden),
            Half::Frame,
            |n| n.visibility = Visibility::Hidden,
        ),
        (
            "collapsed",
            |w| w.visibility(Visibility::Collapsed),
            Half::Frame,
            |n| n.visibility = Visibility::Collapsed,
        ),
        (
            "clip",
            |w| w.clip(ClipMode::None),
            Half::Body,
            |n| n.clip = Some(ClipMode::None),
        ),
        (
            "rounded clip",
            |w| w.clip(ClipMode::Rounded),
            Half::Body,
            |n| n.clip = Some(ClipMode::Rounded),
        ),
        // A themed default writes the same field as the setter; one row proves it routes too.
        (
            "default_padding",
            |w| w.default_padding(6.0),
            Half::Body,
            |n| n.padding = Some(Spacing::all(6.0)),
        ),
        (
            "transform",
            |w| w.transform(TranslateScale::from_scale(2.0)),
            Half::Body,
            |n| n.transform = TranslateScale::from_scale(2.0),
        ),
    ];

    let part_id = WidgetId::from_hash("part");
    let bare = || Widget::new().id(WidgetId::from_hash("own"));
    // The two nodes of a split of `widget`, and which of them is the caller's.
    let split = |mut widget: Widget, own: Half| {
        let own_id = id_recipe(&widget).raw_id(None);
        let part = match own {
            Half::Body => widget.split_frame(part_id),
            _ => widget.split_body(part_id),
        };
        assert_eq!(id_recipe(&part).raw_id(None), part_id);
        assert_eq!(id_recipe(&widget).raw_id(None), own_id);
        match own {
            Half::Body => [part.node, widget.node],
            _ => [widget.node, part.node],
        }
    };

    for own in [Half::Frame, Half::Body] {
        let [frame, body] = split(bare(), own);
        assert_eq!(frame, Widget::new().node);
        let covers = Widget::new().size(Sizing::HUG).align(Align::STRETCH);
        assert_eq!(body, covers.node);
        for (setter, apply, half, expect) in rows {
            let [mut want_frame, mut want_body] = [frame, body];
            expect(match if half == Half::Split { own } else { half } {
                Half::Frame => &mut want_frame,
                _ => &mut want_body,
            });
            assert!(
                want_frame != frame || want_body != body,
                "`{setter}` row expects the bare split",
            );
            let [got_frame, got_body] = split(apply(bare()), own);
            assert_eq!(got_frame, want_frame, "`{setter}` on the frame");
            assert_eq!(got_body, want_body, "`{setter}` on the body");
        }
        // The body pans its inside, and the half with the input says that the widget does.
        let [mut want_frame, mut want_body] = [frame, body];
        want_body.pans = ScrollAxes::BOTH;
        let input = match own {
            Half::Frame => &mut want_frame,
            _ => &mut want_body,
        };
        input.flags.set_pans(BVec2::TRUE);
        let panned = split(bare().pans(BVec2::TRUE), own);
        assert_eq!(panned, [want_frame, want_body], "`pans`");
    }
}
