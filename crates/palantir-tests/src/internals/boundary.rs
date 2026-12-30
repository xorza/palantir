//! The boundary between an app and palantir's insides: no exported signature names a type that is not
//! exported, no item hides behind a mark, and the widgets and the panels stand on core's public API
//! alone, so an app can write any of them.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::internals::module_order::{rust_files, shipped, ships, sources};

/// The crates an app's `palantir` is made of.
const SHIPPED: [&str; 6] = [
    "palantir-derive",
    "palantir-core",
    "palantir-render",
    "palantir-host",
    "palantir-widgets",
    "palantir",
];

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

/// The shipped lines of `text` that name a module `parts`, which the facade does not export: in a
/// path, or in an import, whose braces list it alone. A value may be named so.
fn parts_uses(text: &str) -> Vec<&str> {
    let mut uses = Vec::new();
    let mut importing = false;
    for line in shipped(text).map(str::trim) {
        importing |=
            line.starts_with("use ") || (line.starts_with("pub") && line.contains(" use "));
        let names_it = line
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != ':')
            .filter(|path| importing || path.contains("::"))
            .any(|path| path.split("::").any(|name| name == "parts"));
        if names_it {
            uses.push(line);
        }
        importing &= !line.ends_with(';');
    }
    uses
}

/// The lines of `text` that hide an item from the docs, which leaves it for an app to call.
fn hiding_marks(text: &str) -> Vec<&str> {
    shipped(text)
        .filter(|line| line.contains("doc(hidden"))
        .map(str::trim)
        .collect()
}

/// The files of core that declare what a `Layout` learns of its children, and what it asks and
/// answers.
const LAYOUT_API: [&str; 8] = [
    "panels/measure_ctx.rs",
    "panels/measured_children.rs",
    "panels/place_ctx.rs",
    "panels/placed_children.rs",
    "primitives/layout/layout_child.rs",
    "primitives/layout/len_req.rs",
    "primitives/layout/measured.rs",
    "primitives/layout/room.rs",
];

/// The names that a crate keeps to itself.
#[derive(Debug, PartialEq)]
struct CrateOnly<'a> {
    fns: BTreeSet<&'a str>,
    /// The types, the constants and the fields.
    others: BTreeSet<&'a str>,
}

impl<'a> CrateOnly<'a> {
    /// The ones the shipped code of `texts` declares, and none of them for an app too. All but
    /// `new`, which every type has.
    fn declared(texts: &[&'a str]) -> Self {
        let mut names = Self {
            fns: BTreeSet::new(),
            others: BTreeSet::new(),
        };
        let mut public = BTreeSet::new();
        for line in texts.iter().flat_map(|text| shipped(text)) {
            let line = line.trim_start();
            let kept = ["pub(crate) ", "pub(super) "]
                .iter()
                .find_map(|visibility| line.strip_prefix(visibility));
            let Some(item) = kept.or_else(|| line.strip_prefix("pub ")) else {
                continue;
            };
            let mut words = words(item).map(|(_, word)| word);
            let is_fn = item.contains("fn ");
            let name = words
                .find(|word| !["const", "enum", "fn", "struct", "trait", "type"].contains(word))
                .expect("a declaration has a name");
            if kept.is_none() {
                public.insert(name);
            } else if is_fn {
                names.fns.insert(name);
            } else if name != "mod" {
                names.others.insert(name);
            }
        }
        names.fns.remove("new");
        names.fns.retain(|name| !public.contains(name));
        names.others.retain(|name| !public.contains(name));
        names
    }

    /// The shipped lines of `text` that use one: a function through a value or a path, as a local
    /// may share its name, and any other by its word, as a pattern takes a field by it. An import
    /// is none, as a module may share its name too.
    fn uses<'t>(&self, text: &'t str) -> Vec<&'t str> {
        shipped(text)
            .filter(|line| !line.trim_start().starts_with("use "))
            .filter(|line| {
                words(line).any(|(before, word)| {
                    let reached = before.ends_with('.') || before.ends_with("::");
                    self.others.contains(word) || (reached && self.fns.contains(word))
                })
            })
            .map(str::trim)
            .collect()
    }
}

/// The words of a line of code, each after what stands before it.
fn words(line: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut at = 0;
    line.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter_map(move |word| {
            let start = at + line[at..].find(word)?;
            at = start + word.len();
            (!word.is_empty()).then_some((&line[..start], word))
        })
}

/// What the public surface `surface`, as `cargo surface` writes it, lists as `pub` and not exported;
/// `None` where it has no such list.
fn unexported(surface: &str) -> Option<Vec<&str>> {
    let mut lines = surface.lines();
    lines.find(|line| *line == "## Public but not exported")?;
    lines.find(|line| *line == "```text")?;
    let items: Vec<&str> = lines.take_while(|line| *line != "```").collect();
    Some(if items == ["(none)"] {
        Vec::new()
    } else {
        items
    })
}

#[test]
fn an_unexported_item_is_read_from_its_list_alone() {
    let surface = |list: &str| {
        format!(
            "```text\nAlign\n```\n\n## Public but not exported\n\nItems\n\n```text\n{list}\n```\n"
        )
    };
    assert_eq!(unexported(&surface("(none)")), Some(Vec::new()));
    assert_eq!(
        unexported(
            &surface("struct     core::Forest\nenum       core::Routes").replace('\n', "\r\n")
        ),
        Some(vec!["struct     core::Forest", "enum       core::Routes"])
    );
    assert_eq!(unexported("```text\nAlign\n```\n"), None);
}

