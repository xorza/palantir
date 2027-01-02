//! [`PaintedView`]: one GPU view and the painter it shows, the painter's type erased.

#![expect(
    clippy::disallowed_methods,
    reason = "an app picks the types of its painters, and one window shows views of several"
)]

use std::any::Any;
use std::fmt;
use std::rc::Rc;

use crate::common::tracy;
use crate::gpu_paint::GpuPaint;
use crate::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
use crate::gpu_paint::gpu_init_ctx::GpuInitCtx;
use crate::gpu_paint::gpu_painter::{GpuPainter, Painter, PainterCell};
use crate::gpu_paint::on_device::OnDevice;

/// One view of a painter of any type.
pub trait ViewPaint: Any {
    /// Paint the view into the target of `frame`, after what its painter and it lack on that device
    /// is made.
    fn paint(&mut self, init: &GpuInitCtx<'_>, frame: &mut GpuFrameCtx<'_>);
}

impl fmt::Debug for dyn ViewPaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ViewPaint")
    }
}

pub(super) struct PaintedView<P: GpuPaint> {
    painter: Rc<PainterCell<P>>,
    params: P::Params,
    /// The painter's revision at the view's last record.
    revision: u64,
    view: Option<OnDevice<P::View>>,
}

impl<P: GpuPaint> PaintedView<P> {
    pub(super) fn new(painter: &GpuPainter<P>, params: P::Params) -> Self {
        let painter = Rc::clone(painter.cell());
        Self {
            revision: painter.revision(),
            painter,
            params,
            view: None,
        }
    }

    /// `view` as a view of `painter`, `None` for one of another.
    pub(super) fn of<'a>(
        view: &'a mut dyn ViewPaint,
        painter: &GpuPainter<P>,
    ) -> Option<&'a mut Self> {
        let view: &mut dyn Any = view;
        view.downcast_mut::<Self>()
            .filter(|view| Rc::ptr_eq(&view.painter, painter.cell()))
    }

    /// Take the record's `params`. Whether the view shows something else than at its last record:
    /// other params, or an edited painter.
    pub(super) fn update(&mut self, params: P::Params) -> bool {
        let revision = self.painter.revision();
        if self.params == params && self.revision == revision {
            return false;
        }
        self.params = params;
        self.revision = revision;
        true
    }
}

impl<P: GpuPaint> ViewPaint for PaintedView<P> {
    fn paint(&mut self, init: &GpuInitCtx<'_>, frame: &mut GpuFrameCtx<'_>) {
        let mut held = self.painter.held.borrow_mut();
        let Painter { paint, shared } = &mut *held;
        let shared = OnDevice::of(shared, frame.device, || {
            tracy::zone!("GpuPaint::init");
            paint.init(init)
        });
        let view = OnDevice::of(&mut self.view, frame.device, P::View::default);
        tracy::zone!("GpuPaint::paint");
        paint.paint(shared, view, &self.params, frame);
    }
}
