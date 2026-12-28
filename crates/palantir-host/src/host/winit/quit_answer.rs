//! [`QuitAnswer`]: what the app says to the system's request to quit it, as a sign-out makes one,
//! and [`QuitReply`], which takes it back.

use std::fmt;

/// Whether the app goes, once every window was asked to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuitAnswer {
    /// Every window closes.
    Quits,
    /// The app kept a window open ([`Ui::on_close_request`](palantir_core::Ui::on_close_request)).
    KeepsOpen,
}

/// Where the answer to one request goes, once: a reply dropped unanswered, as where the host is
/// gone and nothing is left to hold the system for, answers [`QuitAnswer::Quits`].
pub(crate) struct QuitReply(Option<Box<dyn FnOnce(QuitAnswer) + Send>>);

impl QuitReply {
    pub(super) fn new(take: impl FnOnce(QuitAnswer) + Send + 'static) -> Self {
        Self(Some(Box::new(take)))
    }

    pub(super) fn give(mut self, answer: QuitAnswer) {
        self.settle(answer);
    }

    fn settle(&mut self, answer: QuitAnswer) {
        if let Some(take) = self.0.take() {
            take(answer);
        }
    }
}

impl Drop for QuitReply {
    fn drop(&mut self) {
        self.settle(QuitAnswer::Quits);
    }
}

impl fmt::Debug for QuitReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QuitReply").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};

    /// A reply answers once: what it is given, or that the app quits where it drops unanswered.
    #[test]
    fn a_reply_answers_once() {
        let answers = |settle: fn(QuitReply)| {
            let (sent, answers) = mpsc::channel();
            settle(QuitReply::new(move |answer| sent.send(answer).unwrap()));
            answers.into_iter().collect::<Vec<_>>()
        };
        assert_eq!(
            answers(|reply| reply.give(QuitAnswer::KeepsOpen)),
            [QuitAnswer::KeepsOpen]
        );
        assert_eq!(
            answers(|reply| reply.give(QuitAnswer::Quits)),
            [QuitAnswer::Quits]
        );
        assert_eq!(answers(drop), [QuitAnswer::Quits]);
    }
}
