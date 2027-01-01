//! The boundary between an app and palantir's insides: no exported signature names a type that is not
//! exported, no item hides behind a mark, the widgets, the layouts and their tests stand on the
//! public API alone, so an app can write and test any of them, and core knows none of the layouts.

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

/// The lines of code of `text`, its tests among them, that name a module `parts`, which the facade
/// does not export: in a path, or in an import, whose braces list it alone. A value may be named so.
fn parts_uses(text: &str) -> Vec<&str> {
    let mut uses = Vec::new();
    let mut importing = false;
    let code = text.lines().map(str::trim);
    for line in code.filter(|line| !line.starts_with("//")) {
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

/// The layouts of `palantir-widgets` and what they are set to.
const LAYOUTS: [&str; 7] = [
    "CanvasLayout",
    "GridCell",
    "GridLayout",
    "Justify",
    "Stack",
    "Track",
    "WrapStack",
];

/// The lines of code of `text`, its tests among them, that name one of [`LAYOUTS`].
fn layout_uses(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//"))
        .filter(|line| {
            line.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| LAYOUTS.contains(&word))
        })
        .collect()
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
fn a_use_of_parts_is_found_in_all_code_and_a_mark_in_what_ships() {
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
            "fn f(parts: Cut) -> parts::Tree { counterparts::g(parts.start) }",
            "use palantir_core::parts::Tree;"
        ]
    );
    assert_eq!(
        hiding_marks(text),
        ["#[doc(hidden)]", "#[doc(hidden, alias = \"c\")]"]
    );
}

/// The widgets' tests too: `parts` ships, so the lane that builds them with no feature on lets it
/// by.
#[test]
fn the_widgets_take_what_an_app_can_take() {
    let root = sources("palantir-widgets");
    let widgets = rust_files(&root);
    assert!(
        widgets.iter().any(|path| path.ends_with("tests.rs")),
        "no test of the widgets"
    );
    assert!(widgets.len() > 80, "{} files of the widgets", widgets.len());
    for path in &widgets {
        let text = fs::read_to_string(path).unwrap();
        let uses = parts_uses(&text);
        assert!(uses.is_empty(), "{} takes {uses:?}", path.display());
    }
}

#[test]
fn a_use_of_a_layout_is_found_in_code_alone() {
    let text = "use palantir_widgets::{Rect, Stack};\n// Stack\n/// A [`Track`].\n\
                let stack = ClipStack::new();\nlet row = Stack::row();\n";
    assert_eq!(
        layout_uses(text),
        [
            "use palantir_widgets::{Rect, Stack};",
            "let row = Stack::row();"
        ]
    );
}

/// Core runs any `Layout` and names none of palantir's own, in its tests neither, so it can favor
/// none of them. That they take no more than an app's can is the compiler's to hold.
#[test]
fn core_names_no_layout_of_the_widgets() {
    let core = sources("palantir-core");
    let files = rust_files(&core);
    assert!(files.len() > 300, "{} files of core", files.len());
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        let uses = layout_uses(&text);
        assert!(uses.is_empty(), "{} names {uses:?}", path.display());
    }
    let layouts = sources("palantir-widgets").join("layouts");
    for name in LAYOUTS {
        let declares = format!(" {name} {{");
        let declared = rust_files(&layouts).iter().any(|path| {
            let text = fs::read_to_string(path).unwrap();
            text.lines().any(|line| {
                line.starts_with("pub ")
                    && (line.contains(&declares) || line.ends_with(&format!("{name};")))
            })
        });
        assert!(declared, "{name} is no layout of the widgets any more");
    }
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
