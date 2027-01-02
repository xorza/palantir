//! [`OnDevice`]: a value that lives on one device.

/// A value made on a device, and made again on another: a host attaches a new one after a loss.
pub(super) struct OnDevice<T> {
    device: wgpu::Device,
    value: T,
}

impl<T> OnDevice<T> {
    /// The value `slot` holds on `device`. One of another device goes first, and `make` makes this
    /// one's.
    pub(super) fn of<'a>(
        slot: &'a mut Option<Self>,
        device: &wgpu::Device,
        make: impl FnOnce() -> T,
    ) -> &'a mut T {
        if slot.as_ref().is_some_and(|held| held.device != *device) {
            *slot = None;
        }
        let held = slot.get_or_insert_with(|| Self {
            device: device.clone(),
            value: make(),
        });
        &mut held.value
    }
}
