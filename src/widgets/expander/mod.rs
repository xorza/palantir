//! The disclosure control: a header that reveals or hides a body.

use std::rc::Rc;

use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_slot::AnimationSlot;
use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::geometry::arrow;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::theme::expander::ExpanderTheme;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::ui::behavior::{Behavior, BehaviorCtx, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::activation::Activation;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::text::Text;

/// A header that reveals or hides a body, like HTML `<details>`.
///
/// ```
/// # use palantir::{Expander, Text, Ui};
/// # fn demo<A>(ui: &mut Ui<A>) {
/// Expander::new("Advanced")
///     .start_open(false)
///     .show(ui, |ui| {
///         Text::new("hidden until asked for").show(ui);
///     });
/// # }
/// ```
///
/// A click on the header, Space or Enter flips it, which it keeps by itself; the response is the
/// header's, and its [`on_change`](crate::Response::on_change) says whether the section is open now,
/// for an app that keeps that too.
///
/// **The body does not record while closed**, so cross-frame rows inside it (a
/// [`TextEdit`](crate::TextEdit)'s unsent edit, a [`Scroll`](crate::Scroll)'s offset) are swept; a
/// section holding any wants [`Self::keep_body`], at the price of a full record every frame. The
/// open flag lives in the state map on the header's id; [`Self::open`], [`Self::close`] and
/// [`Self::is_open`] drive it from outside.
///
/// Its parts are the header, `id.with("header")`, the focusable click target, with `arrow` and
/// `label` under it, and the body, `id.with("body")`, inside `id.with("body").with("reveal")`.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Expander<'a> {
    widget: Widget,
    label: TextInput<'a>,
    start_open: bool,
    keep_body: bool,
    style: Option<&'a ExpanderTheme>,
}

const SLOT_OPEN: AnimationSlot = AnimationSlot::new("open");

impl<'a> Expander<'a> {
    /// A header labeled `label`, closed on its first frame unless [`Self::start_open`] says so.
    #[track_caller]
    pub fn new(label: impl Into<TextInput<'a>>) -> Self {
        Self {
            widget: Widget::vstack(),
            label: label.into(),
            start_open: false,
            keep_body: false,
            style: None,
        }
    }

    /// Whether the section starts open; read until the section's first toggle, by the user
    /// or by [`Self::open`] and [`Self::close`].
    pub const fn start_open(mut self, start_open: bool) -> Self {
        self.start_open = start_open;
        self
    }

    /// Record the body even while closed, under [`Visibility::Collapsed`], which keeps its
    /// cross-frame state from being swept. Default `false`, since costing nothing while closed is the
    /// point.
    pub const fn keep_body(mut self, keep_body: bool) -> Self {
        self.keep_body = keep_body;
        self
    }

