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
pub(crate) mod ui_parts;
pub(crate) mod ui_preferences;
pub(crate) mod value_event;
pub(crate) mod window;
pub(crate) mod window_settings;

use std::ops::{Deref, DerefMut};

use crate::ui::recorder::Recorder;
use crate::ui::ui_parts::UiParts;

/// A record in progress whose rows give an `A`, the app's [action](crate::App::Action). An app names
/// the type once, in an alias:
///
/// ```
/// enum Action { Save }
/// type Ui = palantir_core::Ui<Action>;
/// ```
///
/// Derefs to the [`Recorder`], so what records a widget takes that, and compiles once for every app;
/// only what runs a caller's body keeps the action. As GPUI's `Context<'a, T>` derefs to its `App`
/// ([`context.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/app/context.rs)).
#[derive(Debug)]
pub struct Ui<A> {
    pub(crate) parts: UiParts<A>,
}

impl<A> Deref for Ui<A> {
    type Target = Recorder;

    #[inline]
    fn deref(&self) -> &Recorder {
        &self.parts.recorder
    }
}

impl<A> DerefMut for Ui<A> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Recorder {
        &mut self.parts.recorder
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::ui;
    use std::convert::Infallible;

    /// The `Ui` of the crate's own scenes and tests, most of which give no action.
    pub type Ui<A = Infallible> = ui::Ui<A>;
}
