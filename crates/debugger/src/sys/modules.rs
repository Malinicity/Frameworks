//! What is mapped into the process, and hearing of the loader changing it.
//!
//! The system's loader calls a function of its own, empty, each time the set
//! of libraries changes. A trap there, which is this module's and never a
//! session's, is where the maps are read again.

use super::ptrace::{self, named};
use super::spawn::status_of;
use super::threads::State;
use super::unwind::Tables;
use super::{EventKind, Target, elf};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const INT3: u8 = 0xcc;
/// The entries of the auxiliary vector that say where the loader and the
/// system's own image are.
const AT_BASE: u64 = 7;
const AT_SYSINFO_EHDR: u64 = 33;
/// Where the loader's record of the libraries keeps whether it is settled.
const STATE_AT: u64 = 24;

/// Whether both paths name one file, however each is spelled. A path that
/// names nothing is the same as no other.
pub fn same_path(left: &Path, right: &Path) -> bool {
    let identity = |path: &Path| {
        let held = std::fs::metadata(path).ok()?;
        Some((held.dev(), held.ino()))
    };
    identity(left).is_some_and(|held| identity(right) == Some(held))
}

/// One image that is mapped: a program or a library.
#[derive(Debug)]
pub(super) struct Module {
    /// What is added to the addresses its file states.
    base: u64,
    path: PathBuf,
    device: String,
    inode: u64,
    spans: Vec<Range<u64>>,
    executable: bool,
}

impl Module {
    fn is(&self, other: &Self) -> bool {
        (self.base, self.inode) == (other.base, other.inode)
            && self.device == other.device
            && self.path == other.path
    }

    fn holds(&self, address: u64) -> bool {
        self.spans.iter().any(|span| span.contains(&address))
    }
}

/// The loader's trap.
struct Loader {
    address: u64,
    /// Where the loader says whether the libraries are settled.
    state: u64,
    original: u8,
}

#[derive(Default)]
pub(super) struct Modules {
    loader: Option<Loader>,
    loaded: Vec<Module>,
    /// The unwinding tables read so far, by where their image starts.
    pub(super) tables: RefCell<BTreeMap<u64, Option<Rc<Tables>>>>,
}

impl Modules {
    /// Where the file of the module that holds `address` is mapped from.
    pub(super) fn start_of(&self, address: u64) -> Option<u64> {
        let module = self.loaded.iter().find(|module| module.holds(address))?;
        module.spans.first().map(|span| span.start)
    }

    pub(super) fn is_loader(&self, address: u64) -> bool {
        self.loader
            .as_ref()
            .is_some_and(|loader| loader.address == address)
    }

    /// Where the loader's trap is and the byte it covers.
    pub(super) fn loader_byte(&self) -> Option<(u64, u8)> {
        let loader = self.loader.as_ref()?;
        Some((loader.address, loader.original))
    }
}

/// One line of the maps of a process.
struct Mapping<'a> {
    span: Range<u64>,
    executable: bool,
    offset: u64,
    device: &'a str,
    inode: u64,
    path: &'a str,
}

fn mapping(line: &str) -> Option<Mapping<'_>> {
    let (span, rest) = line.split_once(' ')?;
    let (permissions, rest) = rest.split_once(' ')?;
    let (offset, rest) = rest.split_once(' ')?;
    let (device, rest) = rest.split_once(' ')?;
    let (inode, path) = rest.split_once(' ')?;
    let (start, end) = span.split_once('-')?;
    let number = |text| u64::from_str_radix(text, 16).ok();
    Some(Mapping {
        span: number(start)?..number(end)?,
        executable: permissions.contains('x'),
        offset: number(offset)?,
        device,
        inode: inode.parse().ok()?,
        path: path.trim_start(),
    })
}

/// The files mapped by `maps`, each from its start on. Their bases are not
/// known yet: `base` holds where the first mapping of each is.
fn files(maps: &str) -> Vec<Module> {
    let mut found: Vec<Module> = Vec::new();
    for held in maps.lines().filter_map(mapping) {
        if held.inode == 0 || !held.path.starts_with('/') {
            continue;
        }
        match found.last_mut() {
            Some(last)
                if held.offset != 0
                    && (last.inode, last.device.as_str()) == (held.inode, held.device) =>
            {
                last.executable |= held.executable;
                last.spans.push(held.span);
            }
            _ if held.offset == 0 => found.push(Module {
                base: held.span.start,
                path: PathBuf::from(held.path),
                device: String::from(held.device),
                inode: held.inode,
                executable: held.executable,
                spans: vec![held.span],
            }),
            _ => {}
        }
    }
    found
}

