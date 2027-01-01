//! The module orders the `AGENTS.md` files state, held against every path of the shipped code: each
//! crate's top-level modules, and the submodules of `primitives`, `ui`, `gpu`, `host` and
//! `host::window_frames`. The compiler holds the order of the crates. The widgets themselves
//! keep no order, only no circle.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::iter;
use std::path::{Path, PathBuf};

/// The order, each tier importing only the tiers before it, as `AGENTS.md` draws it.
const CORE_ORDER: [&[&str]; 11] = [
    &["common"],
    &["primitives"],
    &[
        "animation",
        "text",
        "display",
        "window",
        "clipboard",
        "image_registry",
        "diagnostics",
        "effect",
        "panels",
    ],
    &["shape", "icons", "gpu_paint"],
    &["scene"],
    &["layout"],
    &["cascade"],
    &["damage", "input"],
    &["theme"],
    &["ui"],
    &["widget_core"],
];

/// What sits outside `palantir-core`'s order: what does not ship in the default build, and what
/// only exports the modules' items.
const CORE_OUTSIDE: [&str; 5] = ["golden", "internals", "parts", "suite_internals", "widget"];

const RENDER_ORDER: [&[&str]; 3] = [&["common"], &["renderer", "device"], &["gpu"]];

const RENDER_OUTSIDE: [&str; 4] = ["bench", "internals", "parts", "suite_internals"];

const HOSTS_ORDER: [&[&str]; 2] = [&["driver"], &["host"]];

const HOSTS_OUTSIDE: [&str; 2] = ["internals", "suite_internals"];

/// Each widget's theme file is of [`WIDGET_THEMES`], not of the widget whose folder holds it: the
/// theme is made of them, and every widget reads the theme.
const WIDGETS_ORDER: [&[&str]; 5] = [
    &["axis", "domain", "recipe"],
    &["layouts"],
    &[WIDGET_THEMES],
    &["theme"],
    &["widgets"],
];

/// The module the order reads for the files `widgets/<folder>/<widget>_theme.rs`.
const WIDGET_THEMES: &str = "widget_themes";

const WIDGETS_OUTSIDE: [&str; 3] = ["internals", "suite_internals", "tests_kit"];

/// `gpu`'s submodules in order, as `crates/palantir-render/src/gpu/AGENTS.md` draws it: leaves;
/// texel geometry; resources the pipelines draw from; atlas pool; pipelines; tenants that draw
/// through them; a frame's passes; the surfaces it paints; the backend.
const GPU_ORDER: [&[&str]; 9] = [
    &["debug_marker", "render_owner_id", "atlas_memory"],
    &["texel"],
    &["resource"],
    &["atlas"],
    &["pipeline"],
    &["raster", "backdrop"],
    &["frame"],
    &["surface"],
    &["wgpu_backend"],
];

/// What sits outside `gpu`'s order: the module root, its tests and benches, and the test and bench
/// devices.
const GPU_OUTSIDE: [&str; 5] = ["mod", "tests", "bench", "test_gpu", "bench_gpu"];

/// `primitives`' submodules in order, as `AGENTS.md` draws it.
const PRIMITIVES_ORDER: [&[&str]; 8] = [
    &["math", "preference", "reduction"],
    &["packed"],
    &["color"],
    &["geometry"],
    &["file"],
    &["brush", "identity", "layout", "text"],
    &["effect"],
    &["paint", "input"],
];

/// `ui`'s submodules in order, as `crates/palantir-core/src/ui/AGENTS.md` draws it.
const UI_ORDER: [&[&str]; 7] = [
    &[
        "edit_end",
        "frame_cause",
        "loop_policy",
        "overlay_close",
        "overlay_stack",
        "record_pass",
        "resolved_preferences",
        "ui_preferences",
    ],
    &[
        "end_event",
        "frame_asks",
        "frame_report",
        "host_facts",
        "resources",
        "window_settings",
    ],
    &["window", "assets"],
    &["commands", "value_event"],
    &["routing"],
    &UI_RECORDS,
    &["texel_surface"],
];

