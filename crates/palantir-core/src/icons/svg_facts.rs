//! The survey parse of an icon's SVG and the one parse every reader shares; the only place
//! outside the rasterizer that talks to `usvg`.

use crate::primitives::geometry::size::Size;
use resvg::usvg;

/// The two facts an `IconDefinition` carries that the markup does not
/// state outright, read off one parse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SvgFacts {
    pub(crate) view_box: Size,
    pub(crate) tintable: bool,
}

/// The one parse of an icon, so this survey and the rasterizer's tree are configured identically.
/// It reads no file: an image in a data URL is drawn, and one the SVG links to is not. Refused:
/// usvg's default, which opens any path the SVG names, in a frame too.
pub(crate) fn parse(svg: &[u8]) -> Result<usvg::Tree, usvg::Error> {
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            ..usvg::ImageHrefResolver::default()
        },
    };
    usvg::Tree::from_data(svg, &usvg::Options::default(), &resolvers)
}

impl SvgFacts {
    pub(crate) fn of(svg: &[u8]) -> Result<Self, usvg::Error> {
        let tree = parse(svg)?;
        let mut survey = Survey {
            tintable: true,
            only: None,
        };
        survey.walk(tree.root());
        Ok(Self {
            view_box: Size::new(tree.size().width(), tree.size().height()),
            tintable: survey.tintable,
        })
    }
}

#[derive(Debug)]
struct Survey {
    tintable: bool,
    only: Option<usvg::Color>,
}

impl Survey {
    fn walk(&mut self, group: &usvg::Group) {
        // A filter or a blend can make a color no paint names.
        if !group.filters().is_empty() || group.blend_mode() != usvg::BlendMode::Normal {
            self.tintable = false;
        }
        for node in group.children() {
            match node {
                usvg::Node::Group(child) => self.walk(child),
                // Hidden artwork stays in the tree and is not drawn.
                usvg::Node::Path(path) if !path.is_visible() => {}
                usvg::Node::Image(image) if !image.is_visible() => {}
                usvg::Node::Path(path) => {
                    let paints = [
                        path.fill().map(usvg::Fill::paint),
                        path.stroke().map(usvg::Stroke::paint),
                    ];
                    for paint in paints.into_iter().flatten() {
                        self.note(paint);
                    }
                }
                // A raster image or unresolved text carries color that cannot be tinted away.
                usvg::Node::Image(_) | usvg::Node::Text(_) => self.tintable = false,
            }
        }
    }

    /// Fold one paint into the survey: a second color, a gradient or a pattern means the
    /// artwork's colors must survive.
    fn note(&mut self, paint: &usvg::Paint) {
        match paint {
            usvg::Paint::Color(color) => match self.only {
                Some(seen) if seen != *color => self.tintable = false,
                Some(_) => {}
                None => self.only = Some(*color),
            },
            usvg::Paint::LinearGradient(_)
            | usvg::Paint::RadialGradient(_)
            | usvg::Paint::Pattern(_) => self.tintable = false,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::icons::suite_internals::{ONE_COLOR, TWO_COLORS};
    use crate::icons::svg_facts::SvgFacts;
    use crate::icons::test_internals::BROKEN;
    use crate::primitives::geometry::size::Size;
    use std::fs;

    const GRADIENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><defs><linearGradient id="g"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient></defs><rect width="16" height="16" fill="url(#g)"/></svg>"##;
    const STROKE_DIFFERS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2" width="12" height="12" fill="#111" stroke="#eee" stroke-width="2"/></svg>"##;
    /// `fill="none"` on every path with one stroke color: the line-icon shape, which must stay
    /// tintable.
    const OUTLINE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 2h8l5 5v15H6Z" fill="none" stroke="#fff" stroke-width="1.8"/><path d="M12 11v7M8.5 14.5h7" fill="none" stroke="#fff" stroke-width="1.8"/></svg>"##;
    /// `fill="none"` left off one path: SVG's default fill is black, so that path carries a second
    /// color though nothing black is drawn; the survey must not call it tintable.
    const OUTLINE_DEFAULT_FILL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M6 2h8l5 5v15H6Z" fill="none" stroke="#fff" stroke-width="1.8"/><path d="M12 11v7M8.5 14.5h7" stroke="#fff" stroke-width="1.8"/></svg>"##;

    /// One black square, whose red shadow no paint names.
    const FILTERED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><filter id="f"><feDropShadow dx="1" dy="1" stdDeviation="1" flood-color="#f00"/></filter><g filter="url(#f)"><rect width="8" height="8"/></g></svg>"##;
    /// Two overlapping squares of one gray, which multiply to a darker one.
    const BLENDED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="8" height="8" fill="#888"/><g style="mix-blend-mode:multiply"><rect x="4" width="8" height="8" fill="#888"/></g></svg>"##;

    fn facts(svg: &str) -> SvgFacts {
        SvgFacts::of(svg.as_bytes()).expect("fixture parses")
    }

    #[test]
    fn survey_reads_viewbox_and_tintability() {
        assert_eq!(facts(ONE_COLOR).view_box, Size::new(24.0, 12.0));
        assert_eq!(facts(TWO_COLORS).view_box, Size::new(16.0, 16.0));

        assert!(facts(ONE_COLOR).tintable, "one color across two shapes");
        assert!(!facts(TWO_COLORS).tintable, "two fills, two colors");
        assert!(!facts(GRADIENT).tintable, "a gradient is not one color");
        assert!(
            !facts(STROKE_DIFFERS).tintable,
            "the stroke is a second color",
        );
        assert!(facts(OUTLINE).tintable, "fill=none plus one stroke color");
        assert!(
            !facts(OUTLINE_DEFAULT_FILL).tintable,
            "an omitted fill is black, not absent",
        );
        assert!(!facts(FILTERED).tintable, "a filter brings its own color");
        let whole = FILTERED
            .replace(r#"<g filter="url(#f)">"#, "<g>")
            .replace("<svg ", r#"<svg filter="url(#f)" "#);
        assert!(!facts(&whole).tintable, "a filter on the whole icon");
        assert!(!facts(BLENDED).tintable, "a blend makes a second color");
        for (visibility, tintable) in [("hidden", true), ("visible", false)] {
            let rect = format!(r#"<rect width="24" height="24" visibility="{visibility}"/><path"#);
            let icon = OUTLINE.replacen("<path", &rect, 1);
            assert_eq!(facts(&icon).tintable, tintable, "a {visibility} black rect");
        }
    }

    /// An image in the SVG itself is drawn, and one it links to is neither read nor drawn, though
    /// its path names an SVG that is there.
    #[test]
    fn an_icon_reads_no_file() {
        let linked = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/logo/palantir-mark.svg"
        );
        fs::metadata(linked).expect("the linked file is there");
        let inline = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='8' height='8'%3E%3Crect width='8' height='8' fill='red'/%3E%3C/svg%3E";
        for (href, tintable) in [(linked, true), (inline, false)] {
            let icon = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="8" height="8"/><image href="{href}" width="8" height="8"/></svg>"#
            );
            assert_eq!(facts(&icon).tintable, tintable, "{href}");
        }
    }

    #[test]
    fn unparseable_source_has_no_facts() {
        assert!(SvgFacts::of(BROKEN.as_bytes()).is_err());
    }
}
