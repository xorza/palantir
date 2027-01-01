use glam::Vec2;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder};
use palantir_core::widget::Widget;
use palantir_core::{
    Align, Axis, Configure, HAlign, Layers, Rect, Size, SizeSpec, Sizing, VAlign, Visibility,
};
use palantir_widgets::internals::axis;
use palantir_widgets::{CanvasLayout, GridCell, GridLayout, Stack, Track, WrapStack};

#[derive(Clone, Copy, Debug)]
enum Driver {
    Root,
    Canvas,
    Stack,
    WrapStack,
    ZStack,
    Grid,
}

const DRIVERS: [Driver; 6] = [
    Driver::Root,
    Driver::Canvas,
    Driver::Stack,
    Driver::WrapStack,
    Driver::ZStack,
    Driver::Grid,
];

/// The drivers that hold children, every one but the root.
const CONTAINERS: [Driver; 5] = [
    Driver::Canvas,
    Driver::Stack,
    Driver::WrapStack,
    Driver::ZStack,
    Driver::Grid,
];

const ALIGNED_DRIVERS: [Driver; 4] = [
    Driver::Stack,
    Driver::WrapStack,
    Driver::ZStack,
    Driver::Grid,
];

#[derive(Clone, Copy, Debug)]
struct ArrangeCase {
    axis: Axis,
    slot: f32,
    sizing: Sizing,
    min: f32,
    max: f32,
    margin: f32,
    align: Align,
    /// A fixed child of this extent on the axis for a hugging case to hug; zero records none.
    content: f32,
}

fn axis_sizes(axis: Axis, sizing: Sizing) -> SizeSpec {
    let cross = Sizing::fixed(10.0);
    match axis {
        Axis::X => SizeSpec::new(sizing, cross),
        Axis::Y => SizeSpec::new(cross, sizing),
    }
}

fn add_child(rec: &mut NodeRecorder<'_>, case: ArrangeCase) {
    let child = Widget::new()
        .size(axis_sizes(case.axis, case.sizing))
        .min_size(case.axis.compose_size(case.min, 0.0))
        .max_size(case.axis.compose_size(case.max, f32::INFINITY))
        .margin(case.margin)
        .align(case.align);
    rec.node("child", child, Layers::new(), |rec| {
        if case.content > 0.0 {
            let content = Widget::new().size(axis_sizes(case.axis, Sizing::fixed(case.content)));
            rec.leaf("content", content);
        }
    });
}

fn arrange_with(driver: Driver, case: ArrangeCase) -> Rect {
    let parent_size = case.axis.compose_size(case.slot, 100.0);
    let mut rig = LayoutRig::new();
    rig.run(parent_size, |rec| match driver {
        Driver::Root => add_child(rec, case),
        Driver::Canvas => {
            rec.node(
                "parent",
                Widget::new().size(parent_size),
                CanvasLayout,
                |rec| {
                    add_child(rec, case);
                },
            );
        }
        Driver::Stack => {
            let parent = Widget::new().size(parent_size);
            rec.node(
                "parent",
                parent,
                Stack::along(axis::other(case.axis)).child_align(Align::STRETCH),
                |rec| {
                    add_child(rec, case);
                },
            );
        }
        Driver::WrapStack => {
            let parent = Widget::new().size(parent_size);
            rec.node(
                "parent",
                parent,
                WrapStack::along(axis::other(case.axis)).child_align(Align::STRETCH),
                |rec| {
                    let line = Widget::new().size(axis_sizes(case.axis, Sizing::fixed(case.slot)));
                    rec.leaf("line", line);
                    add_child(rec, case);
                },
            );
        }
        Driver::ZStack => {
            let parent = Widget::new().size(parent_size);
            rec.node(
                "parent",
                parent,
                Layers::new().child_align(Align::STRETCH),
                |rec| add_child(rec, case),
            );
        }
        Driver::Grid => {
            rec.node(
                "parent",
                Widget::new().size(parent_size),
                GridLayout::new().tracks(
                    &[Track::fixed(parent_size.h)],
                    &[Track::fixed(parent_size.w)],
                ),
                |rec| {
                    add_child(rec, case);
                },
            );
        }
    });
    rig.rect("child")
}

