# Open issues

- A single-line `TextEdit` splices an input method's preedit into the run it shows as it came
  (`widgets/text_edit/composition.rs`, `Composition::splice`), so a preedit that holds a line break is
  drawn on two lines until it commits.
