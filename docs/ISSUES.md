# Open issues

- `first-light`: the split handle of Develop takes the arrows, Home and End from what is around it, and answers only Left
  and Right, so Home and End do nothing while it has the focus (`examples/first-light/src/develop.rs`, `knob`).
- `ComboBox`: a style whose `arrow_width` is no length panics at a line of palantir's, not at the app's `show`
  (`crates/palantir-widgets/src/widgets/combo_box/mod.rs`, the arrow's `add_shape`).
