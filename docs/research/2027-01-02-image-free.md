# Freeing a large image's pixels (2027-01-02)

What the drop of a touched pixel buffer costs, behind `crates/palantir-render/src/gpu/AGENTS.md`'s
*A streamed image's pixels are freed on the frame its stream ends*.

| buffer | Windows desktop | Linux laptop | macOS laptop |
| --- | --- | --- | --- |
| 288 MB, measured 2026-12-25 | 13 to 18 ms | 7 to 14 ms | under 0.01 ms |
| 244 MB, a 61 MP image | 11 to 15 ms | 6 to 12 ms | 0.001 ms |
| 96 MB, a 24 MP image | 4 to 6 ms | 2 to 5 ms | 0.001 ms |

- The Windows and Linux figures of the two images are scaled by size from the measured buffer; the
  macOS ones were measured on 2027-01-02, apart from any app.
- macOS keeps a large block it is given back, so the call returns at once.
- No run timed it in an app's frame, nor the release of the texture.
