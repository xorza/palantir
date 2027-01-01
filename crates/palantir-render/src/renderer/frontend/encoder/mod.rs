//! The encode pass: walk the cascaded scene into paint calls, one plane at a time ([`plane_ctx`]);
//! [`gradient_resolver`] resolves each gradient once per frame.

mod collision_overlay;
mod cull_region;
pub(crate) mod gradient_resolver;
mod plane_ctx;

use crate::renderer::backdrop_captures::{BackdropCaptures, BackdropDamage, BackdropTicket};
use crate::renderer::frontend::encoder::cull_region::CullRegion;
use crate::renderer::frontend::encoder::gradient_resolver::{GradientPass, GradientResolver};
use crate::renderer::frontend::encoder::plane_ctx::{EncodeFrame, PlaneCtx};
use crate::renderer::frontend::paint_sink::PaintSink;
use crate::renderer::frontend::{BuildPlan, FrameScene};
use crate::renderer::repaint_scissors;
use crate::renderer::row_table::RowTable;
use palantir_core::Rect;
use palantir_core::parts::{Damage, Endpoint, Plane, PlaneCascade, PlaneLayout, Tree};

/// The encode pass's retained state: the per-frame gradient memo, and the footprints a partial
/// frame encodes, kept for their capacity.
#[derive(Debug, Default)]
pub struct Encoder {
    gradients: GradientResolver,
    footprints: Vec<Rect>,
}

impl Encoder {
    /// Walks every tree in paint order, emitting logical-px paint commands into `out`.
    /// `Damage::Partial` culls subtrees whose paint rect intersects no damage rect or captured
    /// backdrop footprint; callers skip the call when nothing is damaged. No profiling span:
    /// [`Frontend::build`]'s covers it.
    ///
    /// [`Frontend::build`]: crate::renderer::frontend::Frontend::build
    pub(crate) fn encode(
        &mut self,
        scene: &FrameScene<'_>,
        plan: BuildPlan<'_>,
        out: &mut impl PaintSink,
    ) {
        let BuildPlan {
            render: plan,
            backdrops: tickets,
            rows,
        } = plan;
        // Matches the backend's padded physical scissor; both derive from `AA_PADDING_PX`.
        let damage_cull_margin = repaint_scissors::cull_margin(scene.stamp.display.scale_factor());
        // A backdrop that captures reads everything painted under its footprint before it.
        self.footprints.clear();
        let damage_filter = match &plan.damage {
            Damage::Partial(damage) => {
                self.footprints.extend(
                    scene
                        .backdrops()
                        .zip(tickets)
                        .filter(|(_, ticket)| ticket.is_some_and(BackdropTicket::is_new))
                        .map(|(backdrop, _)| backdrop.footprint),
                );
                Some(CullRegion {
                    damage: &damage.region,
                    footprints: &self.footprints,
                })
            }
            Damage::Full => None,
        };
        let mut gradients = self
            .gradients
            .begin(scene.forest.record_store.gradients.records.as_slice(), rows);
        let frame = EncodeFrame {
            damage_filter,
            damage_cull_margin,
            viewport: scene.stamp.display.logical_rect(),
            now: scene.stamp.time,
        };
        for walk in plane_walks(scene, tickets) {
            let mut ctx = walk.open(frame, &mut gradients);
            for root in &walk.tree.roots {
                ctx.encode_node(root.first_node, out);
            }
        }

        collision_overlay::emit(scene, out);
    }

    /// Walks the widget at `at` and all under it as a whole frame does, with the clips and the
    /// transforms of the widgets around it, and nothing else of the scene.
    pub(crate) fn encode_widget(
        &mut self,
        scene: &FrameScene<'_>,
        at: Endpoint,
        out: &mut impl PaintSink,
    ) {
        // Every backdrop captures, as a fresh window's do: one with no ticket paints as a fill.
        let mut captures = BackdropCaptures::default();
        captures.decide(
            scene.backdrops(),
            scene.stamp.display,
            BackdropDamage::Whole,
        );
        let mut rows = RowTable::default();
        let mut gradients = self.gradients.begin(
            scene.forest.record_store.gradients.records.as_slice(),
            &mut rows,
        );
        let frame = EncodeFrame {
            damage_filter: None,
            damage_cull_margin: 0.0,
            viewport: scene.stamp.display.logical_rect(),
            now: scene.stamp.time,
        };
        plane_walks(scene, captures.tickets())
            .find(|walk| walk.plane == at.plane)
            .expect("a widget of the frame is on a plane that paints")
            .open(frame, &mut gradients)
            .encode_alone(at.node, out);
    }
}

