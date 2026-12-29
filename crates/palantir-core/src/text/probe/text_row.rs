//! [`TextRow`]: one visual row of a shaped buffer, and the one place that says where its graphemes
//! sit, so a hit, a caret and a selection agree.

use crate::text::text_pos::{TextAffinity, TextPos};
use cosmic_text::{Buffer, LayoutGlyph, LayoutRun};
use std::iter;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// One visual row, and the first and last position on it, as indices into its hard line: the blanks
/// its wrap dropped lie past the last. A row with one position alone holds it as both.
#[derive(Debug)]
pub(super) struct TextRow<'b> {
    pub(super) run: LayoutRun<'b>,
    pub(super) start: TextPos,
    pub(super) end: TextPos,
}

/// One grapheme where the row draws it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlacedGrapheme {
    pub(super) bytes: Range<usize>,
    pub(super) x: f32,
    pub(super) width: f32,
    rtl: bool,
}

impl PlacedGrapheme {
    /// The edge its direction starts on.
    fn leading_x(&self) -> f32 {
        if self.rtl {
            self.x + self.width
        } else {
            self.x
        }
    }

    fn trailing_x(&self) -> f32 {
        if self.rtl {
            self.x
        } else {
            self.x + self.width
        }
    }

    /// How far `x` lies from it, `0.0` on it.
    fn distance(&self, x: f32) -> f32 {
        (self.x - x).max(x - (self.x + self.width)).max(0.0)
    }
}

impl<'b> TextRow<'b> {
    /// The rows of hard line `line`, top to bottom.
    pub(super) fn of_line(buffer: &'b Buffer, line: usize) -> impl Iterator<Item = Self> {
        let mut runs = buffer
            .layout_runs()
            .skip_while(move |run| run.line_i < line)
            .take_while(move |run| run.line_i == line)
            .peekable();
        let mut above = None;
        iter::from_fn(move || {
            let run = runs.next()?;
            let below = runs.peek().and_then(glyph_bytes).map(|bytes| bytes.start);
            let end = glyph_bytes(&run).map(|bytes| bytes.end);
            let row = Self::new(run, above, below);
            above = end;
            Some(row)
        })
    }

    /// `run` between the byte the glyphs above it end at and the one those below start at, in one
    /// hard line. The two rows of a cluster the wrap cut share its bytes: its start is on the upper
    /// one and its end on the lower, so each row has a place of its own.
    fn new(run: LayoutRun<'b>, above: Option<usize>, below: Option<usize>) -> Self {
        // An empty hard line alone has a row without glyphs.
        let shown = glyph_bytes(&run).unwrap_or(0..0);
        let start = above.map_or(shown.start, |above| shown.start.max(above));
        let end = below.map_or(shown.end, |below| shown.end.min(below));
        let (start, end) = if start < end {
            (TextPos::downstream(start), TextPos::upstream(end))
        } else {
            let only = if shown.start < start {
                TextPos::upstream(start)
            } else {
                TextPos::downstream(start)
            };
            (only, only)
        };
        Self { run, start, end }
    }

    /// Where the caret stands on this row at `index` of the hard line: before the character after
    /// it, or after the one before it. An index with one of the two alone takes that one, as at the
    /// row's end, at a blank the wrap dropped and inside a grapheme.
    pub(super) fn caret_x(&self, index: usize, affinity: TextAffinity) -> f32 {
        let index = index.max(self.start.byte);
        let mut leading = None;
        let mut trailing: Option<PlacedGrapheme> = None;
        for grapheme in graphemes(&self.run) {
            let start = grapheme.bytes.start;
            if start == index {
                leading.get_or_insert_with(|| grapheme.leading_x());
            } else if start < index
                && trailing
                    .as_ref()
                    .is_none_or(|last| last.bytes.start < start)
            {
                trailing = Some(grapheme);
            }
        }
        let trailing = trailing.map(|grapheme| grapheme.trailing_x());
        match affinity {
            TextAffinity::Upstream => trailing.or(leading),
            TextAffinity::Downstream => leading.or(trailing),
        }
        .expect("a row with glyphs has one at its start, which an index is at or past")
    }

