//! Per-window text coordinator: `(WidgetId, ordinal)` reuse slots and width-bounded fit
//! resolution over the shared [`TextShaper`].
//!
//! [`TextSystem::natural`] answers "what does this run want" ([`TextRoot`], from which `TextWrap`'s
//! min/max-content demands follow); [`TextSystem::measure`] answers "how big is it here"
//! ([`RunMeasure`] holding a [`ShapedText`]). Neither carries the other's fields, so a bounded
//! resolve can't pass for a wrapping floor it never scanned for.
//!
//! The slots are a measurement cache in front of the shaper's content-keyed one. A row answers
//! its run's root and last bounded extent without the shaper, even once the shaped buffer is
//! evicted, which is why it holds its own copy of the text to verify a request against. It also
//! [holds](TextShaper::hold) the keys it answers through, at most three: its root's and each
//! [`BoundSlot`]'s. A buffer that painted stays while a row holds it. A row that moves on gives the
//! old key up [demoted](TextShaper::supersede), which makes the shaped-buffer cache's probation
//! window reachable (`PROBATION_KEEP_FRAMES`) and so bounds a resize drag; one whose widget left
//! [releases](TextShaper::release) all three.
//!
//! A row is verified once per layout run ([`TextSystem::begin_run`]): a run asks each slot for
//! one text, its intrinsic query first and its measure after, so the second ask compares the key
//! alone. In steady state rows go unconsulted (the layout measure cache skips whole subtrees),
//! so the `text_shape/reuse_layer/*` bench (`src/text/bench.rs`) is an upper bound.

use crate::primitives::layout::offer;

use crate::primitives::identity::widget_id::{WidgetId, WidgetIdSet};
use crate::primitives::layout::align::HAlign;
use crate::text::extent::TextExtent;
use crate::text::key::{TextShapeKey, WrapBound};
use crate::text::request::TextShapeRequest;
use crate::text::root::TextRoot;
use crate::text::shaped_text::ShapedText;
use crate::text::shaper::TextShaper;
use crate::text::wrap::{TextWrap, WrapCommit, WrapFloor};
use rustc_hash::FxHashMap;

/// Both entry points take the run's unbounded request and derive every bounded key from it; a
/// pre-bounded one would key a row off the wrong identity, so it is asserted.
const UNBOUND_REQUEST: &str = "TextSystem entry points take an unbounded request";

/// Per-window text coordinator; shaped buffers and the font system are shared through
/// [`TextShaper`].
#[derive(Debug)]
pub(crate) struct TextSystem {
    shaper: TextShaper,
    /// One widget's rows always hold ordinals `0..k` (created in record order, removed
    /// only as a suffix or whole), so probing from 0 to the first miss finds them.
    entries: FxHashMap<TextRunSlot, TextReuseEntry>,
    shapes_buffers: bool,
    font_epoch: u32,
    /// The layout run now going, stamped on rows verified in it
    /// ([`TextReuseEntry::verified_in`]). Counts from 1, so a row stamped 0 is verified in none;
    /// a `u64` takes half a million years to wrap at a run a microsecond.
    run: u64,
}

/// How a run binds to the width layout offers it, read by [`TextSystem::measure`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunBinding {
    pub(crate) wrap: TextWrap,
    pub(crate) halign: HAlign,
    pub(crate) available_width: Option<f32>,
}

/// Per-window reuse-slot address of one text run. A hint, not an identity:
/// [`TextSystem::measure`] validates the stored key, so a stale slot costs one refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextRunSlot {
    pub(crate) widget_id: WidgetId,
    pub(crate) ordinal: u16,
}

impl TextSystem {
    pub(crate) fn new(shaper: TextShaper) -> Self {
        Self {
            shapes_buffers: shaper.shapes_buffers(),
            font_epoch: shaper.font_epoch(),
            shaper,
            entries: FxHashMap::default(),
            run: 0,
        }
    }

    pub(crate) const fn begin_run(&mut self) {
        self.run += 1;
    }

    /// Drops every reuse row when the font database has moved, reporting whether it did; the
    /// caller owes the layout measure cache the same. A font load changes a row's answer without
    /// changing its key (see [`TextShaper::font_epoch`]). Pulled once per layout run so
    /// `Assets::load_font` needs no window.
    pub(crate) fn sync_fonts(&mut self) -> bool {
        let epoch = self.shaper.font_epoch();
        if self.font_epoch == epoch {
            return false;
        }
        self.font_epoch = epoch;
        self.drop_rows();
        true
    }

