//! [`EditSession`]: whether a field is in an edit session, and the commit the session owes.

use crate::widgets::text_edit::edit_end::EditEnd;

/// Whether the field is in a session, and what the session owes: the one copy.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct EditSession {
    /// The frame makes a gap read as no session, for a field its caller stops recording without
    /// saying so.
    last: SessionPass,
    /// The session has an uncommitted result; stops a blur after Enter committing twice.
    commit_pending: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct SessionPass {
    held: bool,
    frame: u64,
}

/// What one pass tells the session.
#[derive(Clone, Copy, Debug)]
pub(super) struct SessionInput {
    pub(super) frame: u64,
    /// The field holds the focus, or its own menu is open.
    pub(super) held: bool,
    pub(super) disabled: bool,
    pub(super) changed: bool,
    pub(super) ended: Option<EditEnd>,
}

/// The edges one pass crossed, and whether it commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SessionOutcome {
    pub(super) gained: bool,
    pub(super) lost: bool,
    pub(super) committed: bool,
}

impl EditSession {
    /// Whether the field's pass on the record frame before `frame` ended in a session; one that
    /// did not record then was in none. The input pass needs it before this frame's session is
    /// final.
    pub(super) const fn was_held(&self, frame: u64) -> bool {
        let SessionPass { held, frame: at } = self.last;
        // A second pass of one frame reads the first's.
        held && (at == frame || at + 1 == frame)
    }

    /// Roll onto `pass`. A session commits once: on Enter, or on the blur of one that began or
    /// changed since its last commit; never on Escape or where the field is disabled.
    pub(super) const fn roll(&mut self, pass: SessionInput) -> SessionOutcome {
        let SessionInput {
            frame,
            held,
            disabled,
            changed,
            ended,
        } = pass;
        let was = self.was_held(frame);
        self.last = SessionPass { held, frame };
        let gained = held && !was;
        let lost = was && !held;
        let dropped = disabled || matches!(ended, Some(EditEnd::Canceled));
        let pending = !dropped && (self.commit_pending || gained || changed);
        let submitted = !dropped && matches!(ended, Some(EditEnd::Submitted));
        let committed = submitted || (lost && pending);
        self.commit_pending = pending && !committed && !lost;
        SessionOutcome {
            gained,
            lost,
            committed,
        }
    }

    /// Drop the session, so the field's next pass starts one of its own.
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use crate::widgets::text_edit::edit_end::EditEnd;
    use crate::widgets::text_edit::session::{EditSession, SessionInput, SessionOutcome};

    const fn pass(held: bool, frame: u64) -> SessionInput {
        SessionInput {
            frame,
            held,
            disabled: false,
            changed: false,
            ended: None,
        }
    }

    const fn outcome(gained: bool, lost: bool, committed: bool) -> SessionOutcome {
        SessionOutcome {
            gained,
            lost,
            committed,
        }
    }

    const NOTHING: SessionOutcome = outcome(false, false, false);

    /// A session carries to the next record frame and to a second pass of the same one, and a frame
    /// the field did not record reads as none: a field that resumes after a gap begins a session
    /// again, and one that resumes in none sees no blur. A forgotten session is over at once, with
    /// the commit it owed.
    #[test]
    fn a_frame_the_field_skipped_reads_as_no_session() {
        let mut session = EditSession::default();
        assert_eq!(session.roll(pass(true, 5)), outcome(true, false, false));
        assert!(session.was_held(5), "a second pass of frame 5");
        assert!(session.was_held(6), "the next frame");
        assert!(!session.was_held(7), "after a skipped frame");

        assert_eq!(
            session.roll(pass(true, 7)),
            outcome(true, false, false),
            "a session after a gap is gained"
        );
        session.forget();
        assert!(!session.was_held(7), "forgotten in its own frame");
        assert_eq!(session.roll(pass(false, 8)), NOTHING, "it owes no commit");
        assert_eq!(session.roll(pass(true, 9)), outcome(true, false, false));

        let mut session = EditSession::default();
        session.roll(pass(true, 5));
        assert_eq!(session.roll(pass(false, 9)), NOTHING, "no blur after a gap");
        assert_eq!(session.roll(pass(false, 10)), NOTHING, "still none");
    }

    /// A session commits once: on its blur, or on Enter, after which the blur commits again only a
    /// change made since. Escape and a disabled field drop what it owed.
    #[test]
    fn a_session_commits_once() {
        let ended = |end, frame| SessionInput {
            ended: Some(end),
            ..pass(true, frame)
        };
        let changed = |frame| SessionInput {
            changed: true,
            ..pass(true, frame)
        };
        let blurred = outcome(false, true, true);
        let dropped = outcome(false, true, false);
        let submitted = outcome(false, false, true);
        let rows: [(&str, &[SessionInput], &[SessionOutcome]); 5] = [
            ("untouched", &[], &[blurred]),
            (
                "Enter",
                &[ended(EditEnd::Submitted, 2)],
                &[submitted, dropped],
            ),
            (
                "Enter, then typing",
                &[ended(EditEnd::Submitted, 2), changed(3)],
                &[submitted, NOTHING, blurred],
            ),
            (
                "Escape",
                &[changed(2), ended(EditEnd::Canceled, 3)],
                &[NOTHING, NOTHING, dropped],
            ),
            (
                "disabled",
                &[SessionInput {
                    disabled: true,
                    ..changed(2)
                }],
                &[NOTHING, dropped],
            ),
        ];
        for (label, passes, want) in rows {
            let mut session = EditSession::default();
            assert_eq!(session.roll(pass(true, 1)), outcome(true, false, false));
            let blur = pass(false, 2 + passes.len() as u64);
            let got: Vec<_> = passes
                .iter()
                .chain([&blur])
                .map(|pass| session.roll(*pass))
                .collect();
            assert_eq!(got, want, "{label}");
        }
    }
}