/// What records: the recorder, its handles and the `Ui` over it, which sits in the module root. One
/// concept, so its files name each other.
const UI_RECORDS: [&str; 15] = [
    "added_shape",
    "app",
    "frame",
    "frame_stats_readout",
    "handling",
    "inspected_widget",
    "layer_scope",
    "layout_reads",
    "mod",
    "recorder",
    "recorder_parts",
    "rows",
    "shown_frame",
    "Ui",
    "ui_parts",
];

/// `host`'s submodules in order: a window's frames name no host that runs them.
const HOST_ORDER: [&[&str]; 2] = [&["window_frames"], &HOSTS];

/// The hosts, and the parts of a composition root they share.
const HOSTS: [&str; 12] = [
    "arboard_clipboard",
    "harness",
    "headless_window",
    "host_core",
    "host_cpu",
    "host_device",
    "host_options",
    "offscreen",
    "realtime_clock",
    "system_preferences",
    "wake_signal",
    "winit",
];

/// `host::window_frames`' submodules in order, as `crates/palantir-host/src/host/AGENTS.md` draws
/// it: the module root names every part, and no part names the root.
const WINDOW_FRAMES_ORDER: [&[&str]; 4] = [
    &["frame_spec", "schedule", "screenshot_lane"],
    &["engines", "presenter", "update_rounds"],
    &["window_spec"],
    &["mod"],
];

/// One order: the crate and the path its modules sit under, its tiers, the one tier whose modules
/// may name each other, and what sits outside it.
#[derive(Clone, Copy, Debug)]
struct Order {
    krate: &'static str,
    prefix: &'static str,
    tiers: &'static [&'static [&'static str]],
    knot: &'static [&'static str],
    outside: &'static [&'static str],
}

const CORE: Order = Order {
    krate: "palantir-core",
    prefix: "crate::",
    tiers: &CORE_ORDER,
    knot: &[],
    outside: &CORE_OUTSIDE,
};

const RENDER: Order = Order {
    krate: "palantir-render",
    prefix: "crate::",
    tiers: &RENDER_ORDER,
    knot: &[],
    outside: &RENDER_OUTSIDE,
};

const HOSTS_CRATE: Order = Order {
    krate: "palantir-host",
    prefix: "crate::",
    tiers: &HOSTS_ORDER,
    knot: &[],
    outside: &HOSTS_OUTSIDE,
};

const WIDGETS: Order = Order {
    krate: "palantir-widgets",
    prefix: "crate::",
    tiers: &WIDGETS_ORDER,
    knot: &[],
    outside: &WIDGETS_OUTSIDE,
};

const GPU: Order = Order {
    krate: "palantir-render",
    prefix: "crate::gpu::",
    tiers: &GPU_ORDER,
    knot: &[],
    outside: &GPU_OUTSIDE,
};

const PRIMITIVES: Order = Order {
    krate: "palantir-core",
    prefix: "crate::primitives::",
    tiers: &PRIMITIVES_ORDER,
    knot: &[],
    outside: &["mod"],
};

const UI: Order = Order {
    krate: "palantir-core",
    prefix: "crate::ui::",
    tiers: &UI_ORDER,
    knot: &UI_RECORDS,
    outside: &["bench", "tests"],
};

const HOST: Order = Order {
    krate: "palantir-host",
    prefix: "crate::host::",
    tiers: &HOST_ORDER,
    knot: &HOSTS,
    outside: &["mod"],
};

const WINDOW_FRAMES: Order = Order {
    krate: "palantir-host",
    prefix: "crate::host::window_frames::",
    tiers: &WINDOW_FRAMES_ORDER,
    knot: &[],
    outside: &[],
};

impl Order {
    /// The folder the order's modules lie in.
    fn folder(self) -> PathBuf {
        self.prefix
            .split("::")
            .skip(1)
            .fold(sources(self.krate), |folder, module| folder.join(module))
    }

    fn tier(self, module: &str) -> Option<usize> {
        self.tiers.iter().position(|tier| tier.contains(&module))
    }

    /// Whether code of `module` may name `target`.
    fn allows(self, module: &str, target: &str) -> bool {
        let from = self.tier(module).expect("a module of the order");
        module == target
            || self.tier(target).is_some_and(|to| to < from)
            || (self.knot.contains(&module) && self.knot.contains(&target))
    }
}

/// The sources of the crate `name` of the workspace.
pub(super) fn sources(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(name)
        .join("src")
}

