use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::{env, fs, process, vec};

use palantir::glam::UVec2;
use palantir::internals::headless_test_gpu;
use palantir::{
    App, Button, Commands, Configure, ErrorChain, Frame, Image, Menu, MenuItem, Palette, Panel,
    SizeSpec, SrgbaU8, Text, Window, WindowSettings, WindowToken, WinitHost,
};

use crate::error::{RunError, ShotError};
use crate::folders::Folders;
use crate::program::Program;
use crate::script::Script;

/// Two pages: one with a menu, one with a text.
#[derive(Debug)]
struct Sample {
    page: usize,
}

impl App for Sample {
    type Action = ();

    fn update(&mut self, _: &Window, _: vec::Drain<'_, ()>, _: &mut Commands<()>) {}

    fn record(&self, frame: Frame<'_, ()>) {
        let ui = frame.begin(WindowSettings::default());
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(8.0)
            .show(ui, |ui| {
                if self.page == 0 {
                    let edit = Button::new().label("Edit ▾").show(ui);
                    Menu::below(&edit).show(ui, |ui| {
                        for item in ["Copy", "Paste", "Delete"] {
                            MenuItem::new(item).id_salt(item).show(ui);
                        }
                    });
                } else {
                    Text::new("nothing to press").show(ui);
                }
            });
    }
}

fn sample() -> Program<Sample> {
    Program {
        name: "sample",
        pages: vec!["Menu", "Plain"],
        open: |page, _assets| Sample { page },
        is_busy: |_| false,
        host: WinitHost::builder(WindowToken(0)),
    }
}

/// An app whose button comes when its thread is done.
#[derive(Debug, Default)]
struct Late {
    done: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Late {
    fn is_busy(&self) -> bool {
        !self.done.load(Ordering::Acquire)
    }
}

impl App for Late {
    type Action = ();

    fn update(&mut self, window: &Window, _: vec::Drain<'_, ()>, _: &mut Commands<()>) {
        self.thread.get_or_insert_with(|| {
            let (done, waker) = (Arc::clone(&self.done), window.waker());
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(50));
                done.store(true, Ordering::Release);
                waker.wake();
            })
        });
    }

    fn record(&self, frame: Frame<'_, ()>) {
        let ui = frame.begin(WindowSettings::default());
        if !self.is_busy() {
            Button::new().label("Done").show(ui);
        }
    }
}

/// A script waits for the work of an app off its frames, so its first step finds what comes of it.
#[test]
fn a_script_waits_for_the_apps_work() {
    let program = Program {
        name: "late",
        pages: vec!["Only"],
        open: |_, _| Late::default(),
        is_busy: Late::is_busy,
        host: WinitHost::builder(WindowToken(0)),
    };
    let scratch = Scratch::new("late");
    let script = Script::parse("size 200x100\nclick \"Done\"\n").unwrap();
    let gpu = headless_test_gpu();
    program
        .play(gpu.handles(), &script, folders(&scratch), &mut Vec::new())
        .unwrap();
}

/// A folder of its own under the system's temporary one, removed when it drops.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("palantir-shot-{name}-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

/// Pictures into `out`, compared with the ones in `earlier`.
fn against<'a>(out: &'a Scratch, earlier: &'a Scratch) -> Folders<'a> {
    Folders {
        out: &out.0,
        against: Some(&earlier.0),
    }
}

