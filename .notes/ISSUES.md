# Open issues

- `cargo bench-once` stops at `atomic/record_pass/gpu/groups/per_item`: the frame composes 1 run
  where `Workload::expected` (src/gpu/bench.rs) says 256. `rounded/per_item` fails alike, and
  `cargo bench-all` stops there too.
- `atomic/text_atlas/gpu/stable_keys/prepare` panics under `cargo bench-once`: "an uncut run's
  glyphs lie inside its bounds" (src/gpu/raster/text_backend/encode/encoder.rs:93), a check in
  debug builds alone, so `cargo bench-all` times the case.
