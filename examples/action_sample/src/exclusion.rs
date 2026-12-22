//! What an export of the sample must leave out: the files of authoring.

use godot::classes::{FileAccess, Os};
use godot::obj::Singleton;

/// The word `xtask export` passes after `--`. A game run by its player is
/// never given it, so it never looks.
const ASK: &str = "--check-exclusion";

/// The files of authoring that `xtask` puts beside the sample before its export.
const AUTHORING: [&str; 3] = [
    "res://Sample.fwks",
    "res://graphs/smith.fwdoc",
    "res://FRAMEWORKS_MIGRATION.md",
];

/// A file of the game that an export holds as it is: a reader that does not
/// see it would prove nothing by not seeing the others.
const HELD: &str = "res://action_sample.gdextension";

/// What the check found, or nothing when it was not asked for.
pub fn receipts() -> Vec<(&'static str, bool)> {
    let args = Os::singleton().get_cmdline_user_args();
    if !args.as_slice().iter().any(|arg| *arg == ASK) {
        return Vec::new();
    }
    let out = !AUTHORING.iter().any(|path| FileAccess::file_exists(*path));
    vec![
        ("export_reader_sees_the_game", FileAccess::file_exists(HELD)),
        ("exclusion_checked", out),
    ]
}
