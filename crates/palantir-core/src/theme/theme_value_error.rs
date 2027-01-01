//! [`ThemeValueError`]: the value of a theme that breaks its kind, a [`BrokenValue`].

use std::error;
use std::fmt;

use crate::primitives::paint::error::PaintError;
use crate::primitives::value_check::BrokenNumber;

/// What is wrong with a value of a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrokenValue {
    /// A number, or one of a size, a spacing or the like.
    Number(BrokenNumber),
    /// A color, or a part of a chrome or a material.
    Paint(PaintError),
}

/// The first value of a style or a theme that breaks its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeValueError {
    /// The field that holds it, the innermost of a nested style; `None` for a style of no such
    /// fields, as a [`TextStyle`](crate::TextStyle).
    pub field: Option<&'static str>,
    /// What is wrong with it.
    pub broken: BrokenValue,
}

impl ThemeValueError {
    /// This error in the field `name`, unless a field inside it is named already.
    #[must_use]
    pub const fn in_field(mut self, name: &'static str) -> Self {
        if self.field.is_none() {
            self.field = Some(name);
        }
        self
    }
}

impl From<BrokenNumber> for ThemeValueError {
    fn from(broken: BrokenNumber) -> Self {
        Self {
            field: None,
            broken: BrokenValue::Number(broken),
        }
    }
}

impl From<PaintError> for ThemeValueError {
    fn from(error: PaintError) -> Self {
        Self {
            field: None,
            broken: BrokenValue::Paint(error),
        }
    }
}

impl fmt::Display for ThemeValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(field) = self.field {
            write!(f, "`{field}`: ")?;
        }
        match self.broken {
            BrokenValue::Number(broken) => broken.fmt(f),
            BrokenValue::Paint(error) => error.fmt(f),
        }
    }
}

impl error::Error for ThemeValueError {}

#[cfg(test)]
mod tests {
    use crate::primitives::value_check::BrokenNumber;
    use crate::theme::theme_value_error::ThemeValueError;

    /// The field named is the one that holds the value, not the style's around it.
    #[test]
    fn an_error_names_the_innermost_field() {
        let error = ThemeValueError::from(BrokenNumber::Length);
        let rule = "a length must be finite, not negative, and at most 8192";
        assert_eq!(error.to_string(), rule);
        let named = error.in_field("gap").in_field("tooltip");
        assert_eq!(named.field, Some("gap"));
        assert_eq!(named.to_string(), format!("`gap`: {rule}"));
    }
}
