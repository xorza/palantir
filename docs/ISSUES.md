# Open issues

## Decide

- **Should a text field record again on every change of its size, or only where the size changes what
  it shows?** `TextEdit` tracks its size in each record, so each frame that changes it runs a second
  record pass. On the bench page that is 55 to 76 µs for `integration/frame/cpu/resizing` on an Apple
  laptop, one build before against after (2026-12-28), and a window or splitter drag pays it for any
  field that fills its width.
  - **Only where it matters (my pick):** track the size when the text wraps, is not aligned to the
    start, scrolls, or holds the focus. Cost: the field states which of its states read the width, and
    a missed one shows a frame late.
  - **Always, as now:** the cost is written down in `crates/palantir-core/src/ui/AGENTS.md`, "A stale
    read of the last layout asks for a relayout, in one place". Cost: the second pass.
