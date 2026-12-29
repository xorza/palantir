//! [`FontScope`] — which faces a shaper's font database starts with.

use crate::text::cosmic;
use crate::text::font_family::FontFamily;
use cosmic_text::{FontSystem, fontdb};
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// Bundled faces: Inter and JetBrains Mono, each upright and italic variable-weight (`wght`); all
/// OFL 1.1.
const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/Inter-VariableFont_opsz,wght.ttf"),
    include_bytes!("../../assets/fonts/Inter-Italic-VariableFont_opsz,wght.ttf"),
    include_bytes!("../../assets/fonts/JetBrainsMono[wght].ttf"),
    include_bytes!("../../assets/fonts/JetBrainsMono-Italic[wght].ttf"),
];

/// The locale [`FontScope::Bundled`] shapes in; fixed so widths are identical on every host, as
/// the locale steers script fallback.
const BUNDLED_LOCALE: &str = "en-US";

/// Whether a shaper sees the machine's installed fonts. The scan is the one startup cost that
/// scales with the user's fonts (14.8 ms for 774 faces; fontdb reports ~860 ms cold), so each host
/// decides who pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontScope {
    /// The four bundled faces only: deterministic metrics, ~6 µs to build. Used by
    /// [`TextShaper::new`](crate::TextShaper::new).
    Bundled,
    /// Bundled faces plus every installed font as glyph fallback, so metrics of a glyph the
    /// bundled faces lack differ across machines. The default of
    /// `WinitHostBuilder`.
    System,
}

impl FontScope {
    /// Builds the font database this scope names, then warms the match keys for the bundled
    /// families: cosmic builds a `FontMatchKey` per face on first use, O(faces), which this moves
    /// to startup (or to the worker of a `FontScan`).
    pub(crate) fn build(self) -> FontSystem {
        let sources = BUNDLED
            .into_iter()
            .map(|bytes| fontdb::Source::Binary(Arc::new(bytes)));
        let mut font_system = match self {
            Self::System => {
                let mut font_system = FontSystem::new_with_fonts(sources);
                hide_installed_bundled(font_system.db_mut());
                share_files(font_system.db_mut());
                font_system
            }
            Self::Bundled => {
                let mut db = fontdb::Database::new();
                for source in sources {
                    db.load_font_source(source);
                }
                // Generic families resolve to what is loaded, not to platform names it did not.
                db.set_sans_serif_family(FontFamily::SANS.name());
                db.set_serif_family(FontFamily::SANS.name());
                db.set_monospace_family(FontFamily::MONO.name());
                FontSystem::new_with_locale_and_db(BUNDLED_LOCALE.to_owned(), db)
            }
        };
        // The bundled pair: what a stock theme names and every faceless family resolves to.
        cosmic::warm_matches(&mut font_system, &[FontFamily::SANS, FontFamily::MONO]);
        font_system
    }
}

/// Removes each installed face that answers to a bundled family, so a bundled family reaches the
/// bundled files on every machine, as an `@font-face` family hides the installed font of its name
/// ([CSS Fonts](https://www.w3.org/TR/css-fonts-3/)). `fontdb` answers with the first best match
/// in load order, the system's first, so an installed Inter of another version would win.
/// Refused: loading the bundled faces first, as an installed static Bold still matches weight 700
/// better. Cost: an install cannot replace the UI font.
fn hide_installed_bundled(db: &mut fontdb::Database) {
    let installed: Vec<fontdb::ID> = db
        .faces()
        .filter(|face| {
            !matches!(face.source, fontdb::Source::Binary(_))
                && face.families.iter().any(|(name, _)| {
                    name == FontFamily::SANS.name() || name == FontFamily::MONO.name()
                })
        })
        .map(|face| face.id)
        .collect();
    for id in installed {
        db.remove_face(id);
    }
}