impl Target {
    /// The base of the loaded module that holds `address`.
    pub fn module_of(&self, address: u64) -> io::Result<Option<u64>> {
        let mut loaded = self.modules.loaded.iter();
        Ok(loaded
            .find(|module| module.holds(address))
            .map(|module| module.base))
    }

    /// The images mapped now.
    fn images(&self) -> io::Result<Vec<Module>> {
        let path = ["/proc/", &self.process.to_string(), "/maps"].concat();
        let maps = std::fs::read(path).map_err(|error| named("read the maps", &error))?;
        let mut images = files(&String::from_utf8_lossy(&maps));
        images.retain_mut(|image| {
            if !image.executable {
                return false;
            }
            let start = image.base;
            let segments = elf::segments(start, |at, into| self.read(at, into));
            let Some(lowest) = segments.and_then(|held| held.lowest()) else {
                return false;
            };
            image.base = start.wrapping_sub(lowest & !0xfff);
            true
        });
        Ok(images)
    }

    /// Take note of what is mapped, without telling of it.
    pub(super) fn map_modules(&mut self) -> io::Result<()> {
        self.modules.loaded = self.images()?;
        Ok(())
    }

    /// The entry `wanted` of the auxiliary vector, when it says anything.
    fn auxiliary(&self, wanted: u64) -> io::Result<Option<u64>> {
        let path = ["/proc/", &self.process.to_string(), "/auxv"].concat();
        let vector =
            std::fs::read(path).map_err(|error| named("read the auxiliary vector", &error))?;
        let found = vector.as_chunks::<16>().0.iter().find_map(|entry| {
            let (key, value) = entry.split_at_checked(8)?;
            let key = u64::from_le_bytes(key.try_into().ok()?);
            let value = u64::from_le_bytes(value.try_into().ok()?);
            (key == wanted).then_some(value)
        });
        Ok(found.filter(|held| *held != 0))
    }

    /// Where the system's own image, the vDSO, is mapped.
    pub(super) fn vdso(&self) -> io::Result<Option<u64>> {
        self.auxiliary(AT_SYSINFO_EHDR)
    }

    /// Set the trap on the loader of the program that is in place and has not
    /// run. A program that needs no loader loads no library.
    pub(super) fn watch_loader(&mut self) -> io::Result<()> {
        self.modules.loader = None;
        self.map_modules()?;
        let Some(base) = self.auxiliary(AT_BASE)? else {
            return Ok(());
        };
        let mut loaded = self.modules.loaded.iter();
        let Some(loader) = loaded.find(|module| module.holds(base)) else {
            return Err(io::Error::other("the loader of the program is not mapped"));
        };
        let file = std::fs::read(&loader.path).map_err(|error| named("read the loader", &error))?;
        let found = elf::exported(&file, ["_dl_debug_state", "_r_debug"]);
        let Some([function, record]) = found else {
            let why = "the loader of the program does not tell of its libraries";
            return Err(io::Error::new(io::ErrorKind::Unsupported, why));
        };
        let address = base.wrapping_add(function);
        let mut original = [0u8];
        self.read(address, &mut original)?;
        self.poke(address, &[INT3])?;
        let [original] = original;
        self.modules.loader = Some(Loader {
            address,
            state: base.wrapping_add(record).wrapping_add(STATE_AT),
            original,
        });
        Ok(())
    }

    /// Forget every module, telling of each as unloaded.
    pub(super) fn forget_modules(&mut self, thread: u32) {
        self.modules.tables.get_mut().clear();
        for module in std::mem::take(&mut self.modules.loaded) {
            self.report(thread, EventKind::Unloaded { base: module.base });
        }
    }

    /// Tell what `thread`, which stands at the loader's trap, found changed.
    fn remap(&mut self, thread: u32) -> io::Result<()> {
        let Some(loader) = &self.modules.loader else {
            return Ok(());
        };
        let mut state = [0u8; 4];
        self.read(loader.state, &mut state)?;
        // While libraries are being added or removed they are half there.
        if u32::from_le_bytes(state) != 0 {
            return Ok(());
        }
        let now = self.images()?;
        let before = std::mem::take(&mut self.modules.loaded);
        for gone in before
            .iter()
            .filter(|held| !now.iter().any(|new| new.is(held)))
        {
            // The traps in it went with its memory, and so did its tables.
            let gone_from = gone.spans.first().map(|span| span.start);
            if let Some(start) = gone_from {
                self.modules.tables.get_mut().remove(&start);
            }
            self.traps
                .borrow_mut()
                .retain(|address, _| !gone.holds(*address));
            self.report(thread, EventKind::Unloaded { base: gone.base });
        }
        for new in now
            .iter()
            .filter(|new| !before.iter().any(|held| held.is(new)))
        {
            let (base, path) = (new.base, new.path.clone());
            self.report(thread, EventKind::Loaded { base, path });
        }
        self.modules.loaded = now;
        Ok(())
    }

