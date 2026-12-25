//! [`LoopNext`]: what the event loop does once it has nothing left to handle.

use std::time::Instant;
use winit::event_loop::{ActiveEventLoop, ControlFlow};

/// What the event loop does after `about_to_wait`, the one value that callback computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LoopNext {
    /// End the loop.
    Exit,
    /// Come back at once.
    Again,
    /// Wait for an event, until then at the latest.
    Until(Instant),
    /// Wait for an event.
    Wait,
}

impl LoopNext {
    /// [`Self::Exit`] polls: winit's Windows loop waits by the control flow once more before it
    /// reads the exit, so an idle app's `Wait` would keep it from ever ending.
    pub(super) const fn control_flow(self) -> ControlFlow {
        match self {
            Self::Exit | Self::Again => ControlFlow::Poll,
            Self::Until(at) => ControlFlow::WaitUntil(at),
            Self::Wait => ControlFlow::Wait,
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the one exit of the loop, behind the control flow that lets it end"
    )]
    pub(super) fn apply(self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(self.control_flow());
        if self == Self::Exit {
            event_loop.exit();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::host::winit::loop_next::LoopNext;
    use std::time::Instant;
    use winit::event_loop::ControlFlow;

    #[test]
    fn an_exit_polls_and_only_a_wait_blocks() {
        let at = Instant::now();
        for (next, flow) in [
            (LoopNext::Exit, ControlFlow::Poll),
            (LoopNext::Again, ControlFlow::Poll),
            (LoopNext::Until(at), ControlFlow::WaitUntil(at)),
            (LoopNext::Wait, ControlFlow::Wait),
        ] {
            assert_eq!(next.control_flow(), flow, "{next:?}");
        }
    }
}
