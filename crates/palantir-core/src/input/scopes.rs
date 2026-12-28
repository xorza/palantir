//! Input-scope resolution: who owns a key this pass. Derived state is rebuilt once per pass by
//! [`Scopes::resolve`], so grants don't depend on record position and [`Scopes::grant`] and
//! [`Scopes::reader`] are cheap ([`ReaderMemo`] spares repeat scans).

use crate::cascade::Cascade;
use crate::cascade::cascade_key::CascadeKey;
use crate::cascade::rows::scope_row::ScopeRow;
use crate::common::counters::TestOnly;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyClass;
use crate::scene::plane::Plane;

/// This pass's resolved scope routing.
///
/// **Order is load-bearing.** The cascade appends scopes in pre-order, so ancestor chains land
/// outermost-first: [`Self::path`] needs no sort and "innermost" is `rfind`. [`Self::resolve`]
/// debug-asserts it.
///
/// A pass routes by the state it started with: a focus move takes effect at the next `resolve`.
#[derive(Debug, Default)]
pub struct Scopes {
    /// Scopes enclosing the focused widget within [`Self::active_plane`], **outermost first**;
    /// empty when nothing focused sits there.
    path: Vec<ScopeRow>,
    /// The cascade's scopes, copied once per resolve.
    live: Vec<ScopeRow>,
    /// The plane keys route on: the focused widget's, unless an overlay's claim sits above it
    /// ([`Self::blocking_plane`]); with nothing focused, the claim's, else the lowest plane
    /// declaring a scope. A widget's own scope on a higher plane raises nothing.
    active_plane: Option<Plane>,
    /// The topmost plane an overlay claims ([`ScopeRow::blocks_below`]); it cuts off every plane
    /// beneath, on keyboard and pointer.
    blocking_plane: Option<Plane>,
    outermost: Option<WidgetId>,
    reader_memo: Option<ReaderMemo>,
    resolved_for: Option<ResolvedFor>,
    rebuilds: TestOnly<u32>,
}

#[derive(Copy, Clone, Debug)]
struct ResolvedFor {
    focused: Option<WidgetId>,
    cascade: CascadeKey,
}

/// The scope [`Scopes::reader`] last answered for. An app polls its chord table from one record
/// position, so one entry makes the rest a `WidgetId` compare; [`Scopes::resolve`] clears it.
#[derive(Copy, Clone, Debug)]
struct ReaderMemo {
    parent: WidgetId,
    scope: Option<WidgetId>,
}

impl Scopes {
    /// Rebuilds the pass's routing from `focused` and the cascade. A steady frame keeps the last
    /// routing if the focus is the same and the cascade keeps its structural tables
    /// ([`CascadeKey::same_structure`]).
    pub(super) fn resolve(&mut self, focused: Option<WidgetId>, cascade: &Cascade) {
        if let (Some(last), Some(key)) = (self.resolved_for, cascade.key)
            && last.focused == focused
            && last.cascade.same_structure(&key)
        {
            return;
        }
        self.resolved_for = cascade.key.map(|cascade| ResolvedFor { focused, cascade });
        self.rebuilds.edit(|count| *count += 1);
        self.path.clear();
        self.reader_memo = None;
        self.live.clear();
        self.live.extend_from_slice(&cascade.scopes);
        let blocking = self
            .live
            .iter()
            .filter(|row| row.blocks_below)
            .map(|row| row.plane)
            .max();
        let focus_plane = focused
            .and_then(|id| cascade.endpoint(id))
            .map(|at| at.plane)
            .filter(|&plane| blocking.is_none_or(|blocking| plane >= blocking));
        self.blocking_plane = blocking;
        self.active_plane = focus_plane
            .or(blocking)
            .or_else(|| self.live.iter().map(|row| row.plane).min());
        if let Some(blocking) = blocking {
            debug_assert!(
                self.active_plane.is_some_and(|active| active >= blocking),
                "keys route on a plane a claim silences",
            );
        }
        if let Some(active) = self.active_plane {
            if let Some(anchor) = focused {
                self.path.extend(
                    self.live
                        .iter()
                        .filter(|row| row.plane == active && cascade.is_within(anchor, row.id)),
                );
            }
            // **Outermost, not last-recorded**, else an app root's accelerators would resolve as
            // the nested focused text field. Subtrees are contiguous in pre-order, so a row inside
            // the standing root is skipped and the first outside opens the next root; between
            // sibling overlays the last recorded wins.
            self.outermost = self.live.iter().filter(|row| row.plane == active).fold(
                None,
                |root, row| match root {
                    Some(id) if cascade.is_within(row.id, id) => Some(id),
                    _ => Some(row.id),
                },
            );
        } else {
            self.outermost = None;
        }
        debug_assert!(
            self.path
                .windows(2)
                .all(|pair| cascade.is_within(pair[1].id, pair[0].id)),
            "scope path must be outermost-first — `grant` reads it as pre-order",
        );
    }

