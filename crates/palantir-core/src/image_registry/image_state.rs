//! [`ImageState`]: whether the device holds a registered image, and why not.

/// Where a registered image stands on the device attached now, which a lost device's successor
/// starts with none of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageState {
    /// The device holds it whole, so it paints. Always so for a recorder with no device.
    Ready,
    /// It [streams](crate::Assets::stream_image): bands are still to land, with nothing for the app
    /// to do. A device lost meanwhile starts it again on the next.
    Streaming,
    /// A lost device took it: [`Assets::update_image`](crate::Assets::update_image) brings it back.
    Lost,
    /// A lost device took it, and the one attached now takes no texture of its size: the app loads
    /// a smaller one, or none.
    TooLarge,
}