/// CI holds the file to the tree, so what it lists is what the crates export.
#[test]
fn no_exported_signature_names_an_unexported_type() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/API_SURFACE.md");
    let surface = fs::read_to_string(path).unwrap();
    let leaks = unexported(&surface).expect("the surface lists what is not exported");
    assert!(leaks.is_empty(), "an app meets and cannot name {leaks:?}");
}

#[test]
fn a_use_of_parts_and_a_mark_are_found_in_shipped_code() {
    let text = "use palantir_core::parts::NodeId;\n// palantir_core::parts\n\
                pub(crate) use palantir_core::{Rect, parts};\n\
                use palantir_core::{\n    Size,\n    parts as insides,\n};\n\
                fn f(parts: Cut) -> parts::Tree { counterparts::g(parts.start) }\n\
                fn h(parts: Cut) -> usize { parts.start }\n\
                pub struct S {\n    #[doc(hidden)]\n    pub a: u8,\n\
                \x20   #[doc(alias = \"b\")]\n    pub b: u8,\n\
                \x20   #[doc(hidden, alias = \"c\")]\n    pub c: u8,\n}\n\
                #[cfg(test)]\nmod tests {\n    use palantir_core::parts::Tree;\n\
                \x20   #[doc(hidden)]\n    pub fn gated() {}\n}\n";
    assert_eq!(
        parts_uses(text),
        [
            "use palantir_core::parts::NodeId;",
            "pub(crate) use palantir_core::{Rect, parts};",
            "parts as insides,",
            "fn f(parts: Cut) -> parts::Tree { counterparts::g(parts.start) }"
        ]
    );
    assert_eq!(
        hiding_marks(text),
        ["#[doc(hidden)]", "#[doc(hidden, alias = \"c\")]"]
    );
}

#[test]
fn the_widgets_take_what_an_app_can_take() {
    let widgets = shipped_files("palantir-widgets");
    assert!(widgets.len() > 80, "{} files of the widgets", widgets.len());
    for Source { path, text } in &widgets {
        let uses = parts_uses(text);
        assert!(uses.is_empty(), "{} takes {uses:?}", path.display());
    }
}

/// `child` is public in one place, so its other declaration hides nothing. A gated item, a comment,
/// an import, a longer word and a local named as a function are no use.
#[test]
fn a_use_of_a_crate_only_name_is_found_in_shipped_code() {
    let api = "pub struct Seen<'a> {\n    pub size: Size,\n    pub(crate) rows: &'a [Row],\n}\n\
               pub(crate) struct Row {\n    pub(crate) child: Child,\n}\n\
               impl Seen<'_> {\n    pub(crate) const fn new() -> Self {\n\
               \x20   pub(super) fn slot(&self) -> f32 {\n\
               #[cfg(test)]\npub(crate) mod test_internals {\n    pub(crate) fn gated() {}\n}\n";
    let other = "impl Seen<'_> {\n    pub const fn child(&self, idx: usize) -> Child {\n";
    let names = CrateOnly::declared(&[api, other]);
    let expected = CrateOnly {
        fns: BTreeSet::from(["slot"]),
        others: BTreeSet::from(["Row", "rows"]),
    };
    assert_eq!(names, expected);
    let panel = "use crate::rows::Seen;\nlet Seen { size, rows } = children;\n\
                 // children.rows\nlet slot = Seen::new().child(0).arrows;\n\
                 \x20   let a = children.slot();\nlet b = Seen::slot(&children);\n\
                 children.fit(slot);\n\
                 #[cfg(test)]\nmod tests {\n    use crate::seen::Row;\n}\n";
    assert_eq!(
        names.uses(panel),
        [
            "let Seen { size, rows } = children;",
            "let a = children.slot();",
            "let b = Seen::slot(&children);"
        ]
    );
}

/// What else of core a panel uses is arithmetic on values an app has too, as the module order keeps
/// the tree and the passes from it.
#[test]
fn the_panels_learn_of_their_children_what_an_app_can() {
    let root = sources("palantir-core");
    let api = LAYOUT_API.map(|path| fs::read_to_string(root.join(path)).unwrap());
    let names = CrateOnly::declared(&api.each_ref().map(String::as_str));
    assert!(
        names.others.contains("child_rows"),
        "the scan reads the fields"
    );
    assert!(
        names.fns.contains("with_width_kept"),
        "the scan reads the methods"
    );
    let files = shipped_files("palantir-core");
    let mut panels = Vec::new();
    for Source { path, text } in &files {
        if path.starts_with("panels")
            && shipped(text).any(|line| line.starts_with("impl Layout for "))
        {
            let uses = names.uses(text);
            assert!(uses.is_empty(), "{} takes {uses:?}", path.display());
            panels.push(path);
        }
    }
    assert!(panels.len() >= 4, "the panels found are {panels:?}");
}

#[test]
fn no_item_is_hidden_from_the_docs() {
    for name in SHIPPED {
        let files = shipped_files(name);
        assert!(!files.is_empty(), "no file of {name}");
        for Source { path, text } in &files {
            let marks = hiding_marks(text);
            assert!(marks.is_empty(), "{name}: {} has {marks:?}", path.display());
        }
    }
}
