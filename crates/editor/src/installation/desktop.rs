//! The command of a terminal, the entries of the applications menu and the
//! icon. Nothing that was already there is replaced unless it is Frameworks'
//! own.

use super::places::Places;
use super::receipt::{Item, Receipt};
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

/// Says an entry was written by the installer, of whichever folder.
const MARK: &str = "X-Frameworks-Installed=true";

/// `program` as one argument of an `Exec` line: quoted, with the escapes of the
/// quoting and then those of a value of the file.
pub(super) fn quoted(program: &str) -> String {
    let mut held = String::from("\"");
    for letter in program.chars() {
        match letter {
            '"' | '`' | '$' => held.extend(["\\\\", &letter.to_string()]),
            '\\' => held.push_str("\\\\\\\\"),
            '%' => held.push_str("%%"),
            _ => held.push(letter),
        }
    }
    held.push('"');
    held
}

/// The entry of `template` that starts `program`.
pub(super) fn entry(template: &str, program: &str) -> String {
    let mut held = String::new();
    for line in template.lines() {
        if line.starts_with("Exec=") {
            held.extend(["Exec=", &quoted(program), "\n", MARK, "\n"]);
        } else {
            held.extend([line, "\n"]);
        }
    }
    held
}

pub(super) fn uninstall_entry(program: &str) -> String {
    let template = "[Desktop Entry]\nType=Application\nName=Uninstall Frameworks\n\
        Comment=Remove Frameworks and what its installer added\nExec=\nIcon=frameworks\n\
        Terminal=false\nCategories=Development;\n";
    entry(template, program).replace(
        &["Exec=", &quoted(program)].concat(),
        &["Exec=", &quoted(program), " uninstall"].concat(),
    )
}

/// Whether the entry `text` starts a Frameworks in another folder.
pub(super) fn of_another(text: &str, program: &str) -> bool {
    text.lines().any(|line| line == MARK) && !text.contains(&quoted(program))
}

/// Write `bytes` at `path` through a file beside it, so that a link there is
/// replaced and never written through.
fn put(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    fs::create_dir_all(folder)?;
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    match fs::remove_file(&part) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::write(&part, bytes)?;
    fs::set_permissions(&part, fs::Permissions::from_mode(mode))?;
    fs::rename(part, path)
}

fn kept(path: &Path) -> String {
    let path = path.to_string_lossy();
    [&*path, " was already there and was left as it is"].concat()
}

/// The command of a terminal for the editor in `folder`, when the name is free
/// or already one of a Frameworks installation.
pub(super) fn link(
    places: &Places,
    folder: &Path,
    receipt: &mut Receipt,
) -> io::Result<Option<String>> {
    let path = places.link();
    let program = folder.join("editor");
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
        Ok(held) => {
            let ours = held.is_symlink()
                && fs::read_link(&path).is_ok_and(|target| {
                    target == program || target.parent().is_some_and(Receipt::is_in)
                });
            if !ours {
                return Ok(Some(kept(&path)));
            }
            fs::remove_file(&path)?;
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    receipt.note(Item::Link(path.clone()))?;
    symlink(program, path)?;
    Ok(None)
}

/// Write one entry or icon, when nothing else is at its place.
fn file(
    path: PathBuf,
    bytes: &[u8],
    mode: u32,
    receipt: &mut Receipt,
) -> io::Result<Option<String>> {
    let item = Item::Entry(path.clone());
    if fs::symlink_metadata(&path).is_ok() && !receipt.has(&item) {
        let Ok(held) = fs::read(&path) else {
            return Ok(Some(kept(&path)));
        };
        if held == bytes && !path.extension().is_some_and(|held| held == "desktop") {
            return Ok(None);
        }
        if !String::from_utf8_lossy(&held)
            .lines()
            .any(|line| line == MARK)
        {
            return Ok(Some(kept(&path)));
        }
    }
    receipt.note(item)?;
    put(&path, bytes, mode)?;
    Ok(None)
}

/// The entries of the menu, the icon and, when asked, the one of the desktop.
/// What could not be taken is answered.
pub(super) fn entries(
    places: &Places,
    folder: &Path,
    template: &str,
    icon: &str,
    shortcut: bool,
    receipt: &mut Receipt,
) -> io::Result<Vec<String>> {
    let program = folder.join("editor");
    let program = program.to_string_lossy();
    let menu = entry(template, &program);
    let mut told = Vec::new();
    told.extend(file(places.icon(), icon.as_bytes(), 0o644, receipt)?);
    told.extend(file(places.menu_entry(), menu.as_bytes(), 0o644, receipt)?);
    let uninstall = uninstall_entry(&program);
    let at = places.uninstall_entry();
    told.extend(file(at, uninstall.as_bytes(), 0o644, receipt)?);
    if shortcut {
        // The desktop starts only what is executable.
        told.extend(file(places.shortcut(), menu.as_bytes(), 0o755, receipt)?);
    }
    Ok(told)
}

#[cfg(test)]
mod tests {
    use super::{entry, of_another, quoted, uninstall_entry};

    #[test]
    fn a_program_is_one_argument_of_its_entry_whatever_its_folder() {
        assert_eq!(quoted("/home/a b/editor"), "\"/home/a b/editor\"");
        assert_eq!(quoted("/a$b"), "\"/a\\\\$b\"");
        assert_eq!(quoted("/50%"), "\"/50%%\"");
        let made = entry("[Desktop Entry]\nExec=frameworks-editor\n", "/x/editor");
        assert!(made.contains("\nExec=\"/x/editor\"\n"));
        assert!(uninstall_entry("/x/editor").contains("Exec=\"/x/editor\" uninstall\n"));
        assert!(!of_another(&made, "/x/editor"));
        assert!(of_another(&made, "/y/editor"));
    }
}