/// The gates of what does not ship.
const GATES: [&str; 3] = [
    "#[cfg(test)]",
    "#[cfg(feature = \"internals\")]",
    "#[cfg(feature = \"suite-internals\")]",
];

/// The lines of code of a file that ship: all but its comments and its gated inline modules, a
/// `mod internals` or a `mod tests`, which may reach past the order as a bench and a test do. A
/// gated module ends at the brace `rustfmt` puts at the start of its line. By lines, so a checkout
/// with CRLF line endings, as a Windows runner's is, reads as any other.
pub(super) fn shipped(text: &str) -> impl Iterator<Item = &str> {
    let mut lines = text.lines();
    let mut gated = false;
    iter::from_fn(move || {
        loop {
            let line = lines.next()?;
            let item = ["pub(crate) ", "pub "]
                .iter()
                .find_map(|visibility| line.strip_prefix(visibility))
                .unwrap_or(line);
            if gated && item.starts_with("mod ") && item.ends_with('{') {
                lines.find(|line| *line == "}");
            }
            gated = GATES.contains(&line) || (gated && line.starts_with("#["));
            if !line.trim_start().starts_with("//") {
                return Some(line);
            }
        }
    })
}

/// The shipped lines that name a module past the order's sight: `super::` and `palantir::`.
fn relative_paths(text: &str) -> Vec<&str> {
    shipped(text)
        .filter(|line| {
            ["super::", "palantir::"]
                .iter()
                .any(|path| line.contains(path))
        })
        .collect()
}

/// Each module under the path `prefix` that the shipped code of `text` names, and `{` for a path
/// that hides the modules it names: a grouped one, and an import of the prefix's own module, whose
/// name then leads to them.
fn named_modules<'a>(prefix: &str, text: &'a str) -> impl Iterator<Item = &'a str> {
    let parent = prefix.trim_end_matches("::");
    shipped(text)
        .flat_map(move |line| {
            // A macro's `$crate` path names what the crate exports, wherever it lies.
            line.match_indices(parent)
                .filter(move |&(at, _)| !line[..at].ends_with('$'))
                .map(move |(at, _)| &line[at + parent.len()..])
        })
        .filter_map(|rest| {
            let Some(path) = rest.strip_prefix("::") else {
                let imported = rest.starts_with(';') || rest.starts_with(" as ");
                return imported.then_some("{");
            };
            if path.starts_with('{') {
                return Some("{");
            }
            path.split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
        })
}

/// Each target of `order`'s paths that `module`'s code `text` names and may not: a module not
/// before it, `{` for a grouped path, and one with no place in the order, as an item `lib.rs`
/// re-exports, whose module the path hides.
fn edges_against_order<'a>(order: Order, module: &str, text: &'a str) -> Vec<&'a str> {
    named_modules(order.prefix, text)
        .filter(|target| !order.allows(module, target))
        .collect()
}

/// A circle among modules, by the ones each imports, in import order; `None` where there is none.
fn circle(mut imports: BTreeMap<String, BTreeSet<String>>) -> Option<Vec<String>> {
    // What imports no module left is on no circle; taking those out until none goes leaves only
    // modules that lead into one.
    loop {
        let left: BTreeSet<String> = imports.keys().cloned().collect();
        imports.retain(|_, targets| !targets.is_disjoint(&left));
        if imports.len() == left.len() {
            break;
        }
    }
    let mut path = vec![imports.keys().next()?.clone()];
    loop {
        let next = imports[path.last().unwrap()]
            .iter()
            .find(|target| imports.contains_key(*target))
            .unwrap();
        if let Some(at) = path.iter().position(|module| module == next) {
            return Some(path.split_off(at));
        }
        path.push(next.clone());
    }
}

/// A bench or a test sits outside the order wherever its file lies, as a file of its own or a
/// folder of them.
pub(super) fn ships(path: &Path) -> bool {
    !path.components().any(|part| {
        let part = part.as_os_str();
        ["tests", "tests.rs", "bench", "bench.rs"]
            .iter()
            .any(|name| part == *name)
    })
}

