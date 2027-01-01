//! [`OnQuery`]: whether the session may end, as the app answers.

use std::cell::Cell;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
use crate::host::winit::system_report::{WatchEvent, WatchSink};

/// How long a sign-out waits for the app's answer: the time Windows gives an app before it shows the
/// person that one holds the shutdown
/// (<https://learn.microsoft.com/previous-versions/windows/desktop/mpc/application-shutdown-changes-in-windows-vista>).
pub(super) const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

/// What the watch's window answers `WM_QUERYENDSESSION` with, which Windows sends each top-level
/// window, a hidden one too, before a sign-out or a shutdown; winit passes it to
/// `DefWindowProcW`, which agrees. A refusal has Windows name the app to the person, who then goes
/// back to it or ends it. As Qt asks the app inside the message and answers with what it said
/// ([`qwindowscontext.cpp`](https://github.com/qt/qtbase/blob/dev/src/plugins/platforms/windows/qwindowscontext.cpp)).
/// Cost: a window with nothing to keep closes as Windows asks, though another app may yet refuse, as
/// on macOS. An app that agreed is held for until it is gone ([`Self::wait_out`]). Refused:
/// `WM_ENDSESSION` for the question, which comes once nothing can stop the end; the answer held
/// back until the app is gone, against Microsoft's page, which asks for it at once
/// (<https://learn.microsoft.com/windows/win32/shutdown/wm-queryendsession>); a hook on the app's
/// windows, as winit's sees posted messages alone; `ShutdownBlockReasonCreate`, whose text a person
/// reads and palantir writes none.
#[derive(Debug)]
pub(super) struct OnQuery<'a> {
    /// Takes each query, as a [`WatchEvent::QuitAsked`].
    pub(super) sink: &'a WatchSink,
    pub(super) answers: Sender<QueryEvent>,
    /// At most an answer a query, and the stop.
    pub(super) events: Receiver<QueryEvent>,
    /// How many queries were put to the app, the number of the last.
    pub(super) asked: Cell<u32>,
    /// The app agreed to the last query, so it is on its way out.
    pub(super) leaving: Cell<bool>,
    pub(super) timeout: Duration,
}

/// What ends the wait for the app's answer.
#[derive(Clone, Copy, Debug)]
pub(super) enum QueryEvent {
    /// The answer to the query of that number, which may come once the query has timed out.
    Answered(u32, QuitAnswer),
    /// The watch's owner drops it.
    Stopped,
}

/// No event came in time.
#[derive(Clone, Copy, Debug)]
struct TimedOut;

