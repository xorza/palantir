//! The checks a widget runs where its caller hands it a box: recorded in a closure, the box would
//! panic at a line of this crate.

use palantir_core::{Chrome, Material};

/// Panics at the caller unless `chrome` holds the kinds [`Chrome`] lists.
#[track_caller]
pub(crate) fn chrome(chrome: &Chrome) {
    if let Err(error) = chrome.validate() {
        panic!("{error}");
    }
}

/// Panics at the caller unless `material` holds the kinds its fields list.
#[track_caller]
pub(crate) fn material(material: &Material) {
    if let Err(error) = material.validate() {
        panic!("{error}");
    }
}
