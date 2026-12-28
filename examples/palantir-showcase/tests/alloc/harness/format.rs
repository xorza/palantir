//! Backtrace filter and pretty-printer for audit failures: resolves backtraces lazily and keeps only the frames of palantir's and the showcase's `src/` and the fixture or gate entry point; names lose the `alloc::` prefix and `::h<hash>` suffix.

use backtrace::Backtrace;
use std::env;
use std::fmt::Write as _;
use std::path::{self, Path};

/// Render `backtrace` as a call stack from fixture closure down to the allocating call site;
/// `PALANTIR_ALLOC_FULL_BT=1` dumps the raw backtrace instead.
pub(crate) fn user_frames(backtrace: &mut Backtrace) -> String {
    backtrace.resolve();
    if env::var_os("PALANTIR_ALLOC_FULL_BT").is_some() {
        return format!("{backtrace:?}");
    }

    let mut out = String::new();
    let mut idx = 0u32;
    let mut seen_fixture_frame = false;
    'outer: for frame in backtrace.frames() {
        for symbol in frame.symbols() {
            let Some(filename) = symbol.filename() else {
                continue;
            };
            let path = filename.to_string_lossy();
            let Some(relative) = user_relative(&path) else {
                continue;
            };
            // Stop after the first fixture frame; further frames are `#[test]` wrappers with no extra signal.
            match classify(&relative) {
                FrameKind::Other => continue,
                FrameKind::Fixture if seen_fixture_frame => break 'outer,
                FrameKind::Fixture => seen_fixture_frame = true,
                FrameKind::Src => {}
            }
            let name = symbol.name().map(|n| format!("{n:#}")).map_or_else(
                || String::from("<unknown>"),
                |n| strip_test_crate_prefix(&n),
            );
            let line = symbol.lineno().unwrap_or(0);
            let col = symbol.colno().unwrap_or(0);
            writeln!(out, "  {idx:>2}: {name}").ok();
            writeln!(out, "            at {relative}:{line}:{col}").ok();
            idx += 1;
        }
    }
    if out.is_empty() {
        out.push_str("(no user-code frames matched — full stack:)\n");
        write!(out, "{backtrace:?}").ok();
    }
    out
}

#[derive(Clone, Copy, Debug)]
enum FrameKind {
    /// Library or showcase code, under `crates/<name>/src/...` or `examples/<name>/src/...` — interesting; the bug usually lives here.
    Src,
    /// Fixture or gate entry point under `examples/palantir-showcase/tests/alloc/{fixtures,gates}/...`, kept once per trace.
    Fixture,
    /// Everything else (harness internals, non-crate code).
    Other,
}

fn classify(relative: &str) -> FrameKind {
    let in_crate = ["crates/", "examples/"]
        .iter()
        .find_map(|folder| relative.strip_prefix(folder))
        .and_then(|path| path.split_once('/'));
    if in_crate.is_some_and(|(_, path)| path.starts_with("src/")) {
        FrameKind::Src
    } else if relative.starts_with("examples/palantir-showcase/tests/alloc/fixtures/")
        || relative.starts_with("examples/palantir-showcase/tests/alloc/gates/")
    {
        FrameKind::Fixture
    } else {
        FrameKind::Other
    }
}

/// Drop the `alloc::` test-binary prefix from a demangled symbol, including inside generic parameters.
fn strip_test_crate_prefix(name: &str) -> String {
    name.replace("alloc::", "")
}

/// Workspace-relative tail of a captured filename, or `None` outside the workspace, with `/` separators. DWARF reports an absolute path (strip the compile-time crate root, so project directory case does not matter); a PDB reports a relative, backslash-separated one, maybe led by `.`. An absolute path with no manifest prefix is a dependency or std; a relative one is ours, since cargo passes dependencies by absolute path.
fn user_relative(path: &str) -> Option<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate sits in the workspace");
    let relative = match path.strip_prefix(root.to_str().expect("a UTF-8 path")) {
        Some(tail) => tail.trim_start_matches(path::is_separator),
        None if Path::new(path).is_absolute() => return None,
        None => path,
    };
    // `MAIN_SEPARATOR` is already `/` off Windows, so this is a no-op there.
    let relative = relative.replace(path::MAIN_SEPARATOR, "/");
    Some(relative.trim_start_matches("./").to_owned())
}

#[cfg(test)]
mod tests {
    use super::{FrameKind, classify, user_relative};
    use std::path::{MAIN_SEPARATOR_STR, Path};

    /// Rewrite `/` as the platform's separator so one table covers the DWARF and PDB shapes.
    fn native(path: &str) -> String {
        path.replace('/', MAIN_SEPARATOR_STR)
    }

    fn kept(path: &str) -> bool {
        user_relative(path).is_some_and(|relative| !matches!(classify(&relative), FrameKind::Other))
    }

    #[test]
    fn user_relative_normalizes_every_shape_of_our_own_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("the crate sits in the workspace")
            .display();
        // DWARF: the file name joined onto the compilation directory.
        let absolute = native(&format!(
            "{root}/crates/palantir-widgets/src/widgets/button.rs"
        ));
        // PDB: what cargo passed, sometimes led by a `.` component.
        for path in [
            absolute,
            native("./crates/palantir-widgets/src/widgets/button.rs"),
        ] {
            assert_eq!(
                user_relative(&path).as_deref(),
                Some("crates/palantir-widgets/src/widgets/button.rs"),
                "unexpected tail for {path}",
            );
        }
        assert_eq!(
            user_relative(&native(
                "examples/palantir-showcase/tests/alloc/fixtures/text.rs"
            ))
            .as_deref(),
            Some("examples/palantir-showcase/tests/alloc/fixtures/text.rs"),
        );
    }

    #[test]
    fn user_relative_keeps_crate_files_and_drops_everyone_else() {
        assert!(kept(&native(
            "crates/palantir-widgets/src/widgets/button.rs"
        )));
        assert!(kept(&native(
            "examples/palantir-showcase/tests/alloc/fixtures/text.rs"
        )));
        assert!(kept(&native(
            "examples/palantir-showcase/src/pages/tabs.rs"
        )));
        assert!(kept(&native(
            "examples/palantir-showcase/tests/alloc/gates/mod.rs"
        )));
        // Harness machinery is ours, and still not worth a frame.
        assert!(!kept(&native(
            "examples/palantir-showcase/tests/alloc/harness/format.rs"
        )));
        // A sibling crate built by path: absolute, and not under the workspace.
        let outside = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .expect("the workspace has a parent")
            .join("not-palantir")
            .join("src/lib.rs");
        assert!(!kept(&outside.to_string_lossy()));
        // std's path is absolute on unix and rootless on Windows, so it is rejected by manifest prefix on one and by `src/` not matching `/rustc/...` on the other.
        assert!(!kept(
            "/rustc/0000000000000000000000000000000000000000/library/std/src/rt.rs"
        ));
    }
}
