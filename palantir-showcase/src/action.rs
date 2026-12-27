//! What a row of the tour gives, and the [`Ui`] that names it.

use std::convert::Infallible;

/// Nothing: no page has a row yet.
pub(crate) type Action = Infallible;

pub(crate) type Ui = palantir::Ui<Action>;
