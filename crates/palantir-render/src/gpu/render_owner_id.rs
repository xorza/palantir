//! Stable identity of one window's submitted render stream.

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RenderOwnerId(u64);

/// The source of one host's [`RenderOwnerId`]s, held by the host's `HostCpu`, which opens all
/// its windows: the ids scope that host's backend, which serves them all.
#[derive(Debug, Default)]
pub struct RenderOwners {
    next: u64,
}

#[doc(hidden)]
impl RenderOwners {
    pub const fn reserve(&mut self) -> RenderOwnerId {
        let id = self.next;
        self.next += 1;
        RenderOwnerId(id)
    }
}