    fn drop_rows(&mut self) {
        #[expect(
            clippy::iter_over_hash_type,
            reason = "each row gives up its own keys, so the order changes nothing"
        )]
        for (_, row) in self.entries.drain() {
            row.release(&self.shaper);
        }
    }

    /// Drops every row belonging to a widget that vanished.
    ///
    /// Keyed on the widget alone, never a per-frame `hot` bit: the wrap slot is the only record
    /// of which bounded key the row last answered, which [`Self::measure`] needs to
    /// [`supersede`](TextShaper::supersede) it. Rows go cold constantly (the measure cache skips
    /// steady subtrees), so a use-keyed sweep would leave the first frame of a drag nothing to
    /// demote.
    ///
    /// Closes the `FramePlan::FullRecord` frame, the only kind with a `removed` set. Does not
    /// advance the shared text clock (`FrameRuntime::tick_text_clock` does). Probes per removed
    /// widget instead of walking the table, whose cost is the session's peak.
    pub(crate) fn end_frame(&mut self, removed: &WidgetIdSet) {
        #[expect(
            clippy::iter_over_hash_type,
            reason = "each widget's rows are trimmed alone, so the order changes nothing"
        )]
        for &widget_id in removed {
            self.trim_rows(widget_id, 0);
        }
    }

    /// Drops the rows `widget_id` no longer records: ordinals `count` and up. Called only by
    /// the pass that just measured the widget; one the measure cache short-circuited keeps every
    /// row. Released, not [retired](TextReuseEntry::retire): a list that shrank may grow back, and
    /// demoting its buffers would cost a reshape.
    pub(crate) fn trim_rows(&mut self, widget_id: WidgetId, count: u16) {
        for ordinal in count..=u16::MAX {
            let Some(row) = self.entries.remove(&TextRunSlot { widget_id, ordinal }) else {
                return;
            };
            row.release(&self.shaper);
        }
    }

    /// The run as an intrinsic query sees it: its root, or the one line a truncating run of
    /// several shows of it where no width binds.
    #[inline]
    pub(crate) fn natural(
        &mut self,
        slot: TextRunSlot,
        request: TextShapeRequest<'_>,
        wrap_policy: TextWrap,
    ) -> TextRoot {
        debug_assert!(request.key.max_width().is_none(), "{UNBOUND_REQUEST}");
        let row = ReuseRow {
            slot,
            request,
            floor: wrap_policy.floor_scan(),
        };
        let entry = Self::refresh(&mut self.entries, &self.shaper, row, self.run);
        if !wrap_policy.truncates() {
            return entry.root;
        }
        match wrap_policy.commit(None, HAlign::Auto, || entry.root) {
            WrapCommit::Root { .. } => entry.root,
            WrapCommit::Bound(bound) => TextRoot {
                extent: entry.natural.resolve(&self.shaper, request, bound),
                intrinsic_min: None,
                single_line: true,
            },
        }
    }

    /// The run's extent at a committed width plus the key of the shaped buffer the renderer
    /// replays, as [`TextWrap::commit`] decides it from the reuse root.
    #[inline]
    pub(crate) fn measure(
        &mut self,
        slot: TextRunSlot,
        request: TextShapeRequest<'_>,
        binding: RunBinding,
    ) -> RunMeasure {
        debug_assert!(request.key.max_width().is_none(), "{UNBOUND_REQUEST}");
        let RunBinding {
            wrap: wrap_policy,
            halign,
            available_width,
        } = binding;
        if let Some(width) = available_width {
            debug_assert!(width.is_finite());
        }
        let Self {
            shaper,
            entries,
            shapes_buffers,
            font_epoch: _,
            run,
        } = self;
        let shapes_buffers = *shapes_buffers;
        let row = ReuseRow {
            slot,
            request,
            floor: wrap_policy.floor_scan(),
        };
        let entry = Self::refresh(entries, shaper, row, *run);
        if !wrap_policy.truncates() {
            entry.natural.supersede(shaper, request.key);
        }

        let stable_from_w = if wrap_policy.line_fit().is_some() {
            offer::AT_OFFER_ONLY
        } else {
            0.0
        };
        let bound = match wrap_policy.commit(available_width, halign, || entry.root) {
            WrapCommit::Root { extent } => {
                entry.wrap.supersede(shaper, request.key);
                let stable_from_w = if wrap_policy.truncates() {
                    // The fit test is monotone in width.
                    extent.size.w.min(available_width.unwrap_or(f32::INFINITY))
                } else {
                    stable_from_w
                };
                return RunMeasure {
                    shaped: shaped(shapes_buffers, request.key, extent),
                    stable_from_w,
                };
            }
            WrapCommit::Bound(bound) => bound,
        };
        // One slot for each question, as a layout run asks a truncating run both.
        let slot = if wrap_policy.truncates() && available_width.is_none() {
            &mut entry.natural
        } else {
            &mut entry.wrap
        };
        let extent = slot.resolve(shaper, request, bound);
        RunMeasure {
            shaped: shaped(shapes_buffers, request.key.with_bound(bound), extent),
            stable_from_w,
        }
    }

    /// The reuse row `row` names, reshaped if it answers a different run, as of layout run
    /// `run`. Takes the fields, not `&mut self`, so the row borrows only the map.
    fn refresh<'a>(
        entries: &'a mut FxHashMap<TextRunSlot, TextReuseEntry>,
        shaper: &TextShaper,
        row: ReuseRow<'_>,
        run: u64,
    ) -> &'a mut TextReuseEntry {
        let ReuseRow {
            slot,
            request,
            floor,
        } = row;
        let entry = entries.entry(slot).or_insert_with(|| {
            let root = shaper.root(request, floor);
            shaper.hold(request.key);
            TextReuseEntry {
                key: request.key,
                text: request.text.to_owned(),
                root,
                natural: BoundSlot::default(),
                wrap: BoundSlot::default(),
                verified_in: run,
            }
        });
        let verified = entry.verified_in == run && entry.key == request.key;
        debug_assert!(
            !verified || entry.text == request.text,
            "a layout run asks a slot for one text"
        );
        entry.verified_in = run;
        if !verified && !entry.answers(request) {
            entry.retire(shaper);
            shaper.hold(request.key);
            entry.key = request.key;
            entry.text.clear();
            entry.text.push_str(request.text);
            entry.root = shaper.root(request, floor);
        } else if floor == WrapFloor::Scan && entry.root.intrinsic_min.is_none() {
            entry.root = shaper.root(request, WrapFloor::Scan);
        }
        entry
    }
}

