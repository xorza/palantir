# Open issues

- **With no driver cache, the first window waits about 14 s on a single-board computer** for the 20
  pipelines `FormatPipelines::new` builds
  (`crates/palantir-render/src/gpu/pipeline/format_pipelines.rs`). Each half of the general shadow
  takes 9 to 10 s there, the box of one color 2.2, the tables' shadows 2.8; the same shaders take
  under 0.15 s each on an Apple laptop. From the driver's cache all 20 take 18 ms
  (`docs/research/2026-12-29-pipeline-builds.md`).
