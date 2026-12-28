//! The end of the session on Linux and the BSDs, a logout or a shutdown, through the
//! [Inhibit portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html).

use std::cell::Cell;
use std::collections::HashMap;
use std::future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

use crate::host::winit::platform::{self, PORTAL};
use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
use palantir_core::parts::MutexExt as _;

const INHIBIT: &str = "org.freedesktop.portal.Inhibit";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// `Inhibit`'s flag for a logout, which a shutdown is one of.
const LOGOUT: u32 = 1;

/// No window is named as the parent of a dialog, as the portal shows none here.
const NO_WINDOW: &str = "";

/// `StateChanged`'s `session-state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionState {
    Running,
    /// The session would end: each app may inhibit the logout, and says once it has decided.
    QueryEnd,
    Ending,
}

impl SessionState {
    /// The state `changed` states; `None` where it states none, as an old portal reports the screen
    /// saver alone, or one the portal did not define.
    fn of(changed: &HashMap<String, OwnedVariant>) -> Option<Self> {
        match u32::try_from(changed.get("session-state")?).ok()? {
            1 => Some(Self::Running),
            2 => Some(Self::QueryEnd),
            3 => Some(Self::Ending),
            _ => None,
        }
    }
}

/// What a change of the session's state asks for.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    None,
    /// Ask the app whether the session may end.
    Ask,
    /// The logout is held already, so nobody is asked again: tell the portal the app has decided.
    Answer,
    /// Close this request, which holds a logout that is off.
    Release(OwnedObjectPath),
}

/// The session as the portal's changes left it.
#[derive(Debug)]
struct SessionEnd {
    last: SessionState,
    /// The request that holds the logout, while one does.
    held: Option<OwnedObjectPath>,
}

impl SessionEnd {
    const RUNNING: Self = Self {
        last: SessionState::Running,
        held: None,
    };

    /// Take in `state`; one the session is in already, as a change of the screen saver alone
    /// repeats it, asks for nothing.
    fn on_state(&mut self, state: SessionState) -> Step {
        if state == self.last {
            return Step::None;
        }
        self.last = state;
        match state {
            SessionState::QueryEnd if self.held.is_some() => Step::Answer,
            SessionState::QueryEnd => Step::Ask,
            SessionState::Running => self.held.take().map_or(Step::None, Step::Release),
            SessionState::Ending => Step::None,
        }
    }
}

/// Ask the app through `on_quit` each time the session would end, and hold the logout while it keeps
/// a window open, until the bus closes the connection or the owner stops the thread. As GTK follows
/// the portal
/// ([`gtkapplication-dbus.c`](https://github.com/GNOME/gtk/blob/main/gtk/gtkapplication-dbus.c)).
/// GNOME sends a window no close request at a logout; Plasma does, so there an app is asked twice,
/// which one that shows its prompt already takes as the same question. The portal waits a second for
/// the answer and then goes on. An app that keeps a window open is answered for at once; one that
/// quits is not, as the session may end the process on the answer: `owed` takes the monitor whose
/// query it agreed to, and the caller [answers](answer) it once the app is gone. Cost: a window
/// with nothing to keep closes as the session asks, though another app may yet stop the logout, as
/// on macOS. Refused: `org.gnome.SessionManager`, one desktop's own; XSMP, an X11 session's
/// protocol.
pub(super) async fn follow(
    connection: &Connection,
    on_quit: &impl Fn(QuitReply),
    owed: &Cell<Option<OwnedObjectPath>>,
) -> zbus::Result<()> {
    let portal = platform::portal_proxy(connection, INHIBIT).await?;
    // The portal sends a session's changes to the connection that made it alone, and this one makes
    // one. Subscribed first, as the first change comes with the monitor.
    let changes = portal.receive_signal("StateChanged").await?;
    let mut changes = pin!(changes);
    let options = HashMap::from([("session_handle_token", Variant::from("palantir"))]);
    let _: OwnedObjectPath = portal.call("CreateMonitor", &(NO_WINDOW, options)).await?;
    let mut session = SessionEnd::RUNNING;
    while let Some(message) = platform::next(changes.as_mut()).await {
        let changed = message
            .body()
            .deserialize::<(OwnedObjectPath, HashMap<String, OwnedVariant>)>();
        let (monitor, state) = match changed {
            Ok((monitor, changed)) => (monitor, SessionState::of(&changed)),
            Err(error) => {
                log::debug!("a change of the session is not read: {error}");
                continue;
            }
        };
        let Some(state) = state else {
            continue;
        };
        let settled = match session.on_state(state) {
            Step::None => Ok(()),
            Step::Ask => {
                // Before the ask, as an app that goes may drop the watch ahead of its answer.
                owed.set(Some(monitor.clone()));
                if ask(on_quit).await == QuitAnswer::Quits {
                    Ok(())
                } else {
                    owed.set(None);
                    session.held = inhibit_logout(&portal)
                        .await
                        .inspect_err(|error| log::debug!("the logout is not held: {error}"))
                        .ok();
                    answer(connection, &monitor).await
                }
            }
            Step::Answer => answer(connection, &monitor).await,
            Step::Release(request) => release(connection, &request).await,
        };
        if let Err(error) = settled {
            log::debug!("the session's {state:?} is not answered: {error}");
        }
    }
    Ok(())
}

