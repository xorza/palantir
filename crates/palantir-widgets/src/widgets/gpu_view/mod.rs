//! The escape hatch to raw `wgpu`: a widget whose rect an app paints itself,
//! into a texture the encoder composites like any image.

use std::fmt;

use palantir_core::widget::{ConfigureDefaults, Leaf, Recorder, Widget};
use palantir_core::{Configure, GpuPaint, GpuPainter, Response, Sizing};

/// A widget that renders raw `wgpu` content into its rect. An app implements [`GpuPaint`] on its
/// scene and keeps it in a [`GpuPainter`], which holds what the scene built on the device once for
/// every view of it; each view takes [`GpuPaint::Params`] of its own, as a camera. The framework
/// paints it into an off-screen texture sized to the composed physical rect (uniformly downsampled
/// at the device texture cap) and composites that through the image pipeline, so the view clips,
/// rounds and z-orders like any widget.
///
/// It paints where its params moved, the app edited the painter, its size or scale changed or a
/// font loaded. Any other frame leaves its pixels alone.
///
/// ```
/// # use palantir_core::{Assets, Configure, GpuFrameCtx, GpuInitCtx, GpuPaint, GpuPainter, Sizing, Ui};
/// # use palantir_widgets::GpuView;
/// # struct Scene { vertices: Vec<[f32; 3]> }
/// # #[derive(Clone, Copy, PartialEq)]
/// # struct Camera { eye: [f32; 3] }
/// # impl GpuPaint for Scene {
/// #     type Params = Camera;
/// #     type Shared = ();
/// #     type View = ();
/// #     fn init(&mut self, _: &GpuInitCtx<'_>) {}
/// #     fn paint(&mut self, (): &mut (), (): &mut (), _: &Camera, _: &mut GpuFrameCtx<'_>) {}
/// # }
/// struct App {
///     scene: GpuPainter<Scene>,
///     cameras: [Camera; 2],
/// }
///
/// # impl App {
/// # fn new(mut assets: Assets) -> Self {
/// # let scene = Scene { vertices: vec![[0.0; 3]] };
/// # let cameras = [Camera { eye: [0.0; 3] }; 2];
/// // as the host builds the app
/// App { scene: assets.load_painter(scene), cameras }
/// # }
/// # fn update(&mut self) {
/// // in `update`: both views paint again
/// self.scene.edit().vertices[0] = [1.0, 0.0, 0.0];
/// # }
/// # fn record<A>(&self, ui: &mut Ui<A>) {
/// // in `record`: a view whose camera moved paints again
/// for (i, camera) in self.cameras.iter().enumerate() {
///     GpuView::new(&self.scene, *camera)
///         .id_salt(i)
///         .size(Sizing::FILL)
///         .show(ui);
/// }
/// # }
/// # }
/// ```
///
/// Fills its parent on both axes by default (no intrinsic size); override via
/// [`Configure`]. Doesn't sense by default; opt in with [`Configure::sense`] to
/// drive interaction from the returned [`Response`].
#[must_use = "a widget records nothing until `show`"]
pub struct GpuView<'a, P: GpuPaint> {
    widget: Widget,
    painter: &'a GpuPainter<P>,
    params: P::Params,
}

impl<'a, P: GpuPaint> GpuView<'a, P> {
    /// A view of `painter` that shows `params`.
    #[track_caller]
    pub fn new(painter: &'a GpuPainter<P>, params: P::Params) -> Self {
        Self {
            widget: Widget::new(),
            painter,
            params,
        }
    }

    /// Record the view. One that moves on its own takes the next step as its params and asks for
    /// the frame that shows it, by [`Recorder::request_repaint`].
    ///
    /// # Panics
    ///
    /// When the [`Assets`](palantir_core::Assets) of another host loaded the painter.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        let Self {
            mut widget,
            painter,
            params,
        } = self;
        widget.configure().default_size(Sizing::FILL);
        widget.show(ui, None, Leaf, |ui| ui.gpu_view(painter, params))
    }
}

/// Without its params, which need not be `Debug`.
impl<P: GpuPaint> fmt::Debug for GpuView<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuView")
            .field("widget", &self.widget)
            .field("painter", self.painter)
            .finish_non_exhaustive()
    }
}

impl<P: GpuPaint> Configure for GpuView<'_, P> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
