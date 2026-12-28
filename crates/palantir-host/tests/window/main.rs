//! What only a real window shows: the text and the chords a system and its input method make of keys
//! and clicks. `cargo gate-window` runs it on a desktop a person is logged in to. It takes the focus
//! and turns a keyboard layout or an input method on for as long as it runs, so no other lane does.

#[cfg(windows)]
mod compositions;
#[cfg(target_os = "macos")]
mod input_source;
#[cfg(target_os = "macos")]
mod option_chords;
#[cfg(any(windows, target_os = "macos"))]
mod two_fields;

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    #[cfg(windows)]
    two_fields::run(compositions::check);
    #[cfg(target_os = "macos")]
    two_fields::run(option_chords::check);
}

#[cfg(not(any(windows, target_os = "macos")))]
#[expect(clippy::print_stdout, reason = "the report of the run")]
fn main() {
    println!("nothing to check: no case is written for this system");
}
