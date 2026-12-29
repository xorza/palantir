//! [`AheadBuilds`]: who builds the pipelines no frame has drawn through yet.

use crate::device::pipeline_builds::PipelineBuilds;

/// Who builds a format's pipelines ahead of the frames that draw through them. Pixels are the same
/// either way: a frame builds what it draws and nothing has built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AheadBuilds {
    /// The format's first frame, which waits for what most apps draw. For a host with no worker: a
    /// test or a bench then meets no build in the frames it reads.
    UpFront,
    /// The host's worker, once the format's first frame is out
    /// ([`WgpuBackend::build_ahead`](crate::parts::WgpuBackend::build_ahead)), so a first window
    /// waits only for what it draws.
    OnWorker,
}

impl AheadBuilds {
    /// These on a device of `builds`. One that builds in turn has one context, which a build on the
    /// worker would hold from a frame.
    pub(crate) const fn on(self, builds: PipelineBuilds) -> Self {
        match builds {
            PipelineBuilds::SideBySide => self,
            PipelineBuilds::InTurn => Self::UpFront,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::device::ahead_builds::AheadBuilds;
    use crate::device::pipeline_builds::PipelineBuilds;

    #[test]
    fn a_device_that_builds_in_turn_builds_up_front() {
        use AheadBuilds::{OnWorker, UpFront};
        for (asked, builds, ahead) in [
            (OnWorker, PipelineBuilds::SideBySide, OnWorker),
            (OnWorker, PipelineBuilds::InTurn, UpFront),
            (UpFront, PipelineBuilds::SideBySide, UpFront),
            (UpFront, PipelineBuilds::InTurn, UpFront),
        ] {
            assert_eq!(asked.on(builds), ahead, "{asked:?} on {builds:?}");
        }
    }
}
