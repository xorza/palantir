//! The passes one frame records, in order, planned before any is: the backend runs the plan.

use crate::gpu::frame::main_segment::MainSegment;
use crate::gpu::frame::schedule::{ColorLoad, RunSpan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PassStep {
    /// Dim what a partial frame keeps, in a pass of its own over the color target.
    Dim,
    Main {
        segment: MainSegment,
        runs: RunSpan,
        load: ColorLoad,
    },
    Break {
        at: usize,
    },
    CanvasOut,
    BackbufferOut,
    /// Outline the damage on the target after the backbuffer reached it, so it never lands in the
    /// backbuffer.
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetKind {
    Direct,
    Backbuffer,
    /// A partial frame's damage into a damage canvas
    /// ([`DamageCanvas`](crate::gpu::surface::damage_canvas::DamageCanvas)), from a clear, then
    /// into the backbuffer, then onto the target.
    Canvas,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameShape {
    pub(crate) target: TargetKind,
    pub(crate) partial: bool,
    pub(crate) dims_undamaged: bool,
    pub(crate) outlines_damage: bool,
}

#[derive(Debug, Default)]
pub(crate) struct FramePasses {
    steps: Vec<PassStep>,
}

impl FramePasses {
    /// Plan the passes of a frame of `shape` whose main pass breaks at `barriers`, in paint order.
    pub(crate) fn plan(&mut self, shape: FrameShape, barriers: impl IntoIterator<Item = u32>) {
        self.steps.clear();
        let canvas = shape.target == TargetKind::Canvas;
        if canvas {
            debug_assert!(
                shape.partial,
                "a damage canvas holds a partial frame's damage"
            );
            debug_assert!(
                !shape.dims_undamaged,
                "a damage canvas keeps no pixel to dim"
            );
        }
        if shape.dims_undamaged {
            debug_assert!(shape.partial, "only a partial frame keeps pixels to dim");
            self.steps.push(PassStep::Dim);
        }
        let mut from = 0;
        let mut broken = false;
        for (at, barrier) in barriers.into_iter().enumerate() {
            let segment = if broken {
                MainSegment::Inner
            } else {
                MainSegment::First
            };
            self.push_main(shape, segment, from, Some(barrier));
            self.steps.push(PassStep::Break { at });
            from = barrier;
            broken = true;
        }
        let segment = if broken {
            MainSegment::Last
        } else {
            MainSegment::Whole
        };
        self.push_main(shape, segment, from, None);
        if canvas {
            debug_assert!(!broken, "a damage canvas holds no backdrop's capture");
            self.steps.push(PassStep::CanvasOut);
        }
        if shape.target != TargetKind::Direct {
            self.steps.push(PassStep::BackbufferOut);
        }
        if shape.outlines_damage {
            self.steps.push(PassStep::Overlay);
        }
    }

    fn push_main(
        &mut self,
        shape: FrameShape,
        segment: MainSegment,
        from: u32,
        barrier: Option<u32>,
    ) {
        let load = if segment.opens() && (!shape.partial || shape.target == TargetKind::Canvas) {
            ColorLoad::Clear
        } else {
            ColorLoad::Load
        };
        self.steps.push(PassStep::Main {
            segment,
            runs: RunSpan { from, barrier },
            load,
        });
    }

    pub(crate) fn steps(&self) -> &[PassStep] {
        &self.steps
    }

    /// Whether a pass writes the target through a view the frame makes: a direct main or dim pass,
    /// the outline. The backbuffer makes its own where it draws onto the target.
    pub(crate) fn writes_target(&self, target: TargetKind) -> bool {
        self.steps.iter().any(|step| match step {
            PassStep::Main { .. } | PassStep::Dim => target == TargetKind::Direct,
            PassStep::Overlay => true,
            PassStep::Break { .. } | PassStep::CanvasOut | PassStep::BackbufferOut => false,
        })
    }
}

#[cfg(test)]
mod tests;
