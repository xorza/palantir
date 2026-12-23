# Open issues

- **A narrow wrap in text of mixed directions can lose a character.** cosmic-text 0.19 lays out a
  row that has a width and no glyphs, and the character is on no other row, so it is not drawn:
  `"  w\u{5e9}\u{a0}\t   \u{5dc}\u{5d0}\t"` in Inter at 16 px and a wrap of 13 px loses the `\u{5dc}`.
- **A `\n` right before a `\r\n` splits the pair.** The shaper reads `\n\r` as one line ending, so in
  `"a\n\r\n"` a hit on the second line answers byte 3, between the `\r` and the `\n`.
