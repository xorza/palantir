use crate::window::vsync::Vsync;
use crate::window::window_commands::{WindowCommand, WindowCommands};
use crate::window::window_config::WindowConfig;
use crate::window::window_output::WindowOutput;
use crate::window::window_requests::{DrainedRequests, WindowRequests};
use crate::window::window_token::WindowToken;

/// A close request becomes the window's close command unless app code vetoed it (the veto lasts
/// one drain), and a vetoed one the app answers with a close of its own closes too. An ask to close
/// made while one is answered goes nowhere. The frame's
/// commands move onto `out` behind what it held; the levels come back unchanged and stay with the
/// recorder.
#[test]
fn drain_settles_the_close_and_moves_the_commands() {
    let me = WindowToken(3);
    let child = || WindowConfig::new("child");
    let levels = WindowOutput {
        vsync: Vsync::Off,
        ..WindowOutput::default()
    };
    // (close requested, vetoed, closed by the app, closes out, kept open)
    for (requested, vetoed, closed, closes, kept_open) in [
        (false, false, false, &[][..], false),
        (false, true, false, &[][..], false),
        (false, false, true, &[me][..], false),
        (true, true, false, &[][..], true),
        (true, true, true, &[me][..], false),
        (true, false, false, &[me][..], false),
    ] {
        let mut requests = WindowRequests {
            close_vetoed: vetoed,
            levels,
            ..WindowRequests::default()
        };
        requests.commands.open(WindowToken(9), child());
        if requested {
            requests.commands.request_close(me);
        }
        if closed {
            requests.commands.close(me);
        }
        let mut out = WindowCommands::default();
        out.close(WindowToken(1));

        let got = requests.drain(me, requested, &mut out);
        let at = format!("requested {requested}, vetoed {vetoed}, closed {closed}");
        assert_eq!(got, DrainedRequests { levels, kept_open }, "{at}");
        assert_eq!(requests.levels, levels, "{at}: the recorder keeps them");
        assert!(!requests.close_vetoed, "{at}: the veto lasts one drain");
        assert!(
            requests.commands.as_slice().is_empty(),
            "{at}: commands moved"
        );
        let want: Vec<_> = [
            WindowCommand::Close(WindowToken(1)),
            WindowCommand::Open {
                token: WindowToken(9),
                config: child(),
            },
        ]
        .into_iter()
        .chain(closes.iter().map(|&token| WindowCommand::Close(token)))
        .collect();
        assert_eq!(out.as_slice(), want, "{at}: behind what out held");
    }
}