impl OnQuery<'_> {
    /// Whether the session may end. An app that does not answer in time may hold unsaved work, so it
    /// refuses; a watch that stops has no app left to ask, so it agrees.
    pub(super) fn agrees(&self) -> bool {
        self.leaving.set(self.ask());
        self.leaving.get()
    }

    /// Hold the end of the session until the watch's owner drops it, past what the app's `Drop`
    /// saves, `timeout` at most, where the app agreed to it: Windows may end the process "any time
    /// after" every app has answered `WM_ENDSESSION`
    /// (<https://learn.microsoft.com/windows/win32/shutdown/wm-endsession>).
    pub(super) fn wait_out(&self) {
        if !self.leaving.get() {
            return;
        }
        let deadline = Instant::now() + self.timeout;
        while let Ok(event) = self.next_before(deadline) {
            if matches!(event, QueryEvent::Stopped) {
                return;
            }
        }
    }

    fn ask(&self) -> bool {
        let query = self.asked.get() + 1;
        self.asked.set(query);
        let answers = self.answers.clone();
        let reply = QuitReply::new(move |answer| {
            answers.send(QueryEvent::Answered(query, answer)).ok();
        });
        self.sink.send(WatchEvent::QuitAsked(reply));
        let deadline = Instant::now() + self.timeout;
        loop {
            match self.next_before(deadline) {
                Ok(QueryEvent::Answered(to, _)) if to != query => {}
                Ok(QueryEvent::Answered(_, answer)) => return answer == QuitAnswer::Quits,
                Ok(QueryEvent::Stopped) => return true,
                Err(TimedOut) => return false,
            }
        }
    }

    /// The next event, waiting until `deadline` at most. A stop is kept for the next wait too,
    /// which may come before the message that ends the thread.
    fn next_before(&self, deadline: Instant) -> Result<QueryEvent, TimedOut> {
        let left = deadline.saturating_duration_since(Instant::now());
        match self.events.recv_timeout(left) {
            Ok(event) => {
                if matches!(event, QueryEvent::Stopped) {
                    self.answers.send(event).ok();
                }
                Ok(event)
            }
            Err(RecvTimeoutError::Timeout) => Err(TimedOut),
            Err(RecvTimeoutError::Disconnected) => {
                unreachable!("`answers` is a sender of its own")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use crate::host::winit::platform::session_query::{OnQuery, QueryEvent};
    use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
    use crate::host::winit::system_report::{WatchEvent, WatchSink};
    use palantir_core::parts::thread;

    /// A sink whose app answers each query by `on_quit`.
    fn asks(on_quit: impl Fn(QuitReply) + Send + Sync + 'static) -> WatchSink {
        WatchSink::new(move |event| {
            let WatchEvent::QuitAsked(reply) = event else {
                panic!("a query tells of nothing else: {event:?}");
            };
            on_quit(reply);
        })
    }

    /// The session ends as the app agrees, and where nobody is left to answer; an app that keeps a
    /// window open, or that does not answer in time, holds it, and its late answer is no later
    /// query's. A stop ends the wait of each query after it.
    #[test]
    fn the_session_ends_unless_the_app_holds_it() {
        let short = Duration::from_millis(20);
        // Far over any stall of the machine, so an end before it is no timeout.
        let long = Duration::from_secs(60);
        let (asked, replies) = mpsc::channel();
        let (answers, events) = mpsc::channel();
        let quits = asks(|reply| reply.give(QuitAnswer::Quits));
        let keeps_open = asks(|reply| reply.give(QuitAnswer::KeepsOpen));
        let gone = asks(drop);
        let silent = asks(move |reply| asked.send(reply).unwrap());
        let mut query = OnQuery {
            sink: &quits,
            answers: answers.clone(),
            events,
            asked: Cell::new(0),
            leaving: Cell::new(false),
            timeout: long,
        };
        assert!(query.agrees());
        query.sink = &keeps_open;
        assert!(!query.agrees());
        query.sink = &gone;
        assert!(query.agrees());

        query.sink = &silent;
        query.timeout = short;
        assert!(!query.agrees());
        // Late, so it answers no later query.
        let late: QuitReply = replies.recv().unwrap();
        late.give(QuitAnswer::Quits);
        assert!(!query.agrees());

        query.timeout = long;
        answers.send(QueryEvent::Stopped).unwrap();
        let started = Instant::now();
        for query_after in 1..=2 {
            assert!(query.agrees(), "query {query_after} after the stop");
        }
        assert!(started.elapsed() < long);
    }

    /// The end of a session the app agreed to waits for the watch's owner to drop it, or for the
    /// timeout, and a query after the stop still agrees. One the app refused waits for nothing.
    #[test]
    fn an_agreed_end_waits_for_the_app_to_go() {
        // Far over any stall of the machine, so an end before it is no timeout.
        let long = Duration::from_secs(60);
        let (answers, events) = mpsc::channel();
        let quits = asks(|reply| reply.give(QuitAnswer::Quits));
        let keeps_open = asks(|reply| reply.give(QuitAnswer::KeepsOpen));
        let mut query = OnQuery {
            sink: &keeps_open,
            answers: answers.clone(),
            events,
            asked: Cell::new(0),
            leaving: Cell::new(false),
            timeout: long,
        };
        assert!(!query.agrees());
        let started = Instant::now();
        query.wait_out();
        assert!(started.elapsed() < long, "a refused end");

        query.sink = &quits;
        assert!(query.agrees());
        query.timeout = Duration::from_millis(20);
        let started = Instant::now();
        query.wait_out();
        assert!(started.elapsed() >= query.timeout, "an app that stays");

        query.timeout = long;
        let (waits, waited) = mpsc::channel();
        let (stops, stopped) = mpsc::channel();
        let owner = thread::spawn("test-owner", move || {
            waited.recv().unwrap();
            stops.send(Instant::now()).unwrap();
            answers.send(QueryEvent::Stopped).unwrap();
        });
        let started = Instant::now();
        waits.send(()).unwrap();
        query.wait_out();
        let ended = Instant::now();
        assert!(ended >= stopped.recv().unwrap(), "past the stop");
        assert!(ended - started < long);
        owner.join().unwrap();
        assert!(query.agrees());
    }
}