/// The hugging `panel` as a container of `driver`, its children `gap` apart where it spaces them,
/// around `body`; a grid takes the columns `cols` and one Hug row.
fn hug_driver(
    rec: &mut NodeRecorder<'_>,
    driver: Driver,
    panel: Widget,
    cols: &[Track],
    gap: f32,
    body: impl FnOnce(&mut NodeRecorder<'_>),
) {
    let id = "panel";
    match driver {
        Driver::Root => unreachable!("the root is not a container"),
        Driver::Canvas => rec.node(id, panel, CanvasLayout, body),
        Driver::Stack => rec.node(id, panel, Stack::row().gap(gap), body),
        Driver::WrapStack => rec.node(id, panel, WrapStack::row().gap(gap), body),
        Driver::ZStack => rec.node(id, panel, Layers::new(), body),
        Driver::Grid => {
            let grid = GridLayout::new().gap(gap);
            rec.node(id, panel, grid.tracks(&[Track::HUG], cols), body);
        }
    }
}

/// One sizing resolves to one extent under every driver, either axis, with or without margin (which alone moves the child off the slot start). Fill floors at its measured minimum in a small slot and stops at its maximum in a larger one; fixed holds under stretch, loses to a larger minimum, and min == max pins it. A hugging node stops at its maximum below its content and floors at its minimum above content and slot (a stretching driver grows a hugging child to the slot).
#[test]
fn sizing_resolves_alike_under_every_driver() {
    #[derive(Debug)]
    struct Row {
        label: &'static str,
        sizing: Sizing,
        slot: f32,
        min: f32,
        max: f32,
        content: f32,
        extent: f32,
    }
    let row = |label, sizing, slot, min, max, content, extent| Row {
        label,
        sizing,
        slot,
        min,
        max,
        content,
        extent,
    };
    let inf = f32::INFINITY;
    let rows = [
        row("fill floors", Sizing::FILL, 50.0, 80.0, inf, 0.0, 80.0),
        row("fill caps", Sizing::FILL, 200.0, 0.0, 80.0, 0.0, 80.0),
        row(
            "fixed holds",
            Sizing::fixed(20.0),
            100.0,
            0.0,
            inf,
            0.0,
            20.0,
        ),
        row(
            "fixed under min",
            Sizing::fixed(20.0),
            100.0,
            30.0,
            inf,
            0.0,
            30.0,
        ),
        row("min equals max", Sizing::FILL, 200.0, 40.0, 40.0, 0.0, 40.0),
        row("hug under max", Sizing::HUG, 100.0, 0.0, 40.0, 60.0, 40.0),
        row("hug over min", Sizing::HUG, 40.0, 50.0, inf, 30.0, 50.0),
    ];
    for Row {
        label,
        sizing,
        slot,
        min,
        max,
        content,
        extent,
    } in rows
    {
        for axis in [Axis::X, Axis::Y] {
            for driver in DRIVERS {
                for margin in [0.0, 10.0] {
                    let case = ArrangeCase {
                        axis,
                        slot,
                        sizing,
                        min,
                        max,
                        margin,
                        align: Align::default(),
                        content,
                    };
                    let rect = arrange_with(driver, case);
                    let at = format!("{label}: {axis:?} {driver:?} margin {margin}");
                    assert_eq!(axis.main(rect.size), extent, "{at}");
                    assert_eq!(axis.main_v(rect.min), margin, "{at}: start");
                }
            }
        }
    }
}

#[test]
fn max_capped_fill_uses_resolved_alignment() {
    for axis in [Axis::X, Axis::Y] {
        let cases = match axis {
            Axis::X => [
                (Align::from(HAlign::Center), 60.0),
                (Align::from(HAlign::Right), 120.0),
            ],
            Axis::Y => [
                (Align::from(VAlign::Center), 60.0),
                (Align::from(VAlign::Bottom), 120.0),
            ],
        };
        for driver in ALIGNED_DRIVERS {
            for (align, expected_offset) in cases {
                let case = ArrangeCase {
                    axis,
                    slot: 200.0,
                    sizing: Sizing::FILL,
                    min: 0.0,
                    max: 80.0,
                    margin: 0.0,
                    align,
                    content: 0.0,
                };
                let rect = arrange_with(driver, case);
                assert_eq!(axis.main(rect.size), 80.0, "{axis:?} {driver:?}");
                assert_eq!(
                    axis.main_v(rect.min),
                    expected_offset,
                    "{axis:?} {driver:?} {align:?}",
                );
            }
        }
    }
}

/// A childless hugging panel arranges to its padding alone, 5 on each side, under every driver.
#[test]
fn an_empty_driver_hugs_its_padding() {
    for driver in CONTAINERS {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(200.0, 200.0), |rec| {
            let panel = Widget::new().padding(5.0);
            hug_driver(rec, driver, panel, &[Track::HUG], 0.0, |_| {});
        });
        assert_eq!(
            rig.rect("panel"),
            Rect::new(0.0, 0.0, 10.0, 10.0),
            "{driver:?}"
        );
    }
}