/// Maps each font file `db` names once, for the process: a face left as its path opens the file at
/// every read of it, and cosmic reads each at the first run of a weight, which cost that frame
/// about 7 ms at 844 faces and under 0.4 ms mapped. A file that does not map stays a path. Refused:
/// match keys warmed at more weights, which leaves the rest cold.
fn share_files(db: &mut fontdb::Database) {
    let mut paths = FxHashSet::default();
    let files: Vec<fontdb::ID> = db
        .faces()
        .filter(|face| matches!(&face.source, fontdb::Source::File(path) if paths.insert(path)))
        .map(|face| face.id)
        .collect();
    for id in files {
        // SAFETY: the file must not change under its mapping, which nothing here can hold another
        // process to. cosmic maps every face it draws with on the same terms
        // (`FontSystem::get_font`), and a font is installed as a new file, not written in place.
        unsafe {
            db.make_shared_face_data(id);
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::text::font_scope::BUNDLED;

    /// The bundled Inter as shipped, so a load case reuses its bytes.
    pub const INTER: &[u8] = BUNDLED[0];

    /// The bundled JetBrains Mono, beside [`INTER`]: a family that resolves to the fallback and
    /// then to itself needs one registered face and one still missing.
    pub const MONO: &[u8] = BUNDLED[2];
}

#[cfg(test)]
pub(crate) mod test_internals {

    /// Noto Sans Hebrew, a test asset so cases shape the same glyphs on any host.
    pub const HEBREW: &[u8] = include_bytes!("../../assets/fonts/test/NotoSansHebrew-Regular.ttf");

    /// Noto Sans Arabic, as [`HEBREW`].
    pub const ARABIC: &[u8] = include_bytes!("../../assets/fonts/test/NotoSansArabic-Regular.ttf");
}

#[cfg(test)]
mod tests {
    use crate::text::font_family::FontFamily;
    use crate::text::font_scope::suite_internals::INTER;
    use crate::text::font_scope::{hide_installed_bundled, share_files};
    use cosmic_text::fontdb::{self, Family, Query, Source};
    use std::path::Path;
    use std::sync::Arc;

    /// Files from disk, as a system scan loads them, ahead of the bundled bytes: the installed
    /// Inter wins until it is hidden, and the installed font of another family stays.
    #[test]
    fn an_installed_face_of_a_bundled_family_is_hidden() {
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
        let mut db = fontdb::Database::new();
        let installed =
            db.load_font_source(Source::File(fonts.join("Inter-VariableFont_opsz,wght.ttf")));
        let other =
            db.load_font_source(Source::File(fonts.join("test/NotoSansHebrew-Regular.ttf")));
        let bundled = db.load_font_source(Source::Binary(Arc::new(INTER)));
        let families = [Family::Name(FontFamily::SANS.name())];
        let query = Query {
            families: &families,
            ..Query::default()
        };
        assert_eq!(db.query(&query), Some(installed[0]));

        hide_installed_bundled(&mut db);

        assert_eq!(db.query(&query), Some(bundled[0]));
        assert!(db.face(installed[0]).is_none());
        assert!(db.face(other[0]).is_some());
        assert_eq!(db.len(), 2);
    }

    /// Two faces of one file share one mapping, bytes in memory stay as they are, and a file that
    /// is gone stays its path.
    #[test]
    fn each_font_file_is_mapped_once() {
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/test");
        let hebrew = fonts.join("NotoSansHebrew-Regular.ttf");
        let mut db = fontdb::Database::new();
        let first = db.load_font_source(Source::File(hebrew.clone()))[0];
        let mut twin = db.face(first).unwrap().clone();
        let mut gone = twin.clone();
        twin.index = 1;
        gone.source = Source::File(fonts.join("no-such-font.ttf"));
        let twin = db.push_face_info(twin);
        let gone = db.push_face_info(gone);
        let bundled = db.load_font_source(Source::Binary(Arc::new(INTER)))[0];

        share_files(&mut db);

        let source = |id| &db.face(id).unwrap().source;
        let mapped = |id| match source(id) {
            Source::SharedFile(path, bytes) => (path, bytes),
            Source::File(_) | Source::Binary(_) => panic!("the face's file is mapped"),
        };
        let ((path, bytes), (twin_path, twin_bytes)) = (mapped(first), mapped(twin));
        assert_eq!((path, twin_path), (&hebrew, &hebrew));
        assert!(Arc::ptr_eq(bytes, twin_bytes), "one mapping a file");
        assert!(matches!(source(gone), Source::File(_)));
        assert!(matches!(source(bundled), Source::Binary(_)));
    }
}
