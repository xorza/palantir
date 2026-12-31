//! What a menu bar's band and titles wear.

use crate::widgets::button::button_theme::ButtonTheme;
use palantir_core::{Chrome, Metrics, Palette, Spacing};

/// Visuals for `MenuBar`: its band, and its titles, a button each, picked by whether
/// its menu is open, as [`Selection::Selected`](palantir_core::widget::Selection::Selected). A title rests
/// flat in the muted ink and fills and takes the full ink under the pointer, from
/// [`ButtonTheme::subtle`]; the title whose menu is open rests lit as a hovered one, as macOS,
/// Windows and GNOME light it. The menus wear [`WidgetsTheme::menu`](crate::WidgetsTheme::menu).
/// Refused: a pick enum and a slot of its own, which re-declared a button with a selected pack.
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct MenuBarTheme {
    /// A title, its `unselected` pack while its menu is closed and its `selected` pack while it is
    /// open, with its padding and transition.
    pub title: ButtonTheme,
    /// The band behind the titles; the palette's `surround` by default, as a tab strip's.
    pub bar: Chrome,
    /// Inset between the band's edges and the titles; its sides match a tab strip's.
    #[serde(deserialize_with = "palantir_core::widget::file::padding")]
    pub bar_padding: Spacing,
    /// Gutter between two titles.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
}

impl MenuBarTheme {
    /// [`ButtonTheme::subtle`]'s flat titles in the muted ink at rest, the open one wearing the
    /// hovered look in every state, an `xs` gutter apart so two lit fills never touch.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let mut title = ButtonTheme::subtle(p, m);
        title.unselected.normal.text = title.unselected.normal.text.with_color(p.text_muted);
        let open = title.unselected.hovered.clone();
        for look in title.selected.each_mut() {
            look.clone_from(&open);
        }
        Self {
            title,
            bar: Chrome::new(p.surround),
            bar_padding: Spacing::xy(m.space.sm, m.space.xs),
            gap: m.space.xs,
        }
    }
}
