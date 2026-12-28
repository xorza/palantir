//! The per-frame memo from a recorded gradient to its table row.

use crate::renderer::frontend::payload::brush_source::BrushSource;
use crate::renderer::frontend::payload::resolved_gradient::ResolvedGradient;
use crate::renderer::row_table::RowTable;
use crate::renderer::row_table::lut_row::LutRow;
use palantir_core::ColorRamp;
use palantir_core::parts::{GradientId, LoweredBrush, RecordedGradient};

/// Resolves each recorded gradient to its table row at most once per frame.
#[derive(Debug, Default)]
pub struct GradientResolver {
    /// Each recorded gradient's row, once this frame resolved it; its axis and kind stay in the
    /// record.
    resolved: Vec<Option<LutRow>>,
}

impl GradientResolver {
    /// Opens the frame's pass over `gradients`, registering them in `rows` and forgetting last
    /// frame's rows (another window may have evicted them).
    pub fn begin<'a>(
        &'a mut self,
        gradients: &'a [RecordedGradient],
        rows: &'a mut RowTable,
    ) -> GradientPass<'a> {
        self.resolved.clear();
        self.resolved.resize(gradients.len(), None);
        GradientPass {
            gradients,
            rows,
            resolved: &mut self.resolved,
        }
    }
}

/// One frame's pass over the recorded gradients, memoizing each resolved row.
#[derive(Debug)]
pub struct GradientPass<'a> {
    gradients: &'a [RecordedGradient],
    rows: &'a mut RowTable,
    resolved: &'a mut Vec<Option<LutRow>>,
}

impl GradientPass<'_> {
    pub fn source(&mut self, brush: LoweredBrush) -> BrushSource {
        match brush {
            LoweredBrush::Solid(color) => BrushSource::Solid(color),
            LoweredBrush::Gradient { id, .. } => BrushSource::Gradient(self.resolve(id)),
        }
    }

    pub(super) const fn ramp(&self, id: GradientId) -> &ColorRamp {
        &self.gradients[id.0 as usize].ramp
    }

    pub(super) fn resolve(&mut self, id: GradientId) -> ResolvedGradient {
        let idx = id.0 as usize;
        let gradient = &self.gradients[idx];
        let lut_row = *self.resolved[idx].get_or_insert_with(|| self.rows.register(&gradient.ramp));
        ResolvedGradient {
            axis: gradient.axis,
            lut_row,
            kind: gradient.kind,
        }
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::renderer::frontend::encoder::gradient_resolver::{GradientPass, GradientResolver};
    use palantir_core::parts::GradientId;
    use palantir_core::suite_internals::heap;

    impl GradientResolver {
        pub const fn scratch_bytes(&self) -> usize {
            let Self { resolved } = self;
            heap::vec_bytes(resolved)
        }
    }

    impl GradientPass<'_> {
        pub fn is_resolved(&self, id: GradientId) -> bool {
            self.resolved[id.0 as usize].is_some()
        }

        /// The table's `register` calls so far, which a memoized repeat leaves alone.
        pub const fn registrations(&self) -> u32 {
            self.rows.registrations()
        }
    }
}