    /// The position nearest `x`, its byte an index into the hard line, and always one on this row.
    /// Past an edge, the paragraph's direction says which end of the row it is, as a row of mixed
    /// directions ends with a glyph that may not hold its last byte.
    pub(super) fn hit(&self, x: f32) -> TextPos {
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut nearest: Option<(f32, PlacedGrapheme)> = None;
        for grapheme in graphemes(&self.run) {
            left = left.min(grapheme.x);
            right = right.max(grapheme.x + grapheme.width);
            let distance = grapheme.distance(x);
            if nearest.as_ref().is_none_or(|(least, _)| distance < *least) {
                nearest = Some((distance, grapheme));
            }
        }
        let Some((_, grapheme)) = nearest else {
            return self.start;
        };
        let before = x < left;
        // A NaN answers as past the right.
        let past = x > right || x.is_nan();
        if before || past {
            return if before == self.run.rtl {
                self.end
            } else {
                self.start
            };
        }
        if grapheme.bytes.start < self.start.byte {
            return self.start;
        }
        if grapheme.bytes.end > self.end.byte {
            return self.end;
        }
        let on_left_half = x < grapheme.x + grapheme.width / 2.0;
        if on_left_half == grapheme.rtl {
            TextPos::upstream(grapheme.bytes.end)
        } else {
            TextPos::downstream(grapheme.bytes.start)
        }
    }
}

/// The bytes of its hard line `run` has glyphs for; `None` without a glyph.
fn glyph_bytes(run: &LayoutRun<'_>) -> Option<Range<usize>> {
    run.glyphs
        .iter()
        .map(|glyph| glyph.start..glyph.end)
        .reduce(|all, glyph| all.start.min(glyph.start)..all.end.max(glyph.end))
}

/// The x range the glyphs of `run` cover, empty without a glyph. The shaper lays a row from one
/// edge to the other, whatever directions it mixes, so the first and the last glyph span it.
pub(super) fn extent(run: &LayoutRun<'_>) -> Range<f32> {
    let [first, .., last] = run.glyphs else {
        return run
            .glyphs
            .first()
            .map_or(0.0..0.0, |only| only.x..only.x + only.w);
    };
    first.x.min(last.x)..(first.x + first.w).max(last.x + last.w)
}

/// The graphemes of `run` in the order it draws their clusters. The glyphs of one cluster share
/// their bytes, and no caret stands between them, so they are one box, whose width its graphemes
/// share in reading order, from the edge its direction starts on: an RTL cluster's first grapheme
/// sits at its right edge.
pub(super) const fn graphemes<'r>(run: &'r LayoutRun<'_>) -> Graphemes<'r> {
    Graphemes {
        text: run.text,
        glyphs: run.glyphs,
        cluster: None,
    }
}

#[derive(Debug)]
pub(super) struct Graphemes<'r> {
    text: &'r str,
    glyphs: &'r [LayoutGlyph],
    /// The cluster of several graphemes being handed out.
    cluster: Option<Cluster>,
}

/// A cluster's graphemes still to hand out, `rest` of its hard line's bytes, the next one its
/// `index`th. It holds no segmenter, which starts anew at any grapheme's start: this state is in
/// the loop of every caller, and a text of one `char` a cluster never needs it.
#[derive(Debug)]
struct Cluster {
    rest: Range<usize>,
    index: usize,
    x: f32,
    width: f32,
    share: f32,
    rtl: bool,
}

impl Iterator for Graphemes<'_> {
    type Item = PlacedGrapheme;

    #[inline]
    fn next(&mut self) -> Option<PlacedGrapheme> {
        loop {
            if let Some(cluster) = &mut self.cluster {
                if let Some(grapheme) = cluster.next(self.text) {
                    return Some(grapheme);
                }
                self.cluster = None;
            }
            let (first, mut glyphs) = self.glyphs.split_first()?;
            let (mut x, mut width) = (first.x, first.w);
            while let [next, after @ ..] = glyphs
                && next.start == first.start
                && next.end == first.end
            {
                let right = (x + width).max(next.x + next.w);
                x = x.min(next.x);
                width = right - x;
                glyphs = after;
            }
            self.glyphs = glyphs;
            let bytes = first.start..first.end;
            let rtl = first.level.is_rtl();
            // One `char` is one grapheme, the usual cluster: no segmenter to build.
            let mut chars = self.text[bytes.clone()].chars();
            if chars.next().is_some() && chars.next().is_none() {
                return Some(PlacedGrapheme {
                    bytes,
                    x,
                    width,
                    rtl,
                });
            }
            let count = self.text[bytes.clone()].graphemes(true).count().max(1);
            self.cluster = Some(Cluster {
                rest: bytes,
                index: 0,
                x,
                width,
                share: width / count as f32,
                rtl,
            });
        }
    }
}

