# Upload staging after a burst (2026-12-24)

How far `UploadStaging`'s belt is from "Scratch decays" of `src/gpu/AGENTS.md`.

- **The belt keeps every 1 MiB chunk**, so a frame of many small uploads, as a first frame full of new
  glyphs, holds its chunks for the window's life.
- **`StagingBelt::discard_free_chunks` does not shrink it.** In wgpu 31.0.1 it frees only where the
  belt grew since the last call: of 32 chunks a burst made it freed none over five calls, each after
  120 frames of one chunk.