/// One plane of a scene ahead of its walk, with the tickets of its own backdrops.
#[derive(Clone, Copy, Debug)]
struct PlaneWalk<'a> {
    plane: Plane,
    tree: &'a Tree,
    layout: &'a PlaneLayout,
    cascade: &'a PlaneCascade,
    tickets: &'a [Option<BackdropTicket>],
}

/// The planes of `scene` in paint order; `tickets` has one for each of its backdrops.
fn plane_walks<'a>(
    scene: &FrameScene<'a>,
    tickets: &'a [Option<BackdropTicket>],
) -> impl Iterator<Item = PlaneWalk<'a>> {
    debug_assert_eq!(
        scene.backdrops().count(),
        tickets.len(),
        "a ticket for each backdrop"
    );
    let FrameScene {
        forest,
        layout,
        cascade,
        stamp: _,
    } = *scene;
    let mut left = tickets;
    forest.trees.iter_paint_order().map(move |(plane, tree)| {
        let cascade = &cascade.planes[plane];
        let (tickets, rest) = left.split_at(cascade.backdrops.len());
        left = rest;
        PlaneWalk {
            plane,
            tree,
            layout: &layout[plane],
            cascade,
            tickets,
        }
    })
}

impl<'a> PlaneWalk<'a> {
    fn open<'w, 'g>(
        self,
        frame: EncodeFrame<'w>,
        gradients: &'w mut GradientPass<'g>,
    ) -> PlaneCtx<'w, 'g>
    where
        'a: 'w,
    {
        let Self {
            plane: _,
            tree,
            layout,
            cascade,
            tickets,
        } = self;
        PlaneCtx {
            tree,
            layout,
            cascade,
            frame,
            gradients,
            paint_animation_cursor: tree.paint_animations.cursor(),
            tickets,
            next_backdrop: 0,
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::paint_capture::PaintCapture;
    use crate::renderer::backdrop_captures::{BackdropCaptures, BackdropDamage};
    use crate::renderer::frontend::encoder::Encoder;
    use crate::renderer::frontend::paint_sink::PaintSink;
    use crate::renderer::frontend::{BuildPlan, FrameScene};
    use crate::renderer::row_table::RowTable;
    use palantir_core::parts::RenderPlan;
    use palantir_core::suite_internals::heap;

    impl Encoder {
        pub const fn scratch_bytes(&self) -> usize {
            let Self {
                gradients,
                footprints,
            } = self;
            gradients.scratch_bytes() + heap::vec_bytes(footprints)
        }

        /// Encode `scene` under `plan` into a capture, its gradients registered in `rows`, every
        /// backdrop capturing, as a fresh window's do.
        pub fn capture(
            &mut self,
            scene: FrameScene<'_>,
            plan: RenderPlan,
            rows: &mut RowTable,
        ) -> PaintCapture {
            let mut recorded = PaintCapture::default();
            self.encode_capturing(scene, plan, rows, &mut recorded);
            recorded
        }

        /// Encode `scene` under `plan` into `out`, every backdrop capturing.
        pub(crate) fn encode_capturing(
            &mut self,
            scene: FrameScene<'_>,
            plan: RenderPlan,
            rows: &mut RowTable,
            out: &mut impl PaintSink,
        ) {
            let mut ledger = BackdropCaptures::default();
            ledger.decide(
                scene.backdrops(),
                scene.stamp.display,
                BackdropDamage::Whole,
            );
            self.encode(
                &scene,
                BuildPlan {
                    render: plan,
                    backdrops: ledger.tickets(),
                    rows,
                },
                out,
            );
        }
    }
}