impl Cluster {
    fn next(&mut self, text: &str) -> Option<PlacedGrapheme> {
        let start = self.rest.start;
        let len = text[self.rest.clone()].graphemes(true).next()?.len();
        let step = self.index as f32 * self.share;
        self.rest.start += len;
        self.index += 1;
        Some(PlacedGrapheme {
            bytes: start..start + len,
            x: if self.rtl {
                self.x + self.width - step - self.share
            } else {
                self.x + step
            },
            width: self.share,
            rtl: self.rtl,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::layout::align::HAlign;
    use crate::text::font_family::FontFamily;
    use crate::text::font_slant::FontSlant;
    use crate::text::font_weight::FontWeight;
    use crate::text::glyph_font::GlyphFont;
    use crate::text::probe::text_row::{self, TextRow};
    use crate::text::request::suite_internals::TestShape;
    use crate::text::shaper::TextShaper;
    use crate::text::text_pos::{TextAffinity, TextPos};
    use cosmic_text::{LayoutGlyph, LayoutRun};
    use std::ops::Range;

    /// `check` over a row of `boxes`, each a glyph's `x` and width, all one cluster over `bytes` of
    /// `text` and all in the direction the shaper gives `text`.
    fn with_cluster(
        text: &str,
        bytes: Range<usize>,
        boxes: &[(f32, f32)],
        check: impl FnOnce(&TextRow<'_>),
    ) {
        let shaper = TextShaper::new();
        let shape = TestShape::new(GlyphFont {
            font_size: 16.0,
            line_height: 16.0,
            family: FontFamily::SANS,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Normal,
        });
        shaper.probe_layout(text, shape, |probe| {
            let run = probe
                .buffer_for_test()
                .unwrap()
                .layout_runs()
                .next()
                .unwrap();
            let glyphs: Vec<LayoutGlyph> = boxes
                .iter()
                .map(|&(x, w)| LayoutGlyph {
                    start: bytes.start,
                    end: bytes.end,
                    x,
                    w,
                    ..run.glyphs[0].clone()
                })
                .collect();
            let run = LayoutRun {
                glyphs: &glyphs,
                ..run
            };
            check(&TextRow::new(run, None, None));
        });
    }

    const SIDES: [TextAffinity; 2] = [TextAffinity::Upstream, TextAffinity::Downstream];

    /// One RTL glyph 10 px wide over two graphemes of two bytes: the first is its right half. Each
    /// quarter answers the edge it is nearest, and the carets walk from the right edge to the left.
    #[test]
    fn an_rtl_ligature_reads_from_its_right_edge() {
        with_cluster("\u{644}\u{627}", 0..4, &[(0.0, 10.0)], |row| {
            assert!(row.run.rtl, "premise: an RTL row");
            assert_eq!(
                [9.0, 6.0, 4.0, 1.0].map(|x| row.hit(x)),
                [
                    TextPos::downstream(0),
                    TextPos::upstream(2),
                    TextPos::downstream(2),
                    TextPos::upstream(4),
                ]
            );
            for side in SIDES {
                assert_eq!([0, 2, 4].map(|at| row.caret_x(at, side)), [10.0, 5.0, 0.0]);
            }
        });
    }

    /// Two glyphs of one cluster are one box: a Devanagari vowel sign 4 px wide drawn before its
    /// 10 px base, one grapheme of 6 bytes. Its end is past the base, at 14, and the middle is 7,
    /// not the 4 between the glyphs.
    #[test]
    fn a_cluster_of_two_glyphs_is_one_box() {
        with_cluster("\u{915}\u{93f}", 0..6, &[(0.0, 4.0), (4.0, 10.0)], |row| {
            assert_eq!(
                [row.start, row.end],
                [TextPos::downstream(0), TextPos::upstream(6)]
            );
            for side in SIDES {
                assert_eq!([0, 6].map(|at| row.caret_x(at, side)), [0.0, 14.0]);
            }
            assert_eq!(
                [3.0, 6.9, 7.0, 8.0].map(|x| row.hit(x)),
                [
                    TextPos::downstream(0),
                    TextPos::downstream(0),
                    TextPos::upstream(6),
                    TextPos::upstream(6),
                ]
            );
        });
    }

    /// A cluster's graphemes are those of its text from the first on, though each is found from the
    /// end of the one before: flags, which pair by their count from the start, an emoji joined of
    /// three, a Devanagari conjunct, a Hangul syllable of jamo, a combining mark and a line break.
    /// They share its 12 px alike.
    #[test]
    fn a_cluster_is_cut_where_its_whole_text_is() {
        let text = "\u{1f1fa}\u{1f1e6}\u{1f1ef}\u{1f1f5}\u{1f1fa}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\
                    \u{915}\u{94d}\u{937}\u{93f}\u{1112}\u{1161}\u{11ab}e\u{301}\r\nx";
        // Two flags, half a flag, the family, the conjunct, the syllable, é, the break and x.
        let ends = [8, 16, 20, 38, 50, 59, 62, 64, 65];
        with_cluster("x", 0..1, &[(0.0, 12.0)], |row| {
            let glyphs = [LayoutGlyph {
                end: text.len(),
                ..row.run.glyphs[0].clone()
            }];
            let run = LayoutRun {
                text,
                glyphs: &glyphs,
                ..row.run
            };
            let share = 12.0 / 9.0;
            let mut start = 0;
            let want: Vec<_> = (0..9)
                .map(|k| {
                    let bytes = start..ends[k];
                    start = ends[k];
                    (bytes, k as f32 * share, share)
                })
                .collect();
            let got: Vec<_> = text_row::graphemes(&run)
                .map(|grapheme| (grapheme.bytes, grapheme.x, grapheme.width))
                .collect();
            assert_eq!(got, want);
        });
    }

    /// Past an edge the row answers its end on that side, a NaN as past the right. A row that starts
    /// at byte 2, the blanks before it dropped, puts the carets of those at its start.
    #[test]
    fn a_hit_off_the_glyphs_takes_the_nearest_edge() {
        with_cluster("  ab", 2..4, &[(2.0, 8.0)], |row| {
            assert_eq!(
                [1.0, 11.0, f32::NAN].map(|x| row.hit(x)),
                [
                    TextPos::downstream(2),
                    TextPos::upstream(4),
                    TextPos::upstream(4),
                ]
            );
            for side in SIDES {
                assert_eq!([0, 2, 3].map(|at| row.caret_x(at, side)), [2.0, 2.0, 6.0]);
            }
        });
    }

    /// The two end glyphs span every row, whatever its directions, its wrap and its alignment; a
    /// row without a glyph spans nothing.
    #[test]
    fn a_row_spans_what_its_glyphs_cover() {
        let shaper = TextShaper::new();
        let font = GlyphFont::new(16.0);
        let mut rows = [0; 2];
        for text in [
            "plain words that wrap",
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
            "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} def 12",
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} abc 12 \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
            "\u{915}\u{93f} e\u{301}\ttab",
            "a\n\nb",
        ] {
            for max_width in [None, Some(50.0)] {
                for halign in [HAlign::Left, HAlign::Center, HAlign::Right] {
                    let shape = TestShape {
                        font,
                        max_width,
                        halign,
                    };
                    shaper.probe_layout(text, shape, |probe| {
                        for run in probe.buffer_for_test().unwrap().layout_runs() {
                            let covered = run
                                .glyphs
                                .iter()
                                .map(|glyph| glyph.x..glyph.x + glyph.w)
                                .reduce(|all, glyph| {
                                    all.start.min(glyph.start)..all.end.max(glyph.end)
                                });
                            rows[usize::from(covered.is_some())] += 1;
                            assert_eq!(
                                text_row::extent(&run),
                                covered.unwrap_or(0.0..0.0),
                                "{text:?} {max_width:?} {halign:?}",
                            );
                        }
                    });
                }
            }
        }
        assert!(rows[0] > 0, "premise: a row without a glyph");
        assert!(rows[1] > 36, "premise: some text wrapped");
    }
}
