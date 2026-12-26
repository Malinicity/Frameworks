//! What Frameworks calls the files it builds and exports. The editor and the
//! tools take these names from here.

use std::path::Path;

/// What the name of every shared library ends with.
pub const LIBRARY_SUFFIX: &str = ".so";
/// What the library of a game starts with; its number follows.
pub const GAME_PREFIX: &str = "libframeworks_game";
/// What a library of the tools starts with, which no game carries.
pub const TOOLS_PREFIX: &str = "libframeworks_tools";
/// What a library of the application's own engine runs starts with.
pub const DEVELOPMENT_PREFIX: &str = "libframeworks_development";
/// The library of the tools, as it is laid out in a temporary project.
pub const TOOLS_LIBRARY: &str = "libframeworks_tools.so";
/// The library of the engine runs, as it stands beside the installed program.
pub const DEVELOPMENT_LIBRARY: &str = "libframeworks_development.so";
/// The same library as Cargo builds it, in `development/<profile>`.
pub const BUILT_LIBRARY: &str = "libframeworks.so";
/// The tag of this system in the entries of an extension descriptor.
pub const DESCRIPTOR_TAG: &str = "linux";
/// The features by which the engine names this system.
pub const ENGINE_FEATURES: [&str; 2] = [DESCRIPTOR_TAG, "linuxbsd"];
/// The platform of the export presets that make a game for this system.
pub const PRESET_PLATFORM: &str = "Linux";
/// What the name of an exported program ends with.
pub const PROGRAM_EXTENSION: &str = "x86_64";

/// Whether `path` is named as an exported program is.
pub fn is_program(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == PROGRAM_EXTENSION)
}

/// The descriptor entry of the library at `place`, a path under `res://`, for
/// the build `features`.
pub(crate) fn descriptor_entry(features: &str, place: &str) -> String {
    [
        DESCRIPTOR_TAG,
        ".",
        features,
        ".x86_64 = \"res://",
        place,
        "\"\n",
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::{descriptor_entry, is_program};
    use std::path::Path;

    #[test]
    fn a_program_is_told_by_its_whole_extension() {
        assert!(is_program(Path::new("/out/game.x86_64")));
        for other in ["/out/game", "/out/game.X86_64", "/out/game.bin", ".x86_64"] {
            assert!(!is_program(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn an_entry_names_its_system_build_and_library() {
        assert_eq!(
            descriptor_entry("debug", "bin/liba.so"),
            "linux.debug.x86_64 = \"res://bin/liba.so\"\n"
        );
    }
}