    /// Whether an overlay's claim cuts `reader`'s plane off both streams (strictly below, so its
    /// own body keeps reading).
    pub(super) fn silences(&self, reader: Plane) -> bool {
        self.blocking_plane
            .is_some_and(|blocking| blocking > reader)
    }

    /// Whether a scope on the focused widget's path takes `class`: a claim, not the outermost
    /// fallback of [`Self::grant`].
    pub(super) fn path_takes(&self, class: KeyClass) -> bool {
        self.path.iter().any(|row| row.filter.takes(class))
    }

    /// Whether a press of `class` that has text types it where the focus is, as in a field, or
    /// acts, as a Space on a button: whether the innermost scope of the path that takes `class` takes
    /// text. `None` where none takes `class`. For a press between two passes, which the next one
    /// routes, so [`Self::resolve`] comes first.
    pub(super) fn types(&self, class: KeyClass) -> Option<bool> {
        self.path
            .iter()
            .rfind(|row| row.filter.takes(class))
            .map(|row| row.filter.takes(KeyClass::Text))
    }

    /// [`Self::path_takes`] over only the scopes strictly inside `ancestor`.
    pub(super) fn path_takes_within(
        &self,
        class: KeyClass,
        ancestor: WidgetId,
        cascade: &Cascade,
    ) -> bool {
        self.path.iter().any(|row| {
            row.id != ancestor && cascade.is_within(row.id, ancestor) && row.filter.takes(class)
        })
    }

    /// The scope a press of `class` is granted to: the innermost on the path whose filter takes
    /// it, else the plane's outermost.
    fn grant(&self, class: KeyClass) -> Option<WidgetId> {
        self.taker(class).or(self.outermost)
    }

    /// The innermost scope on the path whose filter takes `class`.
    fn taker(&self, class: KeyClass) -> Option<WidgetId> {
        self.path
            .iter()
            .rfind(|row| row.filter.takes(class))
            .map(|row| row.id)
    }

    /// Whether a press of `class` is for `owner` itself: an overlay's own, which takes what no
    /// scope in it does, or one its filter takes, with the focus in it as `focused` says. False for
    /// a scope the cascade does not hold yet, which [`Self::reader`] would answer as what is around
    /// it. Refused: the outermost fallback for every owner, which hands a field each accelerator it
    /// leaves alone, and types into one no one entered.
    pub(super) fn grants(&self, class: KeyClass, owner: WidgetId, focused: bool) -> bool {
        if self.is_overlay(owner) {
            self.grant(class) == Some(owner)
        } else {
            focused && self.taker(class) == Some(owner)
        }
    }

    /// Whether `id` is a live scope that claims its plane from those below, as an overlay does.
    pub(super) fn is_overlay(&self, id: WidgetId) -> bool {
        self.live.iter().any(|row| row.id == id && row.blocks_below)
    }

    /// The overlay that blocks: the root the last claim on the blocking plane sits in.
    pub(super) fn blocking_root(&self, cascade: &Cascade) -> Option<WidgetId> {
        let blocking = self.blocking_plane?;
        let claim = self
            .live
            .iter()
            .rfind(|row| row.blocks_below && row.plane == blocking)?;
        cascade.root_of(claim.id).map(|root| root.id)
    }

    /// Whether a press of `class` reaches a read that speaks for `reader` ([`Self::reader`]): the
    /// scope it is granted to, or, outside every scope, a press no scope on the path claims. A
    /// read outside the outermost scope is not inside it, so an app with no scope of its own does
    /// not read the Enter its focused button takes.
    pub(super) fn reaches(&self, class: KeyClass, reader: Option<WidgetId>) -> bool {
        match reader {
            Some(_) => self.grant(class) == reader,
            None => !self.path_takes(class),
        }
    }

    /// The innermost scope on the active plane around a read at `parent`, or `None` outside every
    /// scope. Not "silenced" (see [`Self::silences`]).
    pub(super) fn reader(
        &mut self,
        parent: Option<WidgetId>,
        cascade: &Cascade,
    ) -> Option<WidgetId> {
        let active = self.active_plane?;
        let parent = parent?;
        if let Some(memo) = self.reader_memo
            && memo.parent == parent
        {
            return memo.scope;
        }
        let scope = self
            .live
            .iter()
            .rfind(|row| row.plane == active && cascade.is_within(parent, row.id))
            .map(|row| row.id);
        self.reader_memo = Some(ReaderMemo { parent, scope });
        scope
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::input::scopes::Scopes;

    impl Scopes {
        pub const fn rebuilds(&self) -> u32 {
            *self.rebuilds.get()
        }
    }
}
