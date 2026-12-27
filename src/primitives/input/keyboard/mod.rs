//! Keyboard event vocabulary sized for `TextEdit`: a small [`Key`](crate::Key) enum, [`Modifiers`](crate::Modifiers), the [`KeyText`](crate::KeyText) a press produced, and a [`KeyPress`](crate::KeyPress) pairing them, all `Copy` so `InputEvent` is too.
//!
//! Consumers: `TextEdit`, and the rows of a [`Shortcut`](crate::Shortcut) or a key.

pub(crate) mod key;
pub(crate) mod key_press;
pub(crate) mod key_text;
pub(crate) mod modifiers;