    /// Get every thread that stands at the loader's trap past it. Every thread
    /// is stopped, so none runs by while the trap is out.
    pub(super) fn pass_loader(&mut self) -> io::Result<()> {
        loop {
            let mut threads = self.threads.iter();
            let Some((id, _)) = threads.find(|(_, thread)| thread.at_loader) else {
                return Ok(());
            };
            let id = *id;
            self.remap(id)?;
            self.step_off_loader(id)?;
        }
    }

    fn step_off_loader(&mut self, thread: u32) -> io::Result<()> {
        let Some((address, original)) = self.modules.loader_byte() else {
            return Ok(());
        };
        let mut registers = ptrace::registers(thread)?;
        registers.rip = address;
        ptrace::set_registers(thread, &registers)?;
        self.poke(address, &[original])?;
        while let Some(held) = self.threads.get_mut(&thread) {
            // A signal that arrives is delivered by the step, which then ends
            // in its handler; the handler comes back to the trap.
            if !ptrace::go(thread, true, std::mem::take(&mut held.signal))? {
                break;
            }
            held.state = State::Running;
            let status = status_of(thread)?;
            let trapped = libc::WIFSTOPPED(status)
                && status >> 16 == 0
                && libc::WSTOPSIG(status) == libc::SIGTRAP;
            if trapped {
                if let Some(held) = self.threads.get_mut(&thread) {
                    held.state = State::Stopped;
                    // The instruction was the one a step asked for.
                    if std::mem::take(&mut held.step) {
                        self.report(thread, EventKind::Stepped);
                    }
                }
                break;
            }
            self.take(thread, status)?;
            let held = self.threads.get(&thread);
            if held.is_none_or(|held| held.ending) {
                break;
            }
        }
        if let Some(held) = self.threads.get_mut(&thread) {
            held.at_loader = false;
        }
        if self.exited {
            return Ok(());
        }
        self.poke(address, &[INT3])
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EventKind, Target, fixtures};
    use super::{files, same_path};
    use std::path::Path;

    #[test]
    fn two_spellings_of_one_file_are_one_and_no_other_file_is() -> std::io::Result<()> {
        let program = std::env::current_exe()?;
        let (Some(folder), Some(name)) = (program.parent(), program.file_name()) else {
            return Err(std::io::Error::other("the program has no folder"));
        };
        assert!(same_path(&folder.join(".").join(name), &program));
        assert!(!same_path(folder, &program));
        let missing = Path::new("/nothing/here");
        assert!(!same_path(missing, missing));
        Ok(())
    }

    #[test]
    fn the_mappings_of_one_image_are_one_module() {
        let maps = "1000-2000 r--p 00000000 103:02 7    /a folder/one.so\n\
                    2000-3000 r-xp 00001000 103:02 7    /a folder/one.so\n\
                    3000-4000 rw-p 00000000 00:00 0\n\
                    4000-5000 rw-p 00002000 103:02 7    /a folder/one.so\n\
                    5000-6000 r--p 00000000 103:02 7    /a folder/one.so\n\
                    6000-7000 r--p 00000000 00:00 0     [vdso]\n";
        let found = files(maps);
        let told: Vec<_> = found
            .iter()
            .map(|held| (held.base, held.spans.len(), held.executable))
            .collect();
        // The last is the file mapped once more, as data.
        assert_eq!(told, [(0x1000, 3, true), (0x5000, 1, false)]);
        let path = found.first().map(|held| held.path.as_path());
        assert_eq!(path, Some(Path::new("/a folder/one.so")));
    }

    #[test]
    fn a_library_is_told_of_as_it_comes_and_goes() -> std::io::Result<()> {
        let (library, function) = fixtures::library()?;
        let mut target = Target::spawn(&fixtures::debugged(fixtures::LOADS)?)?;
        let id = target.id()?.to_string();
        let (mut held, mut came, mut went) = (None, 0, 0);
        loop {
            let event = fixtures::next(&mut target)?;
            match &event.kind {
                EventKind::Loaded { base, path } if same_path(path, &library) => {
                    assert_eq!(*base, fixtures::mapped_at(&id, path)?);
                    assert_eq!(target.module_of(base + function)?, Some(*base));
                    (held, came) = (Some(*base), came + 1);
                }
                EventKind::Unloaded { base } if held == Some(*base) => {
                    assert_eq!(target.module_of(base + function)?, None);
                    (held, went) = (None, went + 1);
                }
                EventKind::Exited(code) => {
                    assert_eq!(*code, 0);
                    target.resume(&event, true)?;
                    break;
                }
                _ => {}
            }
            target.resume(&event, true)?;
        }
        assert_eq!((came, went), (2, 2));
        Ok(())
    }
}
