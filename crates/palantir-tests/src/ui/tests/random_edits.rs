//! Random trees with a few settings edited a frame, each retained result checked against a cold one
//! ([`Oracle`]).

use std::array;

use glam::{UVec2, Vec2};

use crate::internals::oracle::Oracle;
use palantir_core::internals::{SeededRng, Ui};
use palantir_core::widget::Widget;
use palantir_core::{
    Align, Chrome, ClipMode, Configure, GlyphFont, HAlign, Layer, Recording, RgbaF32, Shape, Size,
    SizeSpec, Sizing, TextWrap, TranslateScale, VAlign, Visibility, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Block, Grid, Panel, Scroll, Stack, Text, Track, WrapStack};

const NODES: usize = 24;

/// What an edit moves alone, each drawn from a seed of its own.
#[derive(Clone, Copy, Debug)]
enum Setting {
    Width,
    Height,
    MinSize,
    MaxSize,
    Padding,
    Margin,
    Align,
    Disabled,
    Focusable,
    TabIdx,
    Visibility,
    Clip,
    Transform,
    Chrome,
    Words,
    Wrap,
    /// Whether a container paints a text of its own.
    Titled,
    /// The other of two orders, tracks, axes or layers.
    Flip,
    Gap,
}

const SETTINGS: usize = Setting::Gap as usize + 1;

type Seeds = [[u64; SETTINGS]; NODES];

/// A tree whose shape follows `shape`, and node `n` of it `seeds[n]`.
#[derive(Debug)]
struct Scene<'a> {
    shape: SeededRng,
    seeds: &'a Seeds,
    next: usize,
}

const WORDS: [&str; 5] = ["aaaa", "bbbbbbb", "cc", "ddddddddddd", "eeeee"];

const fn one_in(rng: &mut SeededRng, n: u64) -> bool {
    rng.below(n) == 0
}

/// A widget set by what `setting` draws.
fn configured(setting: impl Fn(Setting) -> SeededRng) -> Widget {
    let px = |rng: &mut SeededRng, lo, hi| f32::from(rng.within(lo, hi));
    let sizing = |mut rng: SeededRng| match rng.below(4) {
        0 => Sizing::FILL,
        1 => Sizing::fixed(px(&mut rng, 10, 160)),
        _ => Sizing::HUG,
    };
    let mut widget = Widget::new()
        .size(SizeSpec::new(
            sizing(setting(Setting::Width)),
            sizing(setting(Setting::Height)),
        ))
        .disabled(one_in(&mut setting(Setting::Disabled), 5))
        .focusable(one_in(&mut setting(Setting::Focusable), 3))
        .tab_idx([0, 0, 0, 1, 2][setting(Setting::TabIdx).below(5) as usize])
        .visibility(match setting(Setting::Visibility).below(8) {
            0 => Visibility::Hidden,
            1 => Visibility::Collapsed,
            _ => Visibility::Visible,
        })
        .clip(match setting(Setting::Clip).below(5) {
            0 => ClipMode::Rect,
            1 => ClipMode::Rounded,
            _ => ClipMode::None,
        });
    let mut rng = setting(Setting::MinSize);
    if one_in(&mut rng, 4) {
        widget = widget.min_size((px(&mut rng, 0, 90), px(&mut rng, 0, 40)));
    }
    let mut rng = setting(Setting::MaxSize);
    if one_in(&mut rng, 4) {
        widget = widget.max_size(Size::new(px(&mut rng, 100, 200), f32::INFINITY));
    }
    let mut rng = setting(Setting::Padding);
    if one_in(&mut rng, 3) {
        widget = widget.padding(px(&mut rng, 0, 9));
    }
    let mut rng = setting(Setting::Margin);
    if one_in(&mut rng, 3) {
        widget = widget.margin(px(&mut rng, 0, 9));
    }
    if one_in(&mut setting(Setting::Align), 4) {
        widget = widget.align(Align::new(HAlign::Right, VAlign::Bottom));
    }
    let mut rng = setting(Setting::Transform);
    if one_in(&mut rng, 6) {
        let offset = Vec2::splat(px(&mut rng, 0, 20));
        widget = widget.transform(TranslateScale::new(offset, 1.25));
    }
    widget
}

