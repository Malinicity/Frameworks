//! Room on the volumes authoring writes to.

use std::path::Path;

/// The free bytes of the volume `path` is on, as the system answers for the
/// nearest folder of it that exists. Nothing for a path that names no volume.
pub(super) fn free(path: &Path) -> Option<u64> {
    if !path.is_absolute() {
        return None;
    }
    let held = path.ancestors().find(|held| held.is_dir())?;
    debugger::free_bytes(held).ok()
}

#[cfg(test)]
mod tests {
    use super::free;
    use std::path::Path;

    #[test]
    fn a_path_has_the_free_space_of_the_nearest_folder_of_it() {
        let temp = std::env::temp_dir();
        assert!(free(&temp).is_some_and(|bytes| bytes > 0));
        let missing = temp.join("frameworks-no-such-folder").join("below");
        assert!(free(&missing).is_some());
        assert_eq!(free(Path::new("relative")), None);
    }
}
