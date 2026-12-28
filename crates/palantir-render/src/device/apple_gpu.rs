//! Whether a device is an Apple GPU, for the decisions its tile memory settles.

/// Whether `info` describes an Apple GPU: Metal with memoryless storage, which an Intel or AMD GPU
/// in a Mac lacks.
pub(crate) fn is_apple_gpu(info: &wgpu::AdapterInfo) -> bool {
    info.backend == wgpu::Backend::Metal && info.transient_saves_memory == Some(true)
}

#[cfg(test)]
mod tests {
    use crate::device::backbuffer_out::BackbufferOut;
    use crate::device::hidden_fragments::HiddenFragments;

    /// Metal with memoryless storage (an Apple GPU) draws the backbuffer out and drops hidden
    /// fragments; Metal without it (an Intel or AMD GPU in a Mac) copies and shades them, as does
    /// every other backend, a Vulkan device with transient attachments included.
    #[test]
    fn an_apple_gpu_draws_the_backbuffer_out_and_drops_hidden_fragments() {
        let apple = (BackbufferOut::Draw, HiddenFragments::Dropped);
        let other = (BackbufferOut::Copy, HiddenFragments::Shaded);
        for (backend, transient, want) in [
            (wgpu::Backend::Metal, Some(true), apple),
            (wgpu::Backend::Metal, Some(false), other),
            (wgpu::Backend::Metal, None, other),
            (wgpu::Backend::Vulkan, Some(true), other),
            (wgpu::Backend::Vulkan, None, other),
            (wgpu::Backend::Gl, Some(true), other),
        ] {
            let info = wgpu::AdapterInfo {
                transient_saves_memory: transient,
                ..wgpu::AdapterInfo::new(wgpu::DeviceType::IntegratedGpu, backend)
            };
            assert_eq!(
                (BackbufferOut::of(&info), HiddenFragments::of(&info)),
                want,
                "{backend:?} {transient:?}"
            );
        }
    }
}
