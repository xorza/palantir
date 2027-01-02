//! [`TwoFields`]: the app of the checks, and [`Desk`], its window driven from another thread.

use std::cell::{Cell, RefCell};
use std::panic;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use std::{thread, vec};

use palantir_core::parts::thread as threads;
use palantir_core::{
    App, Commands, Configure, Frame, Shortcut, WidgetId, Window, WindowSettings, WindowToken,
};
use palantir_host::{AgentWindow, HostHandle, Remote, WinitHost};
use palantir_widgets::{Panel, TextEdit};

pub(crate) const TITLE: &str = "palantir window test";
const WINDOW: WindowToken = WindowToken(0);

/// The longest a step waits for what it brings, far past what one takes.
pub(crate) const WAIT: Duration = Duration::from_secs(5);

/// Two text fields, and the chords a row is recorded for.
#[derive(Debug, Default)]
pub(crate) struct TwoFields {
    texts: [String; 2],
    chords: &'static [Shortcut],
    fired: Vec<Shortcut>,
    /// The focused field and the text composing in it as the last frame recorded them. A focus read
    /// between two frames can be ahead of the input method, which moves with the frame.
    focused: Cell<Option<usize>>,
    composing: RefCell<Option<String>>,
}

#[derive(Debug)]
pub(crate) enum Action {
    Text(usize, String),
    Fired(Shortcut),
}

pub(crate) fn field(idx: usize) -> WidgetId {
    WidgetId::from_hash(("field", idx))
}

impl App for TwoFields {
    type Action = Action;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, Action>, _: &mut Commands<Action>) {
        for action in actions {
            match action {
                Action::Text(idx, text) => self.texts[idx] = text,
                Action::Fired(chord) => self.fired.push(chord),
            }
        }
    }

    fn record(&self, frame: Frame<'_, Action>) {
        let ui = frame.begin(WindowSettings::default());
        Panel::vstack()
            .auto_id()
            .gap(20.0)
            .padding(20.0)
            .show(ui, |ui| {
                for (idx, text) in self.texts.iter().enumerate() {
                    TextEdit::new(text)
                        .id(field(idx))
                        .size((300.0, 40.0))
                        .show(ui)
                        .on_change(ui, move |text| Action::Text(idx, text));
                }
            });
        for &chord in self.chords {
            ui.on_shortcut(chord, move |_| Action::Fired(chord));
        }
        let focused = ui.focused();
        self.focused
            .set((0..2).find(|&idx| focused == Some(field(idx))));
        *self.composing.borrow_mut() = focused
            .and_then(|field| ui.ime_preedit(field))
            .map(|preedit| preedit.text.to_owned());
    }
}

/// What the window shows after a step.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    /// The field that has the focus.
    pub(crate) focused: Option<usize>,
    pub(crate) texts: [String; 2],
    pub(crate) composing: Option<String>,
    pub(crate) fired: Vec<Shortcut>,
}

/// The window of [`TwoFields`], from the thread that checks it. A check asserts here, never in a
/// closure it sends: a panic there is the window's, which ends the process before a setting of the
/// person's is put back.
#[derive(Debug)]
pub(crate) struct Desk {
    pub(crate) remote: Remote<TwoFields>,
}

impl Desk {
    /// Empty both fields, focus the first, or neither, and listen for `chords`.
    pub(crate) fn start(&mut self, focused: Option<usize>, chords: &'static [Shortcut]) {
        self.remote
            .query(move |app, _, commands| {
                *app = TwoFields {
                    chords,
                    ..TwoFields::default()
                };
                match focused {
                    Some(idx) => commands.focus(field(idx)),
                    None => commands.clear_focus(),
                }
            })
            .unwrap();
        self.remote.settle().unwrap();
        self.expect(
            "a fresh start",
            &Shown {
                focused,
                ..Shown::default()
            },
        );
    }

    pub(crate) fn shown(&mut self) -> Shown {
        self.remote
            .read(|app, _| Shown {
                focused: app.focused.get(),
                texts: app.texts.clone(),
                composing: app.composing.borrow().clone(),
                fired: app.fired.clone(),
            })
            .unwrap()
    }

    /// Wait for the window to show exactly `want` after `step`, and to go on showing it at rest.
    pub(crate) fn expect(&mut self, step: &str, want: &Shown) {
        let from = Instant::now();
        let mut shown = self.shown();
        while shown != *want && from.elapsed() < WAIT {
            thread::sleep(Duration::from_millis(5));
            shown = self.shown();
        }
        assert_eq!(shown, *want, "{step}");
        self.remote.settle().unwrap();
        assert_eq!(self.shown(), *want, "{step}, at rest");
    }
}

/// Ends the window as `check` ends, by a panic too.
struct QuitOnDrop(HostHandle<TwoFields>);

impl Drop for QuitOnDrop {
    fn drop(&mut self) {
        self.0.quit();
    }
}

/// Open the window and run `check` on it from another thread; its panic is this call's.
pub(crate) fn run(check: fn(Desk)) {
    let (send, handles) = mpsc::channel::<HostHandle<TwoFields>>();
    let checking = threads::spawn("window-test", move || {
        let handle = handles.recv().expect("the window opens");
        let _quit = QuitOnDrop(handle.clone());
        let mut remote = handle.remote(WINDOW);
        remote.settle().expect("the window shows its first frame");
        check(Desk { remote });
    });
    WinitHost::builder(WINDOW)
        .title(TITLE)
        .build(move |_, handle| {
            // The app is made before its window, and a task runs after both.
            let opened = handle.clone();
            handle
                .run_on_main(move |_| send.send(opened).unwrap())
                .unwrap();
            Ok(TwoFields::default())
        })
        .unwrap()
        .run()
        .unwrap();
    if let Err(panicked) = checking.join() {
        panic::resume_unwind(panicked);
    }
}
