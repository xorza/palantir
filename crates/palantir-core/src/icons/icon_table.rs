//! An icon set's data: an icon's definition, and the name-sorted table plus one SVG blob.

use crate::common::span::Span;
use crate::icons::error::{IconTableError, ParseSvgError};
use crate::icons::svg_facts::SvgFacts;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::icon_id::IconId;
use std::borrow::Cow;

/// One icon: its name, the size it was drawn at, where its SVG sits in the set's blob, and the fact
/// the renderer needs before it parses again.
#[derive(Clone, Debug)]
pub(crate) struct IconDefinition {
    /// Unique within a set, and the key [`IconSet::by_name`](crate::IconSet::by_name) searches.
    pub(crate) name: Cow<'static, str>,
    /// The size the SVG was drawn at in logical px: its width and height, or its viewBox's extent
    /// where it has none.
    pub(crate) view_box: Size,
    /// Byte range of this icon's SVG within its set's blob.
    pub(crate) svg: Span,
    /// Every paint resolves to one color (or `currentColor`), with no filter or blend mode, so it
    /// rasterizes to a coverage mask and takes the shape's full tint; a color icon rasterizes to
    /// RGBA, where tint modulates alpha only.
    pub(crate) tintable: bool,
}

/// An icon set: a name-sorted table (for [`IconSet::by_name`](crate::IconSet::by_name)'s binary
/// search) plus every icon's SVG in one blob. An icon is parsed again as it first draws.
#[derive(Debug)]
pub struct IconTable {
    icons: Vec<IconDefinition>,
    svg: Vec<u8>,
}

