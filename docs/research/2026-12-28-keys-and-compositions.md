# Option chords and a composition's field (2026-12-28)

Facts behind two rules of `crates/palantir-core/src/input/AGENTS.md` and
`crates/palantir-host/src/host/AGENTS.md`: a key under Option is the layout's own, and the input
method moves with the focus. Checked by an app of two text fields, in a real window; `cargo
gate-window` holds both since.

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
| The app | Discarded, by `discard_composition` |

Without that call, the text composing lands in the second field, as `cargo gate-window` then reports.

**Off and on between two fields, on a busy machine.** While the host turned the input method off and
on there, 5 of 14 runs typed one key as its Latin letter, with the method on, open and in Hangul mode
by every reading, and the next key composed.

**A key right behind the move**, by `SendInput` with no wait between: while the host moved the input
method at the frame after the click, 5 of 5 runs lost the key. The method composed it for the field
left, and that frame's turning it off and on threw it away. With no field focused before, the method
was still off and the key came as `r`. With the frame run as the click arrives, the key composes in
the field clicked, for a click and for Tab.

Not checked: Microsoft's Japanese and Chinese methods, which compose nothing without their language
packs.
