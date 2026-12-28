//! [`Ui`], the handle an app authors a frame through, over the [`Recorder`] that holds the retained
//! state the frame reads and writes. `window_frames` holds it and runs the frame.

pub(crate) mod added_shape;
pub(crate) mod app;
pub(crate) mod assets;
#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod commands;
pub(crate) mod edit;
pub(crate) mod edit_end;
pub(crate) mod frame;
mod frame_asks;
pub(crate) mod frame_cause;
pub(crate) mod frame_report;
mod frame_stats_readout;
pub(crate) mod handler;
pub(crate) mod host_facts;
pub(crate) mod inspected_widget;
pub(crate) mod layer_scope;
pub(crate) mod layout_reads;
pub(crate) mod loop_policy;
pub(crate) mod overlay_close;
mod overlay_stack;
pub(crate) mod record_pass;
pub(crate) mod recorder;
pub(crate) mod resolved_preferences;
pub(crate) mod resources;
pub(crate) mod routes;
pub(crate) mod row_maps;
pub(crate) mod shown_frame;
pub(crate) mod to_action;
pub(crate) mod ui_preferences;
pub(crate) mod widget_input;
pub(crate) mod window;
pub(crate) mod window_frames;
pub(crate) mod window_settings;

use std::ops::{Deref, DerefMut};

use crate::common::tracy;
use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::node::Node;
use crate::ui::app::App;
use crate::ui::frame::Frame;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recorder;
use crate::ui::row_maps::RowMaps;
use crate::ui::window::Window;

/// A record in progress whose rows give an `A`, the app's [action](crate::App::Action). An app names
/// the type once, in an alias:
///
/// ```
/// enum Action { Save }
/// type Ui = palantir::Ui<Action>;
/// ```
///
/// Derefs to the [`Recorder`], so what records a widget takes that, and compiles once for every app;
/// only what runs a caller's body keeps the action. As GPUI's `Context<'a, T>` derefs to its `App`
/// ([`context.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/app/context.rs)).
#[derive(Debug)]
pub struct Ui<A> {
    recorder: Recorder,
    maps: RowMaps<A>,
}

impl<A> Ui<A> {
    fn new(window: Window) -> Self {
        Self {
            recorder: Recorder::new(window),
            maps: RowMaps::default(),
        }
    }
}

impl<A: 'static> Ui<A> {
    /// One pass of `app`'s record: open it, run it under the viewport's node, and seal the tree.
    fn record_pass<T: App<Action = A>>(&mut self, app: &T, pass: RecordPass) {
        tracy::zone!("Ui::record_pass");
        self.maps.clear();
        self.recorder.open_pass(pass);
        // Synthetic viewport root for Layer::Main; else the first user node becomes the root and
        // layout forces its rect to the surface, overriding its `Sizing` / `Sense`.
        let viewport_id = self.resolve_ident(IdRecipe::Verbatim(WidgetId::VIEWPORT));
        self.open_node(viewport_id, &Node::viewport(), None);
        {
            tracy::zone!("App::record");
            app.record(Frame::new(self));
        }
        if self.recorder.window.settings().debug_overlay.frame_stats {
            frame_stats_readout::record(self);
        }
        self.close_node();
        self.recorder.forest.post_record();
    }
}

impl<A> Deref for Ui<A> {
    type Target = Recorder;

    #[inline]
    fn deref(&self) -> &Recorder {
        &self.recorder
    }
}

impl<A> DerefMut for Ui<A> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Recorder {
        &mut self.recorder
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::ui;
    use std::convert::Infallible;

    /// The `Ui` of the crate's own scenes and tests, most of which give no action.
    pub type Ui<A = Infallible> = ui::Ui<A>;
}

#[cfg(test)]
mod tests;