impl IconTable {
    /// Build a set from SVG sources, deriving each icon's size and tintability from one parse. **An
    /// icon later drawn is parsed twice** (`IconRasterizer` parses again); retaining the tree would
    /// put a parser type in a data type, which costs more than ~180 µs once. Entries are sorted by
    /// name, so resolve ids by name, not input order. An image that a source links to outside
    /// itself is not drawn; one in a data URL is.
    ///
    /// # Errors
    ///
    /// [`IconTableError`] when a source does not parse, there are more than 65 536
    /// (the most one set indexes), two share a name, or the sources total
    /// 4 GiB or more, past what a span's `u32` offsets address.
    pub fn from_svgs<'a, N: Into<Cow<'static, str>>>(
        sources: impl IntoIterator<Item = (N, &'a str)>,
    ) -> Result<Self, IconTableError> {
        Self::from_named_svgs(
            sources
                .into_iter()
                .map(|(name, svg)| (name.into(), svg))
                .collect(),
        )
    }

    /// The checks that read only names and lengths run first, so a set they refuse costs no
    /// parse, at about 180 µs an icon.
    fn from_named_svgs(
        mut sources: Vec<(Cow<'static, str>, &str)>,
    ) -> Result<Self, IconTableError> {
        if sources.len() > usize::from(u16::MAX) + 1 {
            return Err(IconTableError::TooMany {
                count: sources.len(),
            });
        }
        sources.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        if let Some(pair) = sources.windows(2).find(|pair| pair[0].0 == pair[1].0) {
            return Err(IconTableError::DuplicateName {
                name: pair[0].0.clone(),
            });
        }
        let blob_len = blob_len(sources.iter().map(|(_, svg)| svg.len()))
            .map_err(|bytes| IconTableError::TooLarge { bytes })?;
        let mut blob: Vec<u8> = Vec::with_capacity(blob_len);
        let mut icons: Vec<IconDefinition> = Vec::with_capacity(sources.len());
        for (name, svg) in sources {
            let facts = match SvgFacts::of(svg.as_bytes()) {
                Ok(facts) => facts,
                Err(error) => {
                    return Err(IconTableError::Unreadable {
                        name,
                        source: ParseSvgError::new(error),
                    });
                }
            };
            let start = u32::try_from(blob.len()).expect("inside the blob checked above");
            let len = u32::try_from(svg.len()).expect("inside the blob checked above");
            blob.extend_from_slice(svg.as_bytes());
            icons.push(IconDefinition {
                name,
                view_box: facts.view_box,
                svg: Span::new(start, len),
                tintable: facts.tintable,
            });
        }
        Ok(Self { icons, svg: blob })
    }

    pub(crate) fn icons(&self) -> &[IconDefinition] {
        &self.icons
    }

    pub(crate) fn by_name(&self, name: &str) -> Option<IconId> {
        self.icons
            .binary_search_by(|def| def.name.as_ref().cmp(name))
            .ok()
            .map(|i| IconId::new(u16::try_from(i).expect("an IconId names every icon of a set")))
    }

    /// The definition behind `icon`.
    ///
    /// # Panics
    ///
    /// Panics if `icon` is not from this set.
    pub(crate) fn def(&self, icon: IconId) -> &IconDefinition {
        let icons = &self.icons;
        let idx = usize::from(icon.idx());
        assert!(
            idx < icons.len(),
            "IconId({}) is not in this set ({} icons) — an id from another set?",
            icon.idx(),
            icons.len(),
        );
        &icons[idx]
    }

    pub(crate) fn svg_bytes(&self, icon: IconId) -> &[u8] {
        &self.svg[self.def(icon).svg.range()]
    }
}

/// The length of the blob that concatenates sources of `lens` bytes while every span into it can
/// end within `u32`; otherwise the exact total.
fn blob_len(lens: impl IntoIterator<Item = usize>) -> Result<usize, u128> {
    let total: u128 = lens
        .into_iter()
        .map(|len| u128::try_from(len).expect("a usize fits u128"))
        .sum();
    let len = u32::try_from(total).map_err(|_| total)?;
    Ok(usize::try_from(len).expect("a u32 fits the usize of a supported target"))
}

#[cfg(test)]
mod tests {
    use crate::icons::icon_table::{IconTable, blob_len};
    use crate::icons::suite_internals::{ONE_COLOR, TWO_COLORS};
    use crate::icons::test_internals::BROKEN;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::identity::icon_id::IconId;

    /// `from_svgs` sorts by name, which `by_name`'s binary search rests on.
    #[test]
    fn runtime_build_sorts_by_name() {
        let table = IconTable::from_svgs([("two", TWO_COLORS), ("one", ONE_COLOR)]).unwrap();
        let names: Vec<&str> = table.icons().iter().map(|d| d.name.as_ref()).collect();
        assert_eq!(
            names,
            ["one", "two"],
            "sorted, whatever order they arrived in"
        );
        assert_eq!(table.icons()[0].view_box, Size::new(24.0, 12.0));
        assert!(table.icons()[0].tintable, "facts ride through to the def");
    }

    /// Each icon's span slices its own source out of the shared blob; ids name the sorted slots.
    #[test]
    fn spans_slice_each_icon_out_of_the_shared_blob() {
        let table = IconTable::from_svgs([("b", TWO_COLORS), ("a", ONE_COLOR)]).unwrap();
        assert_eq!(table.svg_bytes(IconId::new(0)), ONE_COLOR.as_bytes());
        assert_eq!(table.svg_bytes(IconId::new(1)), TWO_COLORS.as_bytes());
        assert_eq!(table.by_name("a"), Some(IconId::new(0)));
        assert_eq!(table.by_name("b"), Some(IconId::new(1)));
        assert_eq!(table.by_name("c"), None);
    }

    const TINY: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"/>"#;

    /// Each flaw is its own error: an unparseable source names its icon, too many sources report
    /// the count, a shared name names itself. An owned name is accepted beside a borrowed one.
    #[test]
    fn flawed_sources_are_errors() {
        use crate::icons::error::IconTableError;
        use std::error;

        let unreadable = IconTable::from_svgs([("good", ONE_COLOR), ("bad", BROKEN)]).unwrap_err();
        let IconTableError::Unreadable { name, source } = &unreadable else {
            panic!("{unreadable:?}");
        };
        assert_eq!(name, "bad");
        let cause = error::Error::source(&unreadable).expect("the parser's cause rides along");
        assert_eq!(cause.to_string(), source.to_string());
        assert_eq!(
            unreadable.to_string(),
            "icon \"bad\" is not a readable SVG",
            "the cause is the source's alone",
        );
        let twin = IconTable::from_svgs([
            ("twin", ONE_COLOR),
            ("other", ONE_COLOR),
            ("twin", ONE_COLOR),
        ])
        .unwrap_err();
        assert!(
            matches!(&twin, IconTableError::DuplicateName { name } if name == "twin"),
            "{twin:?}",
        );
        let count = usize::from(u16::MAX) + 2;
        let many = IconTable::from_svgs((0..count).map(|i| (format!("i{i}"), TINY))).unwrap_err();
        assert!(
            matches!(many, IconTableError::TooMany { count: got } if got == count),
            "{many:?}",
        );
        let owned = IconTable::from_svgs([(String::from("owned"), TINY)]).unwrap();
        assert_eq!(owned.icons()[0].name, "owned");
    }

    /// The blob may end exactly at `u32::MAX`, the last end a span's `start + len`
    /// can hold; one byte more is an error that reports the exact total. Checked on
    /// lengths alone, as the sources themselves would take 4 GiB.
    #[test]
    fn blob_length_stops_at_the_last_end_a_span_can_hold() {
        use crate::icons::error::IconTableError;

        let max = usize::try_from(u32::MAX).unwrap();
        let half = 1 << 31;
        assert_eq!(blob_len([]), Ok(0));
        assert_eq!(blob_len([max]), Ok(max));
        // 2^31 + (2^31 - 1) = 2^32 - 1 = u32::MAX.
        assert_eq!(blob_len([half, half - 1]), Ok(max));
        // 2^31 + 2^31 = 2^32, one past.
        assert_eq!(blob_len([half, half]), Err(1 << 32));
        assert_eq!(blob_len([max, 1]), Err(1 << 32));
        // 3 * (2^32 - 1) = 12_884_901_885: past u32, reported whole.
        assert_eq!(blob_len([max; 3]), Err(12_884_901_885));

        assert_eq!(
            IconTableError::TooLarge { bytes: 1 << 32 }.to_string(),
            "an icon set holds at most 4294967295 bytes of SVG, got 4294967296"
        );
    }
}