/// Tell the portal that the app has decided on the query `monitor` brought.
pub(super) async fn answer(connection: &Connection, monitor: &OwnedObjectPath) -> zbus::Result<()> {
    platform::portal_proxy(connection, INHIBIT)
        .await?
        .call("QueryEndResponse", &(monitor,))
        .await
}

/// Hold the logout until the request returned is closed, or the app's connection is. No reason is
/// given, as it would show in the desktop's dialog and palantir writes no text for a person.
async fn inhibit_logout(portal: &Proxy<'_>) -> zbus::Result<OwnedObjectPath> {
    let options = HashMap::<&str, Variant<'_>>::new();
    portal.call("Inhibit", &(NO_WINDOW, LOGOUT, options)).await
}

async fn release(connection: &Connection, request: &OwnedObjectPath) -> zbus::Result<()> {
    connection
        .call_method(Some(PORTAL), request.as_str(), Some(REQUEST), "Close", &())
        .await?;
    Ok(())
}

#[derive(Debug, Default)]
struct Asked {
    answer: Option<QuitAnswer>,
    /// The task that waits, woken by the answer.
    waker: Option<Waker>,
}

/// Ask the app through `on_quit`, and wait for what it answers.
async fn ask(on_quit: &impl Fn(QuitReply)) -> QuitAnswer {
    let asked = Arc::new(Mutex::new(Asked::default()));
    let answered = Arc::clone(&asked);
    on_quit(QuitReply::new(move |answer| {
        let waker = {
            let mut asked = answered.lock_unpoisoned();
            asked.answer = Some(answer);
            asked.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }));
    future::poll_fn(|cx| {
        let mut asked = asked.lock_unpoisoned();
        if let Some(answer) = asked.answer {
            return Poll::Ready(answer);
        }
        asked.waker = Some(cx.waker().clone());
        Poll::Pending
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::mpsc;

    use zbus::{OwnedObjectPath, OwnedVariant, Str};

    use crate::host::winit::platform::session_end::{SessionEnd, SessionState, Step, ask};
    use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
    use palantir_core::parts::thread;
    use palantir_render::internals::executor;

    /// The portal's three states; no state, one past them and one of another type state nothing.
    #[test]
    fn a_change_states_the_sessions_state() {
        let of = |value: OwnedVariant| {
            SessionState::of(&HashMap::from([("session-state".to_owned(), value)]))
        };
        for (state, want) in [
            (0_u32, None),
            (1, Some(SessionState::Running)),
            (2, Some(SessionState::QueryEnd)),
            (3, Some(SessionState::Ending)),
            (4, None),
        ] {
            assert_eq!(of(OwnedVariant::from(state)), want, "{state}");
        }
        assert_eq!(of(OwnedVariant::from(Str::from_static("2"))), None);
        assert_eq!(SessionState::of(&HashMap::new()), None);
    }

    /// The app is asked once a query, whatever repeats its state; one that already holds the logout
    /// is answered for unasked, past an end that did not come too, and lets go as the session runs
    /// on.
    #[test]
    fn each_state_asks_for_its_step() {
        use SessionState::{Ending, QueryEnd, Running};
        let request = OwnedObjectPath::try_from("/request/1").unwrap();
        let mut session = SessionEnd::RUNNING;
        for (state, want) in [
            (Running, Step::None),
            (QueryEnd, Step::Ask),
            (QueryEnd, Step::None),
        ] {
            assert_eq!(session.on_state(state), want, "{state:?}, nothing held");
        }
        session.held = Some(request.clone());
        for (state, want) in [
            (Ending, Step::None),
            (QueryEnd, Step::Answer),
            (Running, Step::Release(request)),
            (Running, Step::None),
            (QueryEnd, Step::Ask),
            (Ending, Step::None),
        ] {
            assert_eq!(session.on_state(state), want, "{state:?}");
        }
        assert_eq!(session.held, None);
    }

    /// The answer comes at once, or from another thread, as the event loop's does; a reply dropped,
    /// as a host that ended drops it, ends the wait too.
    #[test]
    fn an_ask_waits_for_its_answer() {
        for answer in [QuitAnswer::Quits, QuitAnswer::KeepsOpen] {
            let at_once = move |reply: QuitReply| reply.give(answer);
            assert_eq!(executor::block_on(ask(&at_once)), answer);

            let (asks, asked_for) = mpsc::channel::<QuitReply>();
            let host = thread::spawn("test-host", move || asked_for.recv().unwrap().give(answer));
            let later = move |reply| asks.send(reply).unwrap();
            assert_eq!(executor::block_on(ask(&later)), answer);
            host.join().unwrap();
        }
        assert_eq!(executor::block_on(ask(&drop)), QuitAnswer::Quits);
    }
}
