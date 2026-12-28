//! [`PresentStrategy`]: how a window's frames reach its target.

/// How a window's frames reach its target, chosen per host at construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum PresentStrategy {
    /// Prior contents can't be relied on (screenshots, visual harness): every frame
    /// renders into the backbuffer and copies out.
    BackbufferCopy,
    /// A swapchain, whose images hold nothing, and the host owns skip frames: each frame takes
    /// the cheaper of a direct whole repaint and a partial one through the backbuffer
    /// (`PresentFacts::path`).
    #[cfg_attr(
        not(any(feature = "winit", feature = "internals")),
        expect(
            dead_code,
            reason = "the winit host and the `internals` hosts that present as it build it"
        )
    )]
    DirectAdaptive,
    /// One texture that keeps its pixels between frames: a painted frame paints into it, a
    /// partial one loading what it holds, and a still frame presents nothing. A frame that takes
    /// a screenshot, or a partial one that cannot keep the target's pixels as they are
    /// (`WindowFrames::loses_kept_pixels`), paints through the backbuffer.
    Retained,
}
