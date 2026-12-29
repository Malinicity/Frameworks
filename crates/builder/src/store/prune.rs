//! Old generations go before another is built: each is a whole library with its
//! symbols, and kept for ever they filled the disk.

use super::{Profile, Store};
use crate::manifest::{self, Manifest};
use crate::paths;
use std::cmp::Reverse;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

/// Others may read and write the file that is held; none may remove it.
const READ_AND_WRITE: u32 = 0x1 | 0x2;

/// The library of a generation somebody holds, kept open so that the system
/// refuses to remove it: pruning leaves that generation whole, whichever
/// program holds it. It says nothing about which generation it is.
#[derive(Clone, Debug)]
pub(super) struct Hold {
    _library: Arc<File>,
}

impl Hold {
    pub(super) fn of(library: &Path) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).share_mode(READ_AND_WRITE);
        Ok(Self {
            _library: Arc::new(options.open(library)?),
        })
    }
}

impl PartialEq for Hold {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Hold {}

/// How many of the last generations of a profile stay, activated or not: a
/// build that fails after them, or going one source back, still finds them.
pub(crate) const KEPT: usize = 2;

/// What Windows answers for a file a program has open without sharing removal.
const SHARING_VIOLATION: i32 = 32;

fn in_use(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
        || error.raw_os_error() == Some(SHARING_VIOLATION)
}

/// The library goes first: a program that runs it holds it, and then all of the
/// generation stays. A file this store did not write keeps the folder, and so
/// does a program that sits in it.
fn remove(directory: &Path, number: u64) -> io::Result<()> {
    let library = manifest::library_name(number);
    for name in [library.as_str(), manifest::SYMBOLS, manifest::FILE] {
        match fs::remove_file(directory.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) if in_use(&error) => return Ok(()),
            Err(error) => return Err(error),
        }
    }
    match fs::remove_dir(directory) {
        Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty && !in_use(&error) => {
            Err(error)
        }
        _ => Ok(()),
    }
}

impl Store {
    /// Remove the published generations that nothing needs: those no activation
    /// names and that are not among the last of their profile. One a program holds
    /// stays for a later time, what this store did not publish stays, and all
    /// stay while an activation cannot be read.
    pub(crate) fn prune(&self) -> io::Result<()> {
        let _alone = self.exclusive()?;
        let Some(activated) = self.activated() else {
            return Ok(());
        };
        let mut published = Vec::new();
        for entry in fs::read_dir(self.root.join("generations"))? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(number) = name.to_str().and_then(manifest::canonical) else {
                continue;
            };
            let directory = entry.path();
            if paths::ordinary(&directory, true).is_ok()
                && let Ok(found) = Manifest::read(&directory, number)
            {
                published.push((number, found.profile, directory));
            }
        }
        published.sort_by_key(|held| Reverse(held.0));
        let (mut debug, mut release) = (0, 0);
        for (number, profile, directory) in published {
            let seen = match profile {
                Profile::Debug => &mut debug,
                Profile::Release => &mut release,
            };
            *seen += 1;
            if *seen > KEPT && !activated.contains(&number) {
                remove(&directory, number)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::activation::Receipt;
    use super::Store;
    use crate::manifest::{self, Manifest, Part};
    use crate::store::Profile;
    use std::fs;
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    fn emptied(name: &str) -> Result<(Store, PathBuf), Box<dyn std::error::Error>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let root = root.join(name);
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let store = Store::open(&root)?;
        Ok((store, root.join("generations")))
    }

    fn published(generations: &Path, number: u64, profile: Profile) -> io::Result<()> {
        let directory = generations.join(number.to_string());
        fs::create_dir_all(&directory)?;
        let name = manifest::library_name(number);
        fs::write(directory.join(&name), "library")?;
        let symbols = match profile {
            Profile::Debug => {
                fs::write(directory.join(manifest::SYMBOLS), "symbols")?;
                Some(Part::of(&directory, String::from(manifest::SYMBOLS))?)
            }
            Profile::Release => None,
        };
        let description = Manifest {
            number,
            identity: String::from("0123456789abcdef"),
            engine: String::from("0123456789abcdef"),
            api: String::from("0123456789abcdef"),
            profile,
            sources: None,
            library: Part::of(&directory, name)?,
            symbols,
        };
        fs::write(directory.join(manifest::FILE), description.text())
    }

    fn activation(root: &Path, slot: &str, sequence: u64, number: u64) -> io::Result<()> {
        let receipt = Receipt {
            sequence,
            number,
            identity: String::from("0123456789abcdef"),
            manifest_sum: 1,
        };
        fs::write(root.join(slot), receipt.text())
    }

    fn held(generations: &Path) -> io::Result<Vec<String>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(generations)? {
            found.push(entry?.file_name().to_string_lossy().into_owned());
        }
        found.sort();
        Ok(found)
    }