/// Pairs an extent with the buffer key the renderer resolves it through, derived from the
/// request so it can't drift; mono shapes no buffer, so it carries `None`.
#[inline]
fn shaped(shapes_buffers: bool, key: TextShapeKey, extent: TextExtent) -> ShapedText {
    ShapedText {
        extent,
        key: shapes_buffers.then_some(key),
    }
}

/// The reuse row [`TextSystem::refresh`] brings up to date. `floor` is a freshness axis beyond
/// the key: a row filled by a policy that skipped the floor scan would return a `None` floor, so
/// the shaper is asked again (backfilling from the resident buffer, no reshape).
#[derive(Clone, Copy, Debug)]
struct ReuseRow<'a> {
    slot: TextRunSlot,
    request: TextShapeRequest<'a>,
    floor: WrapFloor,
}

/// What [`TextSystem::measure`] answers: the run and the widths it answers the same under.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunMeasure {
    pub(crate) shaped: ShapedText,
    /// The least finite width from which `shaped` is the answer: zero for a policy that reads no
    /// offer, the root's width (or the offer, if less) for a truncating fit its text fits,
    /// [`offer::AT_OFFER_ONLY`] for a run cut or wrapped, or that a finite width would.
    pub(crate) stable_from_w: f32,
}

#[derive(Debug)]
struct TextReuseEntry {
    key: TextShapeKey,
    /// The text the row answers, which a request under the same key must match, as two texts can
    /// share a hash. Refilled in place, so a row allocates only for a longer text than it held.
    text: String,
    root: TextRoot,
    /// A truncating run's one line where no width binds it ([`TextSystem::natural`]).
    natural: BoundSlot,
    /// The run at the last width that bound it.
    wrap: BoundSlot,
    /// The layout run this row was last verified in ([`TextSystem::begin_run`]).
    verified_in: u64,
}