/// Pictures into `scratch`, compared with none.
fn folders(scratch: &Scratch) -> Folders<'_> {
    Folders {
        out: &scratch.0,
        against: None,
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// A script that names a page, opens the menu on it and shoots writes a PNG of the window's
/// physical size, 640 × 400 at scale 1, whose legend lists the menu's items; an unknown page and
/// a failed step are refused, the step by its line.
#[test]
fn a_script_shoots_the_open_menu() {
    let gpu = headless_test_gpu();
    let scratch = Scratch::new("popup");
    let script =
        Script::parse("size 640x400\npage \"MENU\"\nclick \"Edit ▾\"\nshot popup\nprobe 1,1\n")
            .unwrap();
    let mut report = Vec::new();
    sample()
        .play(gpu.handles(), &script, folders(&scratch), &mut report)
        .unwrap();
    let report = String::from_utf8(report).unwrap();
    let path = scratch.0.join("popup.png");
    let png = Image::from_png(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(png.size(), UVec2::new(640, 400));
    let head = format!("shot {} 640x400 region 0,0,640,400 scale 1", path.display());
    assert!(report.starts_with(&head), "{report}");
    for item in ["Copy", "Paste", "Delete"] {
        assert!(
            report.contains(&format!("  \"{item}\" ")),
            "{item}: {report}"
        );
    }
    // The window's ground fills the corner.
    let SrgbaU8 { r, g, b, a } = Palette::DARK.window_bg.to_srgba8();
    let probed = format!("\nprobe 1,1 #{r:02x}{g:02x}{b:02x}{a:02x}\n");
    assert!(report.ends_with(&probed), "{report}");

    let unknown = Script::parse("page \"nowhere\"").unwrap();
    let refused = sample().play(gpu.handles(), &unknown, folders(&scratch), &mut Vec::new());
    assert!(matches!(refused, Err(ShotError::Page(_))));
    assert!(
        refused.unwrap_err().to_string().contains("\"Menu\""),
        "an unknown page lists the pages"
    );

    // A failed line names itself, and the chain prints why under it once.
    let missing = Script::parse("size 640x400\nclick \"Nothing here\"").unwrap();
    let refused = sample()
        .play(gpu.handles(), &missing, folders(&scratch), &mut Vec::new())
        .unwrap_err();
    let ShotError::Play { line: 2, source } = &refused else {
        panic!("{refused:?}");
    };
    let why = source.to_string();
    assert_eq!(
        ErrorChain(&RunError::from(refused)).to_string(),
        format!("line 2 failed\ncaused by: {why}")
    );
}

/// A region of 50 × 10 at zoom 2 is 100 × 20, which a largest side of 100 takes; at zoom 3 its 150
/// is refused by its line. A window past the device's largest texture is refused before it opens.
#[test]
fn a_picture_past_the_largest_side_is_refused() {
    let gpu = headless_test_gpu();
    let scratch = Scratch::new("large");
    let play = |text: &str| {
        let script = Script::parse(text).unwrap();
        sample().play(gpu.handles(), &script, folders(&scratch), &mut Vec::new())
    };
    let zoomed = |zoom: u32| {
        play(&format!(
            "size 480x200\nmax-side 100\nshot part region 10,10,50,10 zoom {zoom}\n"
        ))
    };
    zoomed(2).unwrap();
    let png = Image::from_png(&fs::read(scratch.0.join("part.png")).unwrap()).unwrap();
    assert_eq!(png.size(), UVec2::new(100, 20));
    let refused = zoomed(3).unwrap_err();
    assert!(
        matches!(
            refused,
            ShotError::TooLarge {
                line: 3,
                side: 150,
                max_side: 100
            }
        ),
        "{refused:?}"
    );

    let side_max = gpu.handles().max_texture_dimension();
    let past = side_max.get() + 1;
    let refused = play(&format!("size 10x{past}\n")).unwrap_err();
    assert!(
        matches!(refused, ShotError::WindowTooLarge { size, side_max: held }
            if size == UVec2::new(10, past) && held == side_max),
        "{refused:?}"
    );
}

/// A script shot twice against itself reports the same picture; shot again on another page it
/// reports the pixels that moved and writes the marked difference beside the picture. A run into
/// the folder it compares with, by any name, is refused with the earlier picture untouched.
#[test]
fn a_shot_compares_with_an_earlier_run() {
    let gpu = headless_test_gpu();
    let first = Scratch::new("first");
    let second = Scratch::new("second");
    let script =
        |page: &str| Script::parse(&format!("size 480x200\npage \"{page}\"\nshot view\n")).unwrap();
    sample()
        .play(
            gpu.handles(),
            &script("menu"),
            folders(&first),
            &mut Vec::new(),
        )
        .unwrap();

    let mut report = Vec::new();
    sample()
        .play(
            gpu.handles(),
            &script("menu"),
            against(&second, &first),
            &mut report,
        )
        .unwrap();
    let report = String::from_utf8(report).unwrap();
    let earlier = first.0.join("view.png");
    assert!(
        report.contains(&format!("  against {}: the same", earlier.display())),
        "{report}"
    );
    assert!(!second.0.join("view.diff.png").exists());

    let mut report = Vec::new();
    sample()
        .play(
            gpu.handles(),
            &script("plain"),
            against(&second, &first),
            &mut report,
        )
        .unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains("pixels differ, by at most"), "{report}");
    assert!(second.0.join("view.diff.png").exists());

    // The same picture again leaves no difference of the run before.
    sample()
        .play(
            gpu.handles(),
            &script("menu"),
            against(&second, &first),
            &mut Vec::new(),
        )
        .unwrap();
    assert!(!second.0.join("view.diff.png").exists());

    let mut report = Vec::new();
    let other = Script::parse("size 160x100\nshot view\n").unwrap();
    sample()
        .play(gpu.handles(), &other, against(&second, &first), &mut report)
        .unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains(": 480x200, another size"), "{report}");
    let mut report = Vec::new();
    let unseen = Script::parse("size 160x100\nshot unseen\n").unwrap();
    sample()
        .play(
            gpu.handles(),
            &unseen,
            against(&second, &first),
            &mut report,
        )
        .unwrap();
    assert!(String::from_utf8(report).unwrap().contains(": missing"));

    let kept = fs::read(&earlier).unwrap();
    let respelled = second.0.join("..").join(first.0.file_name().unwrap());
    for out in [&first.0, &respelled] {
        let refused = sample()
            .play(
                gpu.handles(),
                &script("plain"),
                Folders {
                    out,
                    against: Some(&first.0),
                },
                &mut Vec::new(),
            )
            .unwrap_err();
        assert!(
            matches!(&refused, ShotError::SameFolder(path) if path == out),
            "{refused:?}"
        );
    }
    assert!(fs::read(&earlier).unwrap() == kept, "the earlier picture");
    let absent = Folders {
        out: &second.0,
        against: Some(&first.0.join("absent")),
    };
    sample()
        .play(gpu.handles(), &unseen, absent, &mut Vec::new())
        .unwrap();

    // An earlier picture that is not a PNG is a read failure that names it, not a missing one
    // or a failed write.
    let broken = first.0.join("broken.png");
    fs::write(&broken, b"not a png").unwrap();
    let broken_script = Script::parse("size 160x100\nshot broken\n").unwrap();
    let refused = sample()
        .play(
            gpu.handles(),
            &broken_script,
            against(&second, &first),
            &mut Vec::new(),
        )
        .unwrap_err();
    assert!(
        matches!(&refused, ShotError::Read { path, .. } if *path == broken),
        "{refused:?}"
    );
}
