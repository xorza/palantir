//! The shared handle to an app's `GpuPaint` callback.

use crate::device::gpu_paint::GpuPaint;
use std::cell::{RefCell, RefMut};
use std::fmt;
use std::rc::Rc;

/// The app's `GpuPaint` callback on its way to the backend. A wrapper so structs carrying it keep
/// `derive(Debug)`; clone is an `Rc` bump.
#[derive(Clone)]
pub struct GpuPaintRef(Rc<RefCell<dyn GpuPaint>>);

#[doc(hidden)]
impl GpuPaintRef {
    pub fn new(paint: Rc<RefCell<dyn GpuPaint>>) -> Self {
        Self(paint)
    }

    /// # Panics
    ///
    /// While the callback is borrowed already, as it is inside its own run.
    pub fn borrow_mut(&self) -> RefMut<'_, dyn GpuPaint> {
        self.0.borrow_mut()
    }
}

impl fmt::Debug for GpuPaintRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GpuPaint")
    }
}

impl PartialEq for GpuPaintRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::device::gpu_paint::GpuPaint;
    use crate::device::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
    use crate::device::gpu_paint::gpu_paint_ref::GpuPaintRef;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug)]
    pub struct NoopPaint;

    impl GpuPaint for NoopPaint {
        fn paint(&mut self, _ctx: &mut GpuFrameCtx<'_>) {}
    }

    impl GpuPaintRef {
        pub fn noop() -> Self {
            Self(Rc::new(RefCell::new(NoopPaint)))
        }
    }
}
