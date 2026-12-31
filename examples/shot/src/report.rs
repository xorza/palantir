//! What a script prints for each read step: a shot's path, size and legend, a probe's bytes, a
//! widget list.

use std::io::{self, Write};
use std::path::Path;

use palantir::glam::{UVec2, Vec2};
use palantir::{InspectedWidget, Rect, Screenshot, SrgbaU8};

/// How many widgets a legend lists; the rest are counted.
const LEGEND_LIMIT: usize = 60;

/// How many characters of a widget's text a legend shows.
const TEXT_CUT: usize = 48;

/// The visible widgets with text a picture shows, each where it lands in the picture's texels:
/// what a locator names them by.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Legend {
    /// At most [`LEGEND_LIMIT`], in paint order.
    pub(crate) entries: Vec<LegendEntry>,
    /// The widgets the picture shows past the limit.
    pub(crate) omitted: usize,
}

/// One widget a picture shows.
#[derive(Debug, PartialEq)]
pub(crate) struct LegendEntry {
    pub(crate) text: String,
    /// In the picture's texels.
    pub(crate) rect: Rect,
}

impl Legend {
    /// The widgets of `widgets` with text that `shot`, fitted to `picture`, shows.
    pub(crate) fn of(shot: &Screenshot, picture: UVec2, widgets: &[InspectedWidget]) -> Self {
        let mut legend = Self::default();
        for widget in widgets
            .iter()
            .filter(|widget| !widget.text.trim().is_empty())
        {
            let Some(rect) = shot.place(widget.rect, picture) else {
                continue;
            };
            if legend.entries.len() == LEGEND_LIMIT {
                legend.omitted += 1;
            } else {
                legend.entries.push(LegendEntry {
                    text: widget.text.trim().to_owned(),
                    rect,
                });
            }
        }
        legend
    }
}

/// A shot's report: where it went, its size, the logical region and scale, and its legend.
pub(crate) fn shot(
    out: &mut impl Write,
    path: &Path,
    shot: &Screenshot,
    picture: UVec2,
    legend: &Legend,
) -> io::Result<()> {
    let region = shot.region();
    writeln!(
        out,
        "shot {} {}x{} region {} scale {}",
        path.display(),
        picture.x,
        picture.y,
        rect(region),
        shot.scale_factor(),
    )?;
    self::legend(out, legend)
}

/// A line a widget the picture shows, its text cut, then the count of those left out.
pub(crate) fn legend(out: &mut impl Write, legend: &Legend) -> io::Result<()> {
    for entry in &legend.entries {
        writeln!(out, "  {} {}", cut(&entry.text), rect(entry.rect))?;
    }
    if legend.omitted > 0 {
        writeln!(out, "  … {} more", legend.omitted)?;
    }
    Ok(())
}

/// A probe's report: the point and the sRGB bytes there.
pub(crate) fn probe(out: &mut impl Write, point: Vec2, texel: SrgbaU8) -> io::Result<()> {
    let SrgbaU8 { r, g, b, a } = texel;
    writeln!(
        out,
        "probe {},{} #{r:02x}{g:02x}{b:02x}{a:02x}",
        point.x, point.y
    )
}

/// A widget list: each visible widget's whole text, quoted as a locator reads it, its logical rect,
/// and `disabled` where it is.
pub(crate) fn widgets(out: &mut impl Write, widgets: &[InspectedWidget]) -> io::Result<()> {
    writeln!(out, "widgets {}", widgets.len())?;
    for widget in widgets {
        writeln!(
            out,
            "  {:?} {}{}",
            widget.text.trim(),
            rect(widget.rect),
            if widget.disabled { " disabled" } else { "" },
        )?;
    }
    Ok(())
}

/// `x,y,w,h`, to a tenth of a pixel.
fn rect(rect: Rect) -> String {
    let round = |v: f32| (v * 10.0).round() / 10.0;
    format!(
        "{},{},{},{}",
        round(rect.min.x),
        round(rect.min.y),
        round(rect.size.w),
        round(rect.size.h)
    )
}

/// `text` quoted, cut at [`TEXT_CUT`] characters.
fn cut(text: &str) -> String {
    let cut: String = text.chars().take(TEXT_CUT).collect();
    let more = if cut.len() < text.len() { "…" } else { "" };
    format!("{cut:?}{more}")
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{Button, Configure, Harness, Rect};

    use crate::report::{self, Legend, LegendEntry};

    /// A text of 65 characters is whole in a widget list, where a script takes its locators from, and
    /// cut to 48 in a legend.
    #[test]
    fn a_widget_list_holds_whole_texts() {
        let text = "x".repeat(65);
        let mut h = Harness::builder(UVec2::new(800, 100)).build();
        h.frame(|ui| {
            Button::new().id_salt("long").label(&text).show(ui);
        });
        let mut listed = Vec::new();
        h.shown().inspect(&mut listed);
        let mut out = Vec::new();
        report::widgets(&mut out, &listed).unwrap();
        let list = String::from_utf8(out).unwrap();
        assert!(
            list.starts_with(&format!("widgets 1\n  \"{text}\" ")),
            "{list}"
        );

        let legend = Legend {
            entries: vec![LegendEntry {
                text,
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            }],
            omitted: 0,
        };
        let mut out = Vec::new();
        report::legend(&mut out, &legend).unwrap();
        let cut = "x".repeat(48);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("  \"{cut}\"… 0,0,10,10\n")
        );
    }
}
