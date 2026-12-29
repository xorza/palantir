//! The widgets stand on core's public API alone, so an app can write any of them.
//!
//! What core shares with the other crates is under `parts`, or a member marked `#[doc(hidden)]`.
//! The first is found by its path. The second is found by name, so a name that something public
//! goes by too, as `new`, passes unseen: telling them apart takes the compiler.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::internals::module_order::{rust_files, shipped, ships, sources};

/// What the standard library names too.
const STD: [&str; 2] = ["is_finite", "next"];

/// The identifier `text` starts with; empty where it starts with none.
fn ident(text: &str) -> &str {
    let end = text
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(text.len());
    &text[..end]
}

/// The name that the line `code` declares, its indent off: a function's, a constant's or a field's.
fn declared(code: &str) -> Option<&str> {
    let mut code = code;
    if let Some(rest) = code.strip_prefix("pub") {
        code = match rest.strip_prefix('(') {
            Some(scoped) => scoped.split_once(") ")?.1,
            None => rest.trim_start(),
        };
    }
    let mut item = false;
    for keyword in ["const ", "unsafe ", "fn "] {
        if let Some(rest) = code.strip_prefix(keyword) {
            code = rest;
            item = true;
        }
    }
    let name = ident(code);
    let field = code[name.len()..].starts_with(": ");
    (!name.is_empty() && (item || field)).then_some(name)
}

/// The public members in `text` marked `#[doc(hidden)]`, or in an `impl` that is.
fn hidden_members(text: &str) -> BTreeSet<&str> {
    let mut members = BTreeSet::new();
    let (mut marked, mut block, mut attribute) = (false, false, false);
    for line in shipped(text) {
        let code = line.trim_start();
        if attribute || code.starts_with("#[") {
            marked |= code == "#[doc(hidden)]";
            attribute = !code.ends_with(']');
            continue;
        }
        block = line != "}" && (block || (marked && code.starts_with("impl")));
        if (marked || block) && line.starts_with("    pub ") {
            members.extend(declared(code));
        }
        marked = false;
    }
    members
}

/// The names `line` reaches by a path or on a value.
fn reached(line: &str) -> impl Iterator<Item = &str> {
    ["::", "."]
        .into_iter()
        .flat_map(|by| {
            line.match_indices(by)
                .map(|(at, by)| &line[at + by.len()..])
        })
        .map(ident)
}

/// What a shipped line of `text` takes that an app cannot: `parts`, or a name in `hidden`.
fn private_uses<'a>(text: &'a str, hidden: &BTreeSet<&str>) -> Vec<&'a str> {
    shipped(text)
        .flat_map(reached)
        .filter(|name| *name == "parts" || hidden.contains(name))
        .collect()
}

/// A shipped file of a crate.
#[derive(Debug)]
struct Source {
    path: PathBuf,
    text: String,
}

/// The shipped files of the crate `name`; its folder `internals` is gated whole.
fn shipped_files(name: &str) -> Vec<Source> {
    let root = sources(name);
    rust_files(&root)
        .into_iter()
        .map(|path| path.strip_prefix(&root).unwrap().to_path_buf())
        .filter(|path| ships(path) && !path.starts_with("internals"))
        .map(|path| Source {
            text: fs::read_to_string(root.join(&path)).unwrap(),
            path,
        })
        .collect()
}

#[test]
fn a_hidden_member_is_found_by_its_mark_or_its_impl() {
    let text = "pub struct Window {\n    #[doc(hidden)]\n    pub clock: Clock,\n    pub token: Token,\n}\n\
                #[doc(hidden)]\nimpl Window {\n    pub const fn keep(&self) {}\n    fn private() {}\n}\n\
                impl Window {\n    pub fn size(&self) {}\n\
                \x20   #[doc(hidden)]\n    #[expect(\n        clippy::a,\n        reason = \"b\"\n    )]\n\
                \x20   pub fn sweep(&self) {}\n    pub(crate) fn inner(&self) {}\n    pub const LAST: u8 = 0;\n}\n\
                #[cfg(test)]\nmod tests {\n    #[doc(hidden)]\n    pub fn gated() {}\n}\n";
    assert_eq!(
        hidden_members(text),
        BTreeSet::from(["clock", "keep", "sweep"])
    );
}

#[test]
fn a_private_use_is_found_in_shipped_code() {
    let hidden = BTreeSet::from(["clock", "keep"]);
    let text = "use palantir_core::parts::NodeId;\n// ui.window.clock\n\
                fn f() { Window::keep(ui.window.clock, a.size()); clock(); }\n\
                #[cfg(test)]\nmod tests {\n    use palantir_core::parts::Tree;\n}\n";
    assert_eq!(private_uses(text, &hidden), ["parts", "keep", "clock"]);
}

#[test]
fn the_widgets_take_what_an_app_can_take() {
    let core = shipped_files("palantir-core");
    let widgets = shipped_files("palantir-widgets");
    let surface = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/API_SURFACE.md");
    let surface = fs::read_to_string(surface).unwrap();
    let public = surface.split(|c: char| !c.is_alphanumeric() && c != '_');
    let own = widgets
        .iter()
        .flat_map(|file| shipped(&file.text))
        .filter_map(|line| declared(line.trim_start()));
    let open: BTreeSet<&str> = public.chain(own).chain(STD).collect();
    let hidden: BTreeSet<&str> = core
        .iter()
        .flat_map(|file| hidden_members(&file.text))
        .filter(|name| !open.contains(name))
        .collect();
    for known in ["forest", "resources", "note_arranged"] {
        assert!(hidden.contains(known), "the scan of core misses {known}");
    }
    assert!(widgets.len() > 80, "{} files of the widgets", widgets.len());
    for Source { path, text } in &widgets {
        let uses = private_uses(text, &hidden);
        assert!(uses.is_empty(), "{} takes {uses:?}", path.display());
    }
}
