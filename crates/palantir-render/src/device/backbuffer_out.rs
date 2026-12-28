//! How a frame painted in the backbuffer reaches a target that takes a copy, which decides what a
//! partial frame's last step costs.

use crate::device::apple_gpu;

/// How `Backbuffer::present_onto`
/// puts the backbuffer on a target that takes a copy as well as a draw. A target that takes no
/// copy, a GLES swapchain image, always takes the draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackbufferOut {
    /// A texture copy: the immediate-mode GPUs, on which the draw costs more. Partial frames
    /// through the draw against the copy: a mobile AMD iGPU under Windows +8 to +10 %, a high-end
    /// NVIDIA GPU +4 to +5 %, a handheld's RADV +0.3 to +2.6 %.
    Copy,
    /// A full-screen draw in a pass that clears the target: Apple's GPUs, whose pass writes the
    /// target from its tiles where the copy reads it through another engine. On the Apple laptop
    /// the draw takes 2 to 6 % off the partial frames that capture a backdrop
    /// (`backdrop_frame/gpu/blur/sliding` −6.2 %, `glass/under` −4.5 %) and leaves the rest within
    /// 1 %.
    Draw,
}

impl BackbufferOut {
    /// The draw on an Apple GPU, the copy elsewhere.
    /// Refused: the draw on every device whose transient attachments save memory, the other tilers
    /// among them, which nobody measured.
    pub(crate) fn of(info: &wgpu::AdapterInfo) -> Self {
        if apple_gpu::is_apple_gpu(info) {
            Self::Draw
        } else {
            Self::Copy
        }
    }
}
