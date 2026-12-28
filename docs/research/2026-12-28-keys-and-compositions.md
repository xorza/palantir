# Option chords and a composition's field (2026-12-28)

Checked by an app of two text fields, in a real window; `cargo gate-window` holds both since.

**Option on macOS**, by key events CoreGraphics makes from the active layout, put in the app's own
event queue. With nothing focused each chord fires, on the character given; in a focused field the
same press fires none and types what Option composes.

| Keys | US and ABC | German |
|---|---|---|
| Option+Z, by the letter | Alt+Z, types `Ω` | Alt+Z, types `Ω` |
| Option+Shift+/, by the key | Alt+Shift+?, types `¿` | Alt+Shift+_, types `—` |
| Option+Shift+7 | Alt+Shift+&, types `‡` | Alt+Shift+/, types `\` |
| Option+Shift+E | Alt+Shift+E, types `´` | Alt+Shift+E, types `‰` |

**A composition that loses its field, on Windows 11**, by `SendInput` and Microsoft's Korean input
method: `한` composing in the first field, three times each way, the same each time. The second field
got none of it, and composed its own text next.

| What moves the focus | The text composing |
|---|---|
| A click on the second field | The method commits it to the first field, a frame before the focus moves |
| Tab | The same |
| The app | Discarded, as the host turns the input method off and on between the two |

Without that off and on, the text composing lands in the second field, as `cargo gate-window` then
reports. Without `discard_composition` alone, this method still discards it.

Not checked: Microsoft's Japanese and Chinese methods, which compose nothing without their language
packs.