/// A collapsed child takes no room under any driver: no hugging growth, gap, or sibling shift, zero size. Children: 20×20 `a`, collapsed 50×50 `gone`, 30×20 `b`, gap 10. Stack and wrap put `b` at 20 + 10 = 30 and hug 30 + 30 = 60. Canvas places `b` by hand and `gone` at (100, 100). Grid puts `gone` in `a`'s cell and `b` in the next column. Zstack overlaps `a` and `b` at the origin and hugs the wider, 30.
#[test]
fn a_collapsed_child_takes_no_room() {
    for driver in CONTAINERS {
        let child =
            |rec: &mut NodeRecorder<'_>, id: &str, size: (f32, f32), at: (f32, f32), col: u16| {
                let mut leaf = Widget::new().size(size);
                if id == "gone" {
                    leaf = leaf.visibility(Visibility::Collapsed);
                }
                match driver {
                    Driver::Canvas => rec.with_child_data(Vec2::from(at), |rec| rec.leaf(id, leaf)),
                    Driver::Grid => {
                        rec.with_child_data(GridCell::at(0, col), |rec| rec.leaf(id, leaf));
                    }
                    _ => rec.leaf(id, leaf),
                }
            };
        let mut rig = LayoutRig::new();
        rig.run(Size::new(400.0, 400.0), |rec| {
            hug_driver(
                rec,
                driver,
                Widget::new(),
                &[Track::HUG, Track::HUG],
                10.0,
                |rec| {
                    child(rec, "a", (20.0, 20.0), (0.0, 0.0), 0);
                    child(rec, "gone", (50.0, 50.0), (100.0, 100.0), 0);
                    child(rec, "b", (30.0, 20.0), (30.0, 0.0), 1);
                },
            );
        });
        let (b_x, panel_w) = match driver {
            Driver::ZStack => (0.0, 30.0),
            _ => (30.0, 60.0),
        };
        assert_eq!(
            rig.rect("panel"),
            Rect::new(0.0, 0.0, panel_w, 20.0),
            "{driver:?}: the panel"
        );
        assert_eq!(
            rig.rect("a"),
            Rect::new(0.0, 0.0, 20.0, 20.0),
            "{driver:?}: a"
        );
        assert_eq!(
            rig.rect("b"),
            Rect::new(b_x, 0.0, 30.0, 20.0),
            "{driver:?}: b"
        );
        assert_eq!(
            rig.rect("gone").size,
            Size::ZERO,
            "{driver:?}: the collapsed child"
        );
    }
}

/// A hidden child keeps its slot: in a gap-10 row of three 40-wide blocks, the hidden middle one
/// sits at 40 + 10 = 50 and `b` past it and both gaps, at 50 + 40 + 10 = 100.
#[test]
fn a_hidden_child_keeps_its_slot() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 100.0), |rec| {
        rec.node("row", Widget::new(), Stack::row().gap(10.0), |rec| {
            rec.leaf("a", Widget::new().size(40.0));
            rec.leaf(
                "hid",
                Widget::new().size(40.0).visibility(Visibility::Hidden),
            );
            rec.leaf("b", Widget::new().size(40.0));
        });
    });
    assert_eq!(rig.rect("hid"), Rect::new(50.0, 0.0, 40.0, 40.0));
    assert_eq!(rig.rect("b"), Rect::new(100.0, 0.0, 40.0, 40.0));
}

/// A collapsed fill child drops its weight: beside it, two weight-1 fills split a 400-wide row
/// 200 / 200, where its weight 3 would have left them 80 each.
#[test]
fn a_collapsed_child_drops_its_fill_weight() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 100.0), |rec| {
        rec.node(
            "row",
            Widget::new().width(Sizing::FILL),
            Stack::row(),
            |rec| {
                let fill = |weight| Widget::new().width(Sizing::fill(weight));
                rec.leaf("a", fill(1.0));
                rec.leaf("gone", fill(3.0).visibility(Visibility::Collapsed));
                rec.leaf("b", fill(1.0));
            },
        );
    });
    let (a, b) = (rig.rect("a"), rig.rect("b"));
    assert_eq!((a.min.x, a.size.w), (0.0, 200.0));
    assert_eq!((b.min.x, b.size.w), (200.0, 200.0));
}