/// `text` with each path of a widget's theme file led through [`WIDGET_THEMES`].
fn with_widget_themes(text: &str) -> String {
    const WIDGETS: &str = "crate::widgets::";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(WIDGETS) {
        let (before, path) = rest.split_at(at);
        out.push_str(before);
        let mut names = path[WIDGETS.len()..].splitn(3, "::");
        let file = names.nth(1).unwrap_or_default();
        let file = file
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap();
        if file.ends_with("_theme") {
            write!(out, "crate::{WIDGET_THEMES}::{file}").unwrap();
            let at = path.find(file).unwrap();
            rest = &path[at + file.len()..];
        } else {
            out.push_str(WIDGETS);
            rest = &path[WIDGETS.len()..];
        }
    }
    out.push_str(rest);
    out
}

/// Whether `path`, from the sources of the widgets, is a widget's theme file.
fn is_widget_theme(path: &Path) -> bool {
    path.starts_with("widgets")
        && path
            .file_stem()
            .is_some_and(|stem| stem.to_str().unwrap().ends_with("_theme"))
}

/// The module a file lies in, by its path from the folder of the modules.
fn module_of(path: &Path) -> &str {
    if is_widget_theme(path) {
        return WIDGET_THEMES;
    }
    let top = path.components().next().unwrap().as_os_str();
    top.to_str().unwrap().trim_end_matches(".rs")
}

pub(super) fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    files
}

/// The scan names what it should: an edge to the right of a module, an edge inside a tier and a
/// target with no place in the order, and not an edge to the left, one of the module itself, a
/// comment or a gated module.
#[test]
fn the_scan_finds_an_edge_against_the_order() {
    let text = "use crate::widget_core::a::A;\n\
                use crate::theme::Theme;\n\
                use crate::ui::b::B;\n\
                use crate::App;\n\
                // crate::host::c\n\
                fn f() { crate::driver::d(); }\n\
                #[cfg(test)]\nmod tests {\n    use crate::widgets::e::E;\n}\n";
    assert_eq!(
        edges_against_order(CORE, "ui", text),
        ["widget_core", "App", "driver"]
    );
    for (module, text, against) in [
        ("damage", "use crate::input::f::F;\n", "input"),
        ("theme", "use crate::renderer::a::A;\n", "renderer"),
        ("icons", "use crate::shape::a::A;\n", "shape"),
        ("primitives", "use crate::Theme;\n", "Theme"),
    ] {
        assert_eq!(
            edges_against_order(CORE, module, text),
            [against],
            "{module}"
        );
    }
    assert_eq!(
        edges_against_order(CORE, "ui", "use crate::{host::g::G, common::h::H};\n"),
        ["{"]
    );
    assert_eq!(
        edges_against_order(
            CORE,
            "ui",
            "#[cfg(test)]\nmod tests;\nuse crate::host::i::I;\n"
        ),
        ["host"],
        "a gated declaration closes nothing"
    );
    assert_eq!(
        edges_against_order(
            CORE,
            "ui",
            "use crate::widget_core::j::J;\r\n\
             #[cfg(test)]\r\nmod tests {\r\n    use crate::host::k::K;\r\n}\r\n\
             use crate::driver::d::D;\r\n"
        ),
        ["widget_core", "driver"],
        "CRLF line endings end a gated module too, and what follows it ships"
    );
    assert_eq!(
        edges_against_order(
            CORE,
            "ui",
            "#[cfg(feature = \"internals\")]\r\npub(crate) mod internals {\r\n\
             use crate::host::l::L;\r\n}\r\n\
             #[cfg(feature = \"suite-internals\")]\r\n#[doc(hidden)]\r\npub mod suite_internals {\r\n\
             use crate::host::m::M;\r\n}\r\n"
        ),
        Vec::<&str>::new(),
        "and each other gated module is left out"
    );
}

/// A bench and a test are left out as a file and as a folder, and nothing else is: a shipped
/// folder named after a study is held to the order.
#[test]
fn a_bench_or_a_test_ships_nothing_and_a_study_folder_ships() {
    for (path, ships_it) in [
        ("damage/bench.rs", false),
        ("damage/bench/mod.rs", false),
        ("damage/bench/sweep/player.rs", false),
        ("damage/tests.rs", false),
        ("damage/tests/arena.rs", false),
        ("damage/sweep/player.rs", true),
        ("damage/engine.rs", true),
    ] {
        assert_eq!(ships(Path::new(path)), ships_it, "{path}");
    }
}

