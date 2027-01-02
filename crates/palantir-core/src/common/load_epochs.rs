//! [`LoadEpochs`]: what tells a host that a font or an effect was loaded.

/// How many font and effect loads the host's shaper and registry took. A host that reads another
/// count than it last read has every window follow the load. Refused: a signal the shaper and the
/// registry raise, a second source beside the epochs a frame's baseline reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadEpochs {
    pub font: u32,
    pub effect: u32,
}
