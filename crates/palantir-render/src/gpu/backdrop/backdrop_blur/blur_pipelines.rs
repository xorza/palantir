//! [`BlurPipelines`]: the pipeline of each of the blur's passes.

use crate::device::gpu::Gpu;
use crate::gpu::backdrop::backdrop_blur::{BackdropBlur, LEVEL_FORMAT, ResidualLoop};
use crate::gpu::resource::build_cell::BuildCell;
use crate::gpu::resource::pipeline_recipe::PipelineRecipe;
use crate::gpu::resource::texture_binding::Filtering;
use palantir_core::parts::Worker;

/// A pass of the blur, by how it reads its source: filtering for the levels and captures whose
/// format filters, loading for one that does not (`Rgba32Float` without `FLOAT32_FILTERABLE`).
#[derive(Clone, Copy, Debug)]
pub(super) enum BlurPass {
    Tent(Filtering),
    Horizontal(Filtering),
    /// Reads the scratch, which filters.
    Vertical,
}

impl BlurPass {
    /// Every pass in [`Self::idx`] order.
    const ALL: [Self; 5] = [
        Self::Tent(Filtering::Filtered),
        Self::Tent(Filtering::Loaded),
        Self::Horizontal(Filtering::Filtered),
        Self::Horizontal(Filtering::Loaded),
        Self::Vertical,
    ];

    const fn idx(self) -> usize {
        match self {
            Self::Tent(filtering) => filtering as usize,
            Self::Horizontal(filtering) => 2 + filtering as usize,
            Self::Vertical => 4,
        }
    }
}

#[derive(Debug)]
pub(crate) struct BlurPipelines {
    /// Each pass's pipeline, at its [`BlurPass::idx`].
    cells: [BuildCell<wgpu::RenderPipeline>; BlurPass::ALL.len()],
    shader: BuildCell<wgpu::ShaderModule>,
    filtered: wgpu::PipelineLayout,
    loaded: wgpu::PipelineLayout,
    residual: ResidualLoop,
}

impl BlurPipelines {
    /// The passes over the layouts of a filtered and of a loaded source, none built.
    pub(super) fn new(
        filtered: wgpu::PipelineLayout,
        loaded: wgpu::PipelineLayout,
        residual: ResidualLoop,
    ) -> Self {
        Self {
            cells: Default::default(),
            shader: BuildCell::default(),
            filtered,
            loaded,
            residual,
        }
    }

    /// Builds every pass not built yet.
    pub(crate) fn ensure(&self, gpu: &Gpu) {
        let missing: Vec<BlurPass> = BlurPass::ALL
            .into_iter()
            .filter(|pass| self.cells[pass.idx()].get().is_none())
            .collect();
        if missing.is_empty() {
            return;
        }
        gpu.pipeline_builds().run(&missing, |&pass| {
            self.cells[pass.idx()].get_or_build(|| self.build(pass).run(gpu));
        });
    }

    /// Queues on `worker` every pass not built yet.
    pub(crate) fn build_ahead(&self, gpu: &Gpu, worker: &Worker) {
        for pass in BlurPass::ALL {
            let cell = &self.cells[pass.idx()];
            if cell.get().is_none() {
                let build = self.build(pass);
                let gpu = gpu.clone();
                cell.build_ahead(worker, move || build.run(&gpu));
            }
        }
    }

    /// The pipeline of `pass`, which [`Self::ensure`] built.
    pub(super) fn get(&self, pass: BlurPass) -> &wgpu::RenderPipeline {
        self.cells[pass.idx()]
            .get()
            .expect("a frame that blurs builds the passes")
    }

    fn build(&self, pass: BlurPass) -> BlurBuild {
        let layout = match pass {
            BlurPass::Tent(Filtering::Loaded) | BlurPass::Horizontal(Filtering::Loaded) => {
                &self.loaded
            }
            BlurPass::Tent(Filtering::Filtered)
            | BlurPass::Horizontal(Filtering::Filtered)
            | BlurPass::Vertical => &self.filtered,
        };
        BlurBuild {
            pass,
            shader: self.shader.handle(),
            layout: layout.clone(),
            residual: self.residual,
        }
    }
}

/// One pass's pipeline to build, with all it is built from, so any thread can.
#[derive(Debug)]
struct BlurBuild {
    pass: BlurPass,
    /// The passes' one module, compiled by whichever build comes first.
    shader: BuildCell<wgpu::ShaderModule>,
    layout: wgpu::PipelineLayout,
    residual: ResidualLoop,
}

impl BlurBuild {
    fn run(&self, gpu: &Gpu) -> wgpu::RenderPipeline {
        let shader = self
            .shader
            .get_or_build(|| BackdropBlur::SHADER.module(gpu));
        let (label, fragment_entry) = match self.pass {
            BlurPass::Tent(Filtering::Filtered) => ("palantir.backdrop.blur.tent", "fs_tent"),
            BlurPass::Tent(Filtering::Loaded) => ("palantir.backdrop.blur.tent", "fs_tent_loads"),
            BlurPass::Horizontal(_) => ("palantir.backdrop.blur.horizontal", "fs_horizontal"),
            BlurPass::Vertical => ("palantir.backdrop.blur.vertical", "fs_vertical"),
        };
        let constants = match self.pass {
            BlurPass::Tent(_) => Vec::new(),
            BlurPass::Horizontal(_) | BlurPass::Vertical => {
                let one = self.residual == ResidualLoop::One;
                vec![("ONE_LOOP", f64::from(u8::from(one)))]
            }
        };
        PipelineRecipe {
            fragment_entry,
            constants,
            blend: None,
            ..PipelineRecipe::color(label, shader, &self.layout, LEVEL_FORMAT)
        }
        .build(gpu)
        .pipeline
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::gpu::backdrop::backdrop_blur::blur_pipelines::BlurPipelines;

    impl BlurPipelines {
        /// The passes built.
        pub(crate) fn built(&self) -> usize {
            self.cells
                .iter()
                .filter(|cell| cell.get().is_some())
                .count()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::backdrop::backdrop_blur::blur_pipelines::BlurPass;

    #[test]
    fn each_pass_sits_at_its_index() {
        assert_eq!(BlurPass::ALL.map(BlurPass::idx), [0, 1, 2, 3, 4]);
    }
}
