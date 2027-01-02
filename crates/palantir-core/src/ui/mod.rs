//! [`Ui`], the handle an app authors a frame through, over the [`Recorder`] that holds the retained
//! state the frame reads and writes. A host's `WindowFrames` holds it and
//! runs the frame.

pub(crate) mod added_shape;
pub(crate) mod app;
pub(crate) mod assets;
pub(crate) mod commands;
pub(crate) mod edit_end;
pub(crate) mod end_event;
pub(crate) mod frame;
pub(crate) mod frame_asks;
pub(crate) mod frame_cause;
pub(crate) mod frame_report;
mod frame_stats_readout;
mod handling;
pub(crate) mod host_facts;
pub(crate) mod inspected_widget;
pub(crate) mod layer_scope;
pub(crate) mod layout_reads;
pub(crate) mod loop_policy;
pub(crate) mod overlay_close;
pub(crate) mod overlay_stack;
pub(crate) mod record_pass;
pub(crate) mod recorder;
pub(crate) mod recorder_parts;
pub(crate) mod resolved_preferences;
pub(crate) mod resources;
pub(crate) mod routing;
mod rows;
pub(crate) mod shown_frame;
pub(crate) mod texel_surface;
pub(crate) mod ui_preferences;
pub(crate) mod value_event;
pub(crate) mod window;
pub(crate) mod window_settings;

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

use bytemuck::TransparentWrapper;

use crate::common::tracy;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::node::Node;
use crate::ui::app::App;
use crate::ui::frame::Frame;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recorder;
use crate::ui::recorder_parts::RecorderParts;
use crate::ui::routing::row_store::MapAt;
use crate::ui::routing::to_action::ToAction;
use crate::ui::window::Window;
use crate::ui::window::window_parts::WindowParts;

/// A record in progress whose rows give an `A`: the app's [action](crate::App::Action), or that of a
/// page under a [map](Self::map). An app names the type once, in an alias:
///
/// ```
/// enum Action { Save }
/// type Ui = palantir_core::Ui<Action>;
/// ```
///
/// Derefs to the [`Recorder`], so what records a widget takes that, and compiles once for every app;
/// only what runs a caller's body keeps the action. As GPUI's `Context<'a, T>` derefs to its `App`
/// ([`context.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/app/context.rs)).
#[derive(Debug, TransparentWrapper)]
#[repr(transparent)]
#[transparent(Held)]
pub struct Ui<A> {
    held: Held,
    /// What the rows give, which nothing held names.
    action: PhantomData<fn() -> A>,
}

/// The recorder as a [`Ui`] wraps it. Crate-private, so that no app makes a `Ui` of another action
/// through the `Ui`'s [`TransparentWrapper`].
#[derive(Debug)]
pub(crate) struct Held(Recorder);

pub fn open<A>(window: Window) -> Ui<A> {
    Ui {
        held: Held(RecorderParts::open(window)),
        action: PhantomData,
    }
}

/// Open the record of `frame` under the settings its window holds, for an app with none of its own.
pub const fn of_frame<A>(Frame(ui): Frame<'_, A>) -> &mut Ui<A> {
    ui
}

/// One pass of `app`'s record in `ui`: open it, run it under the viewport's node, and seal the tree.
pub fn record_pass<T: App>(ui: &mut Ui<T::Action>, app: &T, pass: RecordPass) {
    tracy::zone!("ui::record_pass");
    ui.parts.open_pass(pass);
    // Synthetic viewport root for Layer::Main; else the first user node becomes the root and
    // layout forces its rect to the surface, overriding its `Sizing` / `Sense`.
    let viewport_id = ui.resolve_ident(IdRecipe::Verbatim(WidgetId::VIEWPORT));
    ui.open_node(
        viewport_id,
        &Node::viewport(),
        NodeLayout::Layers(Align::default()),
        None,
    );
    {
        tracy::zone!("App::record");
        app.record(Frame(ui));
    }
    if WindowParts::of(ui).settings().debug_overlay.frame_stats {
        frame_stats_readout::record(ui);
    }
    ui.close_node();
    ui.parts.forest.post_record();
}

impl<A: 'static> Ui<A> {
    /// Record `body`, whose rows give a `B`, and have `map` make this `Ui`'s action of each. So a page
    /// with an enum of its own names no other, and the app says once which page it is:
    ///
    /// ```
    /// # use palantir_core::{Key, Ui};
    /// enum Edit { Undo }
    /// enum Action { Canvas(Edit), Close }
    ///
    /// fn record(ui: &mut Ui<Action>) {
    ///     ui.map(Action::Canvas, canvas);
    ///     ui.on_key(Key::Escape, |_| Action::Close);
    /// }
    ///
    /// fn canvas(ui: &mut Ui<Edit>) {
    ///     ui.on_key(Key::Backspace, |_| Edit::Undo);
    /// }
    /// ```
    ///
    /// It takes every row of `body`, those in an overlay too, and adds no node and no id. Maps nest,
    /// the innermost first. A row on a [`Response`](crate::Response) that `body` returns is this
    /// `Ui`'s.
    pub fn map<B: 'static, R>(
        &mut self,
        map: impl ToAction<B, A>,
        body: impl FnOnce(&mut Ui<B>) -> R,
    ) -> R {
        let held = Self::peel_mut(self);
        let outer = held.0.parts.routes.rows.open_map(map);
        let open = OpenMap { held, outer };
        body(Ui::wrap_mut(open.held))
    }
}

/// A map whose body records. It closes as this drops, so by a panic an app catches too, after which a
/// map left open would take the rows around it.
struct OpenMap<'a> {
    held: &'a mut Held,
    /// The map around it.
    outer: Option<MapAt>,
}

impl Drop for OpenMap<'_> {
    fn drop(&mut self) {
        self.held.0.parts.routes.rows.close_map(self.outer);
    }
}

impl<A> Deref for Ui<A> {
    type Target = Recorder;

    #[inline]
    fn deref(&self) -> &Recorder {
        &self.held.0
    }
}

impl<A> DerefMut for Ui<A> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Recorder {
        &mut self.held.0
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::ui;
    use std::convert::Infallible;

    /// The `Ui` of the crate's own scenes and tests, most of which give no action.
    pub type Ui<A = Infallible> = ui::Ui<A>;
}