/// Each module has a place, in its order or outside it, and no shipped line of one names a module it
/// may not: each crate's top-level modules over its `src`, and each module with an order of its own
/// over its folder.
#[test]
fn no_module_imports_against_the_order() {
    for (order, files_min) in [
        (CORE, 300),
        (RENDER, 100),
        (HOSTS_CRATE, 50),
        (WIDGETS, 80),
        (PRIMITIVES, 100),
        (GPU, 100),
        (UI, 40),
        (HOST, 40),
        (WINDOW_FRAMES, 10),
    ] {
        let root = order.folder();
        let mut files = 0;
        for path in rust_files(&root) {
            let relative = path.strip_prefix(&root).unwrap();
            let module = module_of(relative);
            if module == "lib" || order.outside.contains(&module) {
                continue;
            }
            assert!(
                order.tier(module).is_some(),
                "{module} has no place in the order"
            );
            if !ships(relative) {
                continue;
            }
            files += 1;
            let text = with_widget_themes(&fs::read_to_string(&path).unwrap());
            assert_eq!(
                relative_paths(&text),
                Vec::<&str>::new(),
                "{} hides a module from the order",
                relative.display()
            );
            let against = edges_against_order(order, module, &text);
            assert!(
                against.is_empty(),
                "{} imports {against:?} against the order",
                relative.display()
            );
        }
        assert!(
            files > files_min,
            "the scan reads the tree, not {files} files"
        );
    }
}

/// A path to a widget's theme file leads through the themes' module, whole or to an item, and every
/// other path stays.
#[test]
fn a_widgets_theme_file_is_read_as_a_module_of_its_own() {
    let text = "use crate::widgets::tabs::tabs_theme::TabsTheme;\n\
                use crate::widgets::menu::menu_item_theme;\n\
                use crate::widgets::tabs::tab_chip::TabChip;\n\
                use crate::widgets::text::Text;\n";
    assert_eq!(
        with_widget_themes(text),
        "use crate::widget_themes::tabs_theme::TabsTheme;\n\
         use crate::widget_themes::menu_item_theme;\n\
         use crate::widgets::tabs::tab_chip::TabChip;\n\
         use crate::widgets::text::Text;\n"
    );
    for (path, module) in [
        ("widgets/tabs/tabs_theme.rs", WIDGET_THEMES),
        ("widgets/tabs/tab_chip.rs", "widgets"),
        ("theme/widgets_theme.rs", "theme"),
    ] {
        assert_eq!(module_of(Path::new(path)), module, "{path}");
    }
}

/// The widgets import each other in no circle, so each is read and changed apart, and neither do
/// their theme files.
#[test]
fn no_widgets_import_each_other_in_a_circle() {
    let root = sources("palantir-widgets");
    let mut widgets = BTreeMap::<String, BTreeSet<String>>::new();
    let mut themes = widgets.clone();
    for path in rust_files(&root.join("widgets")) {
        let relative = path.strip_prefix(&root).unwrap();
        let (imports, prefix, module) = if is_widget_theme(relative) {
            let file = relative.file_stem().unwrap().to_str().unwrap();
            (&mut themes, "crate::widget_themes::", file)
        } else {
            let inner = relative.strip_prefix("widgets").unwrap();
            (&mut widgets, "crate::widgets::", module_of(inner))
        };
        if module == "mod" || !ships(relative) {
            continue;
        }
        let text = with_widget_themes(&fs::read_to_string(&path).unwrap());
        let targets = imports.entry(module.to_owned()).or_default();
        for target in named_modules(prefix, &text) {
            assert_ne!(target, "{", "{} groups its imports", relative.display());
            if target != module {
                targets.insert(target.to_owned());
            }
        }
    }
    for (imports, module, target) in [
        (&widgets, "menu", "popup"),
        (&themes, "menu_theme", "menu_item_theme"),
    ] {
        assert!(
            imports[module].contains(target),
            "the scan reads the imports of {module}"
        );
    }
    assert_eq!(circle(widgets), None);
    assert_eq!(circle(themes), None);
}

