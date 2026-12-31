//! [`Mode`]: what a command line asks of an app.

use std::path::PathBuf;

use crate::error::{RunError, UnknownPage};

/// Where pictures go when the call names no folder.
const DEFAULT_OUT: &str = "target/shot";

/// What the command line asks.
#[derive(Debug)]
pub(crate) enum Mode {
    /// The window, open on the page at `page`, an index into the app's pages.
    Window { page: usize },
    /// A script played with no desktop, its pictures written into `out` and compared with the ones
    /// in `against`.
    Shot {
        script: PathBuf,
        out: PathBuf,
        against: Option<PathBuf>,
    },
}

impl Mode {
    /// The mode `args` ask of an app with `pages`, or why they are refused: the usage, or a page the
    /// app lacks.
    pub(crate) fn of(
        pages: &[&'static str],
        mut args: impl Iterator<Item = String>,
    ) -> Result<Self, RunError> {
        let Some(first) = args.next() else {
            return Ok(Self::Window { page: 0 });
        };
        if first == "--page" {
            let label = args.next().ok_or(RunError::Usage)?;
            if args.next().is_some() {
                return Err(RunError::Usage);
            }
            let page = UnknownPage::find(pages, Some(&label))?;
            return Ok(Self::Window { page });
        }
        if first != "--shot" {
            return Err(RunError::Usage);
        }
        let script = PathBuf::from(args.next().ok_or(RunError::Usage)?);
        let mut out = None;
        let mut against = None;
        while let Some(flag) = args.next() {
            let slot = match flag.as_str() {
                "--out" => &mut out,
                "--against" => &mut against,
                _ => return Err(RunError::Usage),
            };
            if slot.is_some() {
                return Err(RunError::Usage);
            }
            *slot = Some(PathBuf::from(args.next().ok_or(RunError::Usage)?));
        }
        Ok(Self::Shot {
            script,
            out: out.unwrap_or_else(|| PathBuf::from(DEFAULT_OUT)),
            against,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::error::RunError;
    use crate::mode::Mode;

    const PAGES: [&str; 2] = ["First", "Second page"];

    /// The window opens on the first page, or on the one `--page` names, ignoring case; a page no
    /// page has and a flag with no page are refused before any window opens.
    #[test]
    fn page_opens_the_window_on_a_page() {
        let mode = |args: &[&str]| Mode::of(&PAGES, args.iter().map(|&arg| arg.to_owned()));
        assert!(matches!(mode(&[]), Ok(Mode::Window { page: 0 })));
        assert!(matches!(
            mode(&["--page", "SECOND PAGE"]),
            Ok(Mode::Window { page: 1 })
        ));
        let unknown = mode(&["--page", "nowhere"]).expect_err("no such page");
        assert!(matches!(unknown, RunError::UnknownPage(_)), "{unknown:?}");
        assert!(
            unknown.to_string().starts_with("no page \"nowhere\""),
            "{unknown}"
        );
        assert!(
            matches!(mode(&["--page"]), Err(RunError::Usage)),
            "no page named"
        );
        assert!(
            matches!(mode(&["--page", "first", "more"]), Err(RunError::Usage)),
            "one page"
        );
        assert!(matches!(mode(&["--frobnicate"]), Err(RunError::Usage)));
    }
}