    #[test]
    fn only_the_activated_and_the_last_two_of_each_profile_stay() -> Outcome {
        let (store, generations) = emptied("builder-unit-prune")?;
        for number in 1..=6 {
            published(&generations, number, Profile::Debug)?;
        }
        for number in 7..=9 {
            published(&generations, number, Profile::Release)?;
        }
        activation(&store.root, "active.0", 1, 2)?;
        activation(&store.root, "active.1", 2, 3)?;
        // Not a generation of this store: it is not its to remove.
        fs::create_dir_all(generations.join("99"))?;
        store.prune()?;
        assert_eq!(held(&generations)?, ["2", "3", "5", "6", "8", "9", "99"]);
        Ok(())
    }

    #[test]
    fn a_generation_whose_library_is_in_use_stays_whole() -> Outcome {
        let (store, generations) = emptied("builder-unit-prune-used")?;
        for number in 1..=4 {
            published(&generations, number, Profile::Debug)?;
        }
        let library = generations.join("1").join(manifest::library_name(1));
        // As a loaded library: it can be read, not removed.
        let used = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(library)?;
        store.prune()?;
        assert_eq!(held(&generations)?, ["1", "3", "4"]);
        assert_eq!(held(&generations.join("1"))?.len(), 3);
        drop(used);
        store.prune()?;
        assert_eq!(held(&generations)?, ["3", "4"]);
        Ok(())
    }

    #[test]
    fn a_generation_a_program_sits_in_does_not_stop_the_pruning() -> Outcome {
        /// What opening a folder takes.
        const FOLDER: u32 = 0x0200_0000;
        let (store, generations) = emptied("builder-unit-prune-sat-in")?;
        for number in 1..=4 {
            published(&generations, number, Profile::Debug)?;
        }
        // As a terminal that sits there holds the folder.
        let sitting = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .custom_flags(FOLDER)
            .open(generations.join("2"))?;
        store.prune()?;
        assert_eq!(held(&generations)?, ["2", "3", "4"]);
        assert!(held(&generations.join("2"))?.is_empty());
        drop(sitting);
        Ok(())
    }

    #[test]
    fn a_generation_somebody_holds_stays() -> Outcome {
        let (store, generations) = emptied("builder-unit-prune-held")?;
        for number in 1..=4 {
            published(&generations, number, Profile::Debug)?;
        }
        let kept = store.read(1)?;
        store.prune()?;
        assert_eq!(held(&generations)?, ["1", "3", "4"]);
        kept.verify()?;
        drop(kept);
        store.prune()?;
        assert_eq!(held(&generations)?, ["3", "4"]);
        Ok(())
    }

    #[test]
    fn nothing_goes_while_an_activation_cannot_be_read() -> Outcome {
        let (store, generations) = emptied("builder-unit-prune-unread")?;
        for number in 1..=3 {
            published(&generations, number, Profile::Debug)?;
        }
        fs::write(store.root.join("active.0"), "half a receipt")?;
        store.prune()?;
        assert_eq!(held(&generations)?, ["1", "2", "3"]);
        Ok(())
    }
}
