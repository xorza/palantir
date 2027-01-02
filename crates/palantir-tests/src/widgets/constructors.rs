//! Every constructor takes its caller's line for its id, which only the widget's own recipe tells.

use palantir_core::internals::{IdRecipe, NoopPaint, ScopedRecipe, id_recipe};
use palantir_core::parts::{UiResources, assets};
use palantir_core::{Axis, ColorCoords, ColorModel, Configure, RgbaF32};
use palantir_widgets::{
    Block, Button, Canvas, Checkbox, ColorButton, ColorField, ColorPicker, ColorStrip, ColorSwatch,
    ComboBox, DockState, DockView, DragValue, EditableLabel, Expander, GpuView, Grid, MenuBar,
    MenuItem, MenuSeparator, Modal, Panel, Popup, ProgressBar, RadioGroup, Scroll, Separator,
    Slider, Spinner, SplitSize, Splitter, Switch, TabStrip, TabbedView, Text, TextEdit,
};
use std::panic::Location;

/// Every constructor takes its caller's line for its id, so two widgets a caller writes on two
/// lines keep two states: one without `#[track_caller]` names a line of its own file, which makes
/// all its widgets twins. A constructor that derives its id from an argument is no row:
/// `PopupTrigger::on`, `Tooltip::on` and `Menu`'s others.
#[test]
fn every_constructor_takes_its_call_site_for_an_id() {
    fn site<W: Configure>(mut widget: W) -> &'static Location<'static> {
        match id_recipe(widget.configure()) {
            IdRecipe::Scoped(ScopedRecipe::Auto(at)) => at,
            other => panic!("no call site: {other:?}"),
        }
    }
    let color = RgbaF32::WHITE;
    let coords = ColorCoords::new(ColorModel::Hsv, 0.0, 0.0, 1.0);
    let number = 0.5_f64;
    let (text, split) = (String::new(), SplitSize::HALF);
    let painter = assets::new(UiResources::isolated_mono()).load_painter(NoopPaint);
    let dock = DockState::new(0_u32);
    let rows = [
        ("Block", site(Block::new())),
        ("DockView", site(DockView::new(&dock))),
        ("Button", site(Button::unlabeled())),
        ("Checkbox", site(Checkbox::new(false))),
        (
            "ColorButton",
            site(ColorButton::new(ColorPicker::new(color))),
        ),
        ("ColorField", site(ColorField::new(coords))),
        ("ColorPicker", site(ColorPicker::new(color))),
        ("ColorStrip::hue", site(ColorStrip::hue(coords))),
        ("ColorStrip::alpha", site(ColorStrip::alpha(color))),
        ("ColorSwatch", site(ColorSwatch::new(RgbaF32::WHITE))),
        ("ComboBox::new", site(ComboBox::new(&"a", ["a"], |_| "a"))),
        ("DragValue", site(DragValue::new(number))),
        ("EditableLabel", site(EditableLabel::new("a"))),
        ("Expander", site(Expander::new("a"))),
        ("GpuView", site(GpuView::new(&painter, 0))),
        ("Grid", site(Grid::new())),
        ("MenuBar", site(MenuBar::new())),
        ("MenuItem", site(MenuItem::new("a"))),
        ("MenuSeparator", site(MenuSeparator::new())),
        ("Modal", site(Modal::new())),
        ("Panel::hstack", site(Panel::hstack())),
        ("Panel::vstack", site(Panel::vstack())),
        ("Panel::along", site(Panel::along(Axis::X))),
        ("Panel::wrap_hstack", site(Panel::wrap_hstack())),
        ("Panel::wrap_vstack", site(Panel::wrap_vstack())),
        ("Panel::wrap_along", site(Panel::wrap_along(Axis::X))),
        ("Panel::zstack", site(Panel::zstack())),
        ("Canvas", site(Canvas::new())),
        ("Popup", site(Popup::new())),
        ("ProgressBar", site(ProgressBar::new(0.5))),
        ("RadioGroup", site(RadioGroup::new(&0))),
        ("Scroll::vertical", site(Scroll::vertical())),
        ("Scroll::horizontal", site(Scroll::horizontal())),
        ("Scroll::both", site(Scroll::both())),
        ("Separator::horizontal", site(Separator::horizontal())),
        ("Separator::vertical", site(Separator::vertical())),
        ("Separator::along", site(Separator::along(Axis::X))),
        ("Slider", site(Slider::new(number, 0.0..=1.0))),
        ("Spinner", site(Spinner::new())),
        ("Splitter::row", site(Splitter::row(split))),
        ("Splitter::col", site(Splitter::col(split))),
        ("Splitter::along", site(Splitter::along(Axis::X, split))),
        ("Switch", site(Switch::new(false))),
        ("TabStrip", site(TabStrip::new(&[]))),
        ("TabbedView::new", site(TabbedView::new(0, &["a"], |_| "a"))),
        ("Text", site(Text::new("a"))),
        ("TextEdit::new", site(TextEdit::new(text.as_str()))),
    ];
    for (constructor, at) in rows {
        assert_eq!(at.file(), file!(), "{constructor} takes {at}");
    }
}