/// A chain and a diamond hold no circle; a pair and a ring of three are named whole, without the
/// module that leads into them or the one they lead to.
#[test]
fn a_circle_is_named_by_its_modules_alone() {
    type Imports = &'static [(&'static str, &'static [&'static str])];
    let cases: [(Imports, Option<&[&str]>); 5] = [
        (&[], None),
        (&[("a", &["b"]), ("b", &["c"]), ("c", &[])], None),
        (
            &[("a", &["b", "c"]), ("b", &["d"]), ("c", &["d"]), ("d", &[])],
            None,
        ),
        (&[("a", &["b"]), ("b", &["a"])], Some(&["a", "b"])),
        (
            &[
                ("a", &["b"]),
                ("b", &["c"]),
                ("c", &["d"]),
                ("d", &["b", "e"]),
                ("e", &[]),
            ],
            Some(&["b", "c", "d"]),
        ),
    ];
    for (edges, want) in cases {
        let imports = edges
            .iter()
            .map(|(module, targets)| {
                let targets = targets.iter().map(|&target| target.to_owned()).collect();
                ((*module).to_owned(), targets)
            })
            .collect();
        let got = circle(imports);
        let got: Option<Vec<&str>> = got
            .as_ref()
            .map(|ring| ring.iter().map(String::as_str).collect());
        assert_eq!(got.as_deref(), want, "{edges:?}");
    }
}

/// The gpu scan reads paths under `crate::gpu` alone: an edge to a later submodule, the module
/// itself imported, which hides one, and none to an earlier submodule or past the module.
#[test]
fn the_gpu_scan_finds_an_edge_against_its_order() {
    let text = "use crate::gpu::resource::a::A;\n\
                use crate::gpu::wgpu_backend::B;\n\
                use crate::renderer::c::C;\n";
    assert_eq!(edges_against_order(GPU, "atlas", text), ["wgpu_backend"]);
    for hidden in ["use crate::gpu;\n", "use crate::gpu as device;\n"] {
        assert_eq!(edges_against_order(GPU, "atlas", hidden), ["{"], "{hidden}");
    }
    let text = "use crate::gpu::test_gpu::TestGpu;\n";
    assert_eq!(edges_against_order(GPU, "atlas", text), ["test_gpu"]);
}

/// The modules that record name each other, the `Ui` in their module root among them, and a module
/// below names none of them.
#[test]
fn the_ui_scan_lets_what_records_name_itself_alone() {
    let text = "use crate::ui::Ui;\n\
                use crate::ui::rows::a::A;\n\
                use crate::ui::window::Window;\n";
    for (module, against) in [
        ("recorder", [].as_slice()),
        ("mod", &[]),
        ("window", &["Ui", "rows"]),
        ("routing", &["Ui", "rows"]),
    ] {
        assert_eq!(edges_against_order(UI, module, text), against, "{module}");
    }
}

/// A part of a window's frames names no other part of its tier, none names the root's
/// `WindowFrames`, and none names a host, which may name them and each other.
#[test]
fn the_host_scan_keeps_the_frames_below_the_hosts() {
    let text = "use crate::host::window_frames::WindowFrames;\n\
                use crate::host::host_cpu::HostCpu;\n";
    for (module, against) in [("window_frames", ["host_cpu"].as_slice()), ("harness", &[])] {
        assert_eq!(edges_against_order(HOST, module, text), against, "{module}");
    }

    let text = "use crate::host::window_frames::WindowFrames;\n\
                use crate::host::window_frames::presenter::Presenter;\n\
                use crate::host::window_frames::schedule::FramePlan;\n";
    for (part, against) in [
        ("engines", ["WindowFrames", "presenter"].as_slice()),
        ("schedule", &["WindowFrames", "presenter"]),
        ("window_spec", &["WindowFrames"]),
    ] {
        assert_eq!(
            edges_against_order(WINDOW_FRAMES, part, text),
            against,
            "{part}"
        );
    }
}

/// A path that hides its module is found in code, and not in a comment or a gated module.
#[test]
fn a_relative_path_is_found_in_shipped_code() {
    let text = "use super::a::A;\n\
                // as super::b does\n\
                fn f() { palantir::c(); }\n\
                #[cfg(test)]\nmod tests {\n    use super::*;\n}\n";
    assert_eq!(
        relative_paths(text),
        ["use super::a::A;", "fn f() { palantir::c(); }"]
    );
}
