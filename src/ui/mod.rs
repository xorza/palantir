//! [`Ui`], the handle an app authors a frame through, over the [`Recorder`] that holds the retained
//! state the frame reads and writes. `window_frames` holds it and runs the frame.

pub(crate) mod added_shape;
pub(crate) mod app;
pub(crate) mod assets;
#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod edit_end;
pub(crate) mod frame;
pub(crate) mod frame_cause;
pub(crate) mod frame_report;
pub(crate) mod frame_runtime;
mod frame_stats_readout;
mod host_seam;
pub(crate) mod inspected_widget;
pub(crate) mod layer_scope;
pub(crate) mod layout_reads;
pub(crate) mod loop_policy;
mod overlay_stack;
pub(crate) mod record_pass;
pub(crate) mod recorder;
pub(crate) mod resolved_preferences;
pub(crate) mod resources;
pub(crate) mod ui_preferences;
pub(crate) mod window;
pub(crate) mod window_frames;
pub(crate) mod window_settings;

use crate::ui::recorder::Recorder;
use crate::ui::resources::UiResources;
use crate::window::window_token::WindowToken;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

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
    actions: PhantomData<fn() -> A>,
}

impl<A> Ui<A> {
    fn new(token: WindowToken, resources: UiResources) -> Self {
        Self {
            recorder: Recorder::new(token, resources),
            actions: PhantomData,
        }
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

    /// The `Ui` of the crate's own scenes and tests, which give no action.
    pub type Ui = ui::Ui<Infallible>;
}

#[cfg(test)]
mod tests;
