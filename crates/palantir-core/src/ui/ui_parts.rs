//! [`UiParts`]: what a `Ui` holds, for palantir's own crates.

use std::marker::PhantomData;

use crate::common::tracy;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::node::Node;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::frame::Frame;
use crate::ui::frame_stats_readout;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recorder;
use crate::ui::recorder_parts::RecorderParts;
use crate::ui::routing::row_store::RowStore;
use crate::ui::window::Window;
use crate::ui::window::window_parts::WindowParts;

/// What a [`Ui`] holds: the insides that only palantir's crates reach.
#[derive(Debug)]
pub struct UiParts {
    pub recorder: Recorder,
    /// Of the running record; empty between two.
    pub rows: RowStore,
}

/// The parts as a [`Ui`] wraps them. Crate-private, so that no app reaches them, or a `Ui` of another
/// action, through the `Ui`'s [`TransparentWrapper`](bytemuck::TransparentWrapper).
#[derive(Debug)]
pub(crate) struct Held(pub(crate) UiParts);

impl UiParts {
    pub fn open<A>(window: Window) -> Ui<A> {
        let parts = Self {
            recorder: RecorderParts::open(window),
            rows: RowStore::default(),
        };
        Ui {
            held: Held(parts),
            action: PhantomData,
        }
    }

    #[inline]
    pub const fn of<A>(ui: &Ui<A>) -> &Self {
        &ui.held.0
    }

    #[inline]
    pub const fn of_mut<A>(ui: &mut Ui<A>) -> &mut Self {
        &mut ui.held.0
    }

    /// Open the record of `frame` under the settings its window holds, for an app with none of its
    /// own.
    pub const fn of_frame<A>(Frame(ui): Frame<'_, A>) -> &mut Ui<A> {
        ui
    }

    /// One pass of `app`'s record in `ui`: open it, run it under the viewport's node, and seal the
    /// tree.
    pub fn record_pass<T: App>(ui: &mut Ui<T::Action>, app: &T, pass: RecordPass) {
        tracy::zone!("UiParts::record_pass");
        ui.held.0.rows.clear();
        ui.held.0.recorder.parts.open_pass(pass);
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
        ui.held.0.recorder.parts.forest.post_record();
    }
}