impl TextReuseEntry {
    /// Give up every key, as this row moves to another run.
    fn retire(&mut self, shaper: &TextShaper) {
        self.natural.supersede(shaper, self.key);
        self.wrap.supersede(shaper, self.key);
        shaper.supersede(self.key);
    }

    /// Give up every key, as this row's widget left.
    fn release(self, shaper: &TextShaper) {
        for BoundSlot(shape) in [self.natural, self.wrap] {
            if let Some(shape) = shape {
                shaper.release(self.key.with_bound(shape.bound));
            }
        }
        shaper.release(self.key);
    }

    fn answers(&self, request: TextShapeRequest<'_>) -> bool {
        self.key == request.key && self.text == request.text
    }
}

/// The last bounded shape a row answered one question with; `None` until it has. An `Option`, not a
/// reserved bound: an "empty" bound re-attached via [`TextShapeKey::with_bound`] becomes the row's
/// root key, and `supersede` would demote the unbounded probe a drag re-reads every frame.
#[derive(Debug, Default)]
struct BoundSlot(Option<BoundShape>);

#[derive(Clone, Copy, Debug)]
struct BoundShape {
    bound: WrapBound,
    extent: TextExtent,
}

impl BoundSlot {
    /// `request`'s extent at `bound`, from this slot where it holds that bound, else shaped, with
    /// the key it held before given up.
    fn resolve(
        &mut self,
        shaper: &TextShaper,
        request: TextShapeRequest<'_>,
        bound: WrapBound,
    ) -> TextExtent {
        if let Some(shape) = self.0.filter(|shape| shape.bound == bound) {
            return shape.extent;
        }
        let bounded = request.with_bound(bound);
        let extent = shaper.resolve(bounded);
        shaper.hold(bounded.key);
        self.supersede(shaper, request.key);
        self.0 = Some(BoundShape { bound, extent });
        extent
    }

    /// Gives up the shape of the row under `key`, as the row moves on from it.
    fn supersede(&mut self, shaper: &TextShaper, key: TextShapeKey) {
        if let Some(shape) = self.0.take() {
            shaper.supersede(key.with_bound(shape.bound));
        }
    }
}

impl Drop for TextSystem {
    fn drop(&mut self) {
        self.drop_rows();
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::text::request::test_internals::TestShape;
    use crate::text::root::test_internals::TestMeasure;
    use crate::text::shaper::TextShaper;
    use crate::text::system::{RunBinding, TextRunSlot, TextSystem};
    use crate::text::wrap::TextWrap;

    impl TextSystem {
        /// Over the mono-fallback shaper; named, not `Default`, because mono is a choice.
        pub(crate) fn mono() -> Self {
            Self::new(TextShaper::test_mono())
        }

        pub(crate) fn cosmic() -> Self {
            Self::new(TextShaper::new())
        }

        /// Both entry points against one slot, as a frame drives them; the root call
        /// leaves the row fresh, so dispatch count equals [`TextSystem::measure`] alone.
        pub(crate) fn shape_run(
            &mut self,
            slot: TextRunSlot,
            text: &str,
            shape: TestShape,
            wrap_policy: TextWrap,
        ) -> TestMeasure {
            let request = shape.unbounded_request_in(&self.shaper().family_keys(), text);
            let root = self.natural(slot, request, wrap_policy);
            let shaped = self.measure(
                slot,
                request,
                RunBinding {
                    wrap: wrap_policy,
                    halign: shape.halign,
                    available_width: shape.max_width,
                },
            );
            TestMeasure {
                size: shaped.shaped.extent.size,
                key: shaped.shaped.key,
                intrinsic_min: root.intrinsic_min,
            }
        }

        pub(crate) fn has_entry(&self, widget_id: WidgetId, ordinal: u16) -> bool {
            self.entries
                .contains_key(&TextRunSlot { widget_id, ordinal })
        }

        pub(crate) fn entry_count(&self) -> usize {
            self.entries.len()
        }

        pub(crate) fn shaper(&self) -> &TextShaper {
            &self.shaper
        }
    }
}