impl Scene<'_> {
    /// The next node, over at most `depth` levels.
    fn node(&mut self, ui: &mut Ui, depth: u32) {
        if self.next == NODES {
            return;
        }
        let at = self.next;
        self.next += 1;
        let seeds = &self.seeds[at];
        let setting = |setting: Setting| SeededRng::new(seeds[setting as usize]);
        let kinds = if depth == 0 { 2 } else { 8 };
        let kind = self.shape.below(kinds);
        let children = 1 + self.shape.below(3) as u16;

        let id = WidgetId::from_hash(("edited", at));
        let widget = configured(setting).id(id);
        let mut rng = setting(Setting::Chrome);
        let chrome = one_in(&mut rng, 2)
            .then(|| Chrome::new(RgbaF32::srgb(0.1 * f32::from(rng.within(0, 9)), 0.5, 0.5)));
        let chrome = chrome.as_ref();
        let words = WORDS[..=setting(Setting::Words).below(5) as usize].join(" ");
        let wrap = [TextWrap::Wrap, TextWrap::Ellipsis, TextWrap::SingleLine]
            [setting(Setting::Wrap).below(3) as usize];
        let titled = one_in(&mut setting(Setting::Titled), 3);
        let flip = one_in(&mut setting(Setting::Flip), 3);
        let gap = f32::from(setting(Setting::Gap).within(0, 6));

        let title = |ui: &mut Ui| {
            let text = Shape::text(words.as_str(), GlyphFont::new(14.0)).wrap(wrap);
            ui.add_shape(text, RgbaF32::WHITE).expect("a title paints");
        };
        let mut body = |ui: &mut Ui| {
            if titled && !flip {
                title(ui);
            }
            for _ in 0..children {
                self.node(ui, depth - 1);
            }
            if titled && flip {
                title(ui);
            }
        };
        match kind {
            0 => {
                let mut text = Text::new(words.as_str()).text_wrap(wrap);
                *text.configure() = widget;
                text.show(ui);
            }
            1 => {
                let mut block = Block::new();
                *block.configure() = widget;
                if let Some(chrome) = chrome {
                    block = block.chrome(chrome.clone());
                }
                block.show(ui);
            }
            2 => {
                let track = |fills: bool| if fills { Track::FILL } else { Track::HUG };
                let cols = [track(flip), track(titled)];
                let mut grid = Grid::new().cols(&cols).rows(&[Track::HUG; 2]);
                *grid.configure() = widget;
                grid.show(ui, |grid| {
                    for idx in 0..=children {
                        let cell = if flip { children - idx } else { idx };
                        grid.cell((cell / 2, cell % 2), |ui| {
                            let holder = Panel::vstack().id(id.with(idx));
                            holder.show(ui, |ui| self.node(ui, depth - 1));
                        });
                    }
                });
            }
            3 => {
                let holder = Panel::vstack().id(id.with("holder"));
                holder.max_size((140.0, 60.0)).show(ui, |ui| {
                    let scroll = if flip {
                        Scroll::vertical()
                    } else {
                        Scroll::both()
                    };
                    scroll.id(id).show(ui, body);
                });
            }
            4 => widget.record(ui, chrome, WrapStack::row().gap(gap), body),
            5 => widget.record(ui, chrome, Stack::col().gap(gap), body),
            6 => widget.record(ui, chrome, Stack::row().gap(gap), body),
            _ => {
                let layer = if flip { Layer::Popup } else { Layer::Tooltip };
                ui.layer(layer)
                    .show(|ui| widget.record(ui, chrome, Stack::col().gap(gap), &mut body));
            }
        }
    }
}

/// One to three settings of random nodes move a frame, or none, and now and then the window's
/// width: what a frame keeps of the last is what a cold one makes. An input a cache leaves out of
/// its key shows here, as each setting moves alone.
#[test]
fn random_edits_hold_after_each_frame() {
    let mut h = Harness::mono(UVec2::new(320, 300));
    let mut oracle = Oracle::default();
    for seed in 1..=100 {
        let mut edits = SeededRng::new(seed);
        let mut seeds: Seeds = array::from_fn(|_| array::from_fn(|_| edits.next()));
        for frame in 0..12 {
            for _ in 0..edits.below(4) {
                let node = edits.below(NODES as u64) as usize;
                let setting = edits.below(SETTINGS as u64) as usize;
                seeds[node][setting] = edits.next();
            }
            if one_in(&mut edits, 6) {
                h.resize(UVec2::new(u32::from(edits.within(300, 320)), 300));
            }
            let report = h.frame_recorded(|ui| {
                let mut scene = Scene {
                    shape: SeededRng::new(seed),
                    seeds: &seeds,
                    next: 0,
                };
                let root = Panel::vstack().auto_id().size(SizeSpec::FILL);
                root.show(ui, |ui| {
                    while scene.next < NODES {
                        scene.node(ui, 4);
                    }
                });
            });
            oracle.check_frame(&h, &report, &format!("seed {seed} frame {frame}"));
        }
    }
}
