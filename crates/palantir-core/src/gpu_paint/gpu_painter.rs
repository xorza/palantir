//! [`GpuPainter`]: the app's handle on what paints its GPU views.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::fmt;
use std::rc::Rc;

use crate::common::content_epoch::ContentEpoch;
use crate::gpu_paint::GpuPaint;
use crate::gpu_paint::on_device::OnDevice;

/// A [`GpuPaint`] and what it built on the device, once for however many views show it, from
/// [`Assets::load_painter`](crate::Assets::load_painter). Lend it to a `GpuView` in each record.
///
/// No `Clone`, so the app that holds it alone edits it, and only where it is `&mut`: in
/// [`App::update`](crate::App::update), never in a record.
#[must_use = "the views show what the handle edits, so the app keeps it"]
pub struct GpuPainter<P: GpuPaint> {
    cell: Rc<PainterCell<P>>,
    epoch: ContentEpoch,
}

/// The painter as its handle and its views share it: a view paints after `record` has returned,
/// when the app is no longer borrowed. The handle edits in `update` and the host alone paints, so
/// the two borrows never meet.
pub(super) struct PainterCell<P: GpuPaint> {
    pub(super) held: RefCell<Painter<P>>,
    /// Counts the edits.
    revision: Cell<u64>,
}

/// The app's half of a painter and the device's.
pub(super) struct Painter<P: GpuPaint> {
    pub(super) paint: P,
    pub(super) shared: Option<OnDevice<P::Shared>>,
}

impl<P: GpuPaint> GpuPainter<P> {
    pub(crate) fn new(paint: P, epoch: ContentEpoch) -> Self {
        Self {
            cell: Rc::new(PainterCell {
                held: RefCell::new(Painter {
                    paint,
                    shared: None,
                }),
                revision: Cell::new(0),
            }),
            epoch,
        }
    }

    /// The app's half, to read.
    pub fn read(&self) -> Ref<'_, P> {
        Ref::map(self.cell.held.borrow(), |held| &held.paint)
    }

    /// The app's half, to change: every view of it paints again, in every window. Each window runs
    /// another frame for it, as for an updated image, so what moves in every frame, a camera or a
    /// clock, goes into [`GpuPaint::Params`] instead.
    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "an edit wants the painter to itself, so a record, which reads the app, has none"
    )]
    pub fn edit(&mut self) -> RefMut<'_, P> {
        self.cell.revision.set(self.cell.revision.get() + 1);
        self.epoch.advance();
        RefMut::map(self.cell.held.borrow_mut(), |held| &mut held.paint)
    }

    /// Whether the host of `epoch` loaded it.
    pub(crate) fn is_of(&self, epoch: &ContentEpoch) -> bool {
        self.epoch.is_of(epoch)
    }

    pub(super) const fn cell(&self) -> &Rc<PainterCell<P>> {
        &self.cell
    }
}

impl<P: GpuPaint> PainterCell<P> {
    pub(super) const fn revision(&self) -> u64 {
        self.revision.get()
    }
}

/// Without the painter, which need not be `Debug`.
impl<P: GpuPaint> fmt::Debug for GpuPainter<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuPainter")
            .field("revision", &self.cell.revision())
            .finish_non_exhaustive()
    }
}