    /// Per-instance override of [`Theme::expander`](crate::Theme::expander).
    pub fn style(mut self, s: impl Into<Option<&'a ExpanderTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Record the header, and the body under it while open: `inner` is what the body returned, `None`
    /// in a frame it did not record. One that is closed but [kept](Self::keep_body) records.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<Option<R>, Edit<bool>> {
        let theme = Rc::clone(ui.recorder().theme());
        let t = self.style.unwrap_or(&theme.expander);
        let ambient = theme.text;
        let Self {
            mut widget,
            label,
            start_open,
            keep_body,
            style: _,
        } = self;

        widget.configure().default_size(SizeSpec::FILL_W);
        let id = widget.resolve(ui.recorder());
        let header_id = id.with("header");
        let body_id = id.with("body");
        let stored = ui.recorder().state::<ExpanderState>(header_id).copied();
        let open = stored.and_then(|s| s.open).unwrap_or(start_open);
        let height = stored.and_then(|s| s.height);

        let pass = widget.record(ui, None, |ui| {
            let mut header = Widget::hstack()
                .id(header_id)
                .size(SizeSpec::FILL_W)
                .gap(t.gap)
                .child_align(VAlign::Center)
                .sense(Sense::CLICK)
                .focusable(true);
            let state = header.activation_response(ui.recorder(), Activation::Button);
            let plan = t.plan(&state, (), ambient);
            let look = header.wear(ui.recorder(), plan);

            ui.recorder()
                .behave(header_id, header_id, Toggles { start_open });
            // An open one keeps a row, which `is_open` reads, its body among the readers; one that never
            // opened mints none.
            if open && stored.is_none_or(|s| s.open.is_none()) {
                ui.with_state::<ExpanderState, _>(header_id, |_, s| s.open = Some(true));
            }
            // With no measured height there is nothing to clip against: snap, then animate.
            let spec = if open && height.is_none() {
                AnimationSpec::SNAP
            } else {
                t.defaults.transition
            };
            let swing = ui.recorder().animate(
                AnimationRequest::new(header_id, SLOT_OPEN, f32::from(open)),
                spec,
            );
            // A spring swings past its ends, so the clamp keeps the arrow and the clip in range,
            // and a close shows the body until it rests at 0, not while its swing dips under 0.
            let openness = swing.value.clamp(0.0, 1.0);
            let showing = open || !swing.settled;
            let [a, b, c] = arrow::rotated(t.arrow_size, t.arrow_angle(openness));
            let text = look.text;
            let label = ui.recorder().intern(label);
            header.record(ui, Some(&look.chrome), |ui| {
                let arrow_box = Widget::leaf()
                    .id(header_id.with("arrow"))
                    .size(t.arrow_size);
                arrow_box.record(ui, None, |ui| {
                    ui.recorder()
                        .add_shape(Shape::triangle(a, b, c).radius(t.arrow_radius), text.color);
                });
                Text::new(label)
                    .id(header_id.with("label"))
                    .style(&text)
                    .show(ui.recorder());
            });

            let inner = (showing || keep_body).then(|| {
                // The body records whole inside a wrapper whose clip reveals it; laying it out
                // at a fraction of its height would reflow its text each tween frame, so no frame
                // could measure the height the next clips against.
                let mut reveal = Widget::vstack()
                    .id(body_id.with("reveal"))
                    .size(SizeSpec::FILL_W)
                    .margin(Spacing::new(t.indent, 0.0, 0.0, 0.0));
                let mut body_panel = Widget::vstack()
                    .id(body_id)
                    .size(SizeSpec::FILL_W)
                    .padding(t.body_padding);
                if !showing {
                    reveal = reveal.visibility(Visibility::Collapsed);
                } else if let Some(full) = height.filter(|_| openness < 1.0) {
                    reveal = reveal
                        .max_size(Size::new(f32::INFINITY, openness * full))
                        .clip(ClipMode::Rect);
                    // A body that gives way, as a scroll does, would shrink to the clip and store
                    // that as its height. The cost: a body that shrank while the section was closed
                    // opens toward the height it had, and drops to its own as the tween ends.
                    // Refused, until animated sections matter, as the stock theme animates none: a
                    // share of the height taken by layout, as Flutter's `Expansible` does
                    // (https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/widgets/expansible.dart),
                    // which is exact and puts a factor into the layout tree.
                    body_panel = body_panel.min_size((0.0, full));
                }
                reveal.record(ui, None, |ui| body_panel.record(ui, None, body))
            });
            Pass {
                header: state,
                showing,
                inner,
            }
        });

        // The body lays out whole whenever it shows, so last frame's rect is its height.
        let measured = stored
            .is_some_and(|s| s.shown)
            .then(|| {
                ui.recorder()
                    .response_for(body_id)
                    .layout_rect
                    .map(|r| r.size.h)
            })
            .flatten();
        let cur = ui
            .recorder()
            .state::<ExpanderState>(header_id)
            .copied()
            .unwrap_or_default();
        let row = ExpanderState {
            open: cur.open,
            height: measured.or(height),
            shown: pass.showing,
        };
        if cur != row {
            ui.with_state::<ExpanderState, _>(header_id, |_, s| *s = row);
        }

        InnerResponse {
            response: pass.header.making(),
            inner: pass.inner,
        }
    }
}

/// Driving an expander from outside, by its id.
impl Expander<'static> {
    /// Open the expander `id`.
    pub fn open(commands: &mut UiCommands, id: WidgetId) {
        commands.change_state::<ExpanderState>(id.with("header"), |state| state.open = Some(true));
    }

    /// Close the expander `id`.
    pub fn close(commands: &mut UiCommands, id: WidgetId) {
        commands.change_state::<ExpanderState>(id.with("header"), |state| state.open = Some(false));
    }

    /// Whether the expander `id` is open. Allocates no row.
    pub fn is_open(window: &Window, id: WidgetId) -> bool {
        window
            .state::<ExpanderState>(id.with("header"))
            .is_some_and(|s| s.open == Some(true))
    }
}

impl Configure for Expander<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[derive(Debug)]
struct Pass<R> {
    header: Response,
    showing: bool,
    inner: Option<R>,
}

/// The open flag and the body height the reveal clips against. The height lives on the
/// *header*, recorded every frame, because a skipped body has no response; `shown` is whether the
/// body laid out expanded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ExpanderState {
    /// `None` until a toggle or a call says it.
    open: Option<bool>,
    height: Option<f32>,
    shown: bool,
}

/// Flips the section.
#[derive(Debug)]
struct Toggles {
    start_open: bool,
}

impl Behavior for Toggles {
    type State = ExpanderState;
    type Event = Edit<bool>;

    fn update(
        &mut self,
        state: &mut ExpanderState,
        input: WidgetInput<'_>,
        ctx: &mut BehaviorCtx<'_, Edit<bool>>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input {
            let open = !state.open.unwrap_or(self.start_open);
            state.open = Some(open);
            Edit::step(open, ctx.events);
        }
    }
}

#[cfg(test)]
mod tests;
