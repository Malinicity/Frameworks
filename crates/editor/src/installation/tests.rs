//! Installation and removal on a user of their own, with nothing downloaded.

use super::install::{self, Before, Choice, Hands};
use super::payload::{Payload, Source, write};
use super::places::Places;
use super::plan::Plan;
use super::receipt::{Item, Receipt};
use super::system::{self, Family, Need};
use super::uninstall::{Keep, Removal};
use super::{SetupWords, inside};
use crate::storage::tests::Scratch;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

type Tried = Result<(), Box<dyn std::error::Error>>;

fn made(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)
}

/// An installer file of a package of small files.
fn package(root: &Path, extra: &[&str]) -> Result<Payload, Box<dyn std::error::Error>> {
    let held = root.join("package");
    _ = fs::remove_dir_all(&held);
    let mut names = Vec::from([
        "LICENSE",
        "frameworks.desktop",
        "frameworks.svg",
        "docs/manual/index.html",
    ]);
    names.extend(extra);
    made(&held.join("editor"), "the editor")?;
    for name in &names {
        made(
            &held.join(name),
            "[Desktop Entry]\nExec=frameworks-editor\n",
        )?;
    }
    let sums = Command::new("sha256sum")
        .args(["--binary", "--", "editor"])
        .args(&names)
        .current_dir(&held)
        .output()?;
    fs::write(held.join("SHA256SUMS.txt"), sums.stdout)?;
    names.push("SHA256SUMS.txt");
    let files: Vec<Source> = names
        .iter()
        .map(|name| Source {
            path: (*name).to_owned(),
            from: held.join(name),
            executable: false,
        })
        .collect();
    let out = root.join("setup");
    write(&out, &held.join("editor"), "editor", &files)?;
    Ok(Payload::open(&out)?.ok_or("no payload")?)
}

fn installed(places: &Places, payload: &Payload, folder: &Path) -> Result<Vec<String>, String> {
    let cancel = AtomicBool::new(false);
    let mut say = |_: &str| {};
    let mut hands = Hands {
        places,
        before: Before::of(places),
        cancel: &cancel,
        say: &mut say,
    };
    let choice = Choice {
        folder: folder.to_path_buf(),
        shortcut: true,
        downloads: false,
    };
    let mut plan = Plan::of(Some("ready\n"), places, Path::new("/"));
    // What the machine of a test lacks is another test's.
    plan.system.clear();
    hands.install(payload, &choice, &plan)
}

fn removed(places: &Places, folder: &Path, keep: Keep) -> Result<Vec<String>, String> {
    let cancel = AtomicBool::new(false);
    let mut say = |_: &str| {};
    let mut removal = Removal {
        places,
        cancel: &cancel,
        say: &mut say,
    };
    removal.uninstall(folder, keep)
}

#[test]
fn an_installation_is_listed_repaired_and_removed_whole() -> Tried {
    let root = Scratch::named("installation")?;
    let places = Places::under(root.path());
    let folder = places.default_folder();
    let payload = package(root.path(), &["docs/old.md"])?;
    assert_eq!(installed(&places, &payload, &folder)?, Vec::<String>::new());

    assert_eq!(fs::read_to_string(folder.join("editor"))?, "the editor");
    assert_eq!(fs::read_link(places.link())?, folder.join("editor"));
    let menu = fs::read_to_string(places.menu_entry())?;
    let program = folder.join("editor");
    assert!(menu.contains(&["Exec=\"", &program.to_string_lossy(), "\"\n"].concat()));
    assert!(places.shortcut().is_file() && places.icon().is_file());
    assert_eq!(places.installed(), Some(folder.clone()));

    // An upgrade drops what the newer version no longer has.
    let newer = package(root.path(), &[])?;
    installed(&places, &newer, &folder)?;
    assert!(!folder.join("docs/old.md").exists());

    made(&places.state.join("preferences.txt"), "mine")?;
    let project = places.home.join("Games/Mine/Mine.fwks");
    made(&project, "a project")?;
    assert_eq!(
        removed(&places, &folder, Keep::default())?,
        Vec::<String>::new()
    );
    for gone in [
        folder,
        places.link(),
        places.menu_entry(),
        places.uninstall_entry(),
        places.icon(),
        places.shortcut(),
        places.state.clone(),
    ] {
        assert!(fs::symlink_metadata(&gone).is_err(), "{}", gone.display());
    }
    assert!(project.is_file());
    Ok(())
}

#[test]
fn what_was_already_there_and_what_a_link_leads_to_stay() -> Tried {
    let root = Scratch::named("installation-kept")?;
    let places = Places::under(root.path());
    let folder = places.home.join("Frameworks");
    let payload = package(root.path(), &[])?;
    made(&places.link(), "another program")?;
    made(&places.menu_entry(), "another entry")?;
    let left = installed(&places, &payload, &folder)?;
    assert_eq!(left.len(), 2, "{left:?}");

    let outside = root.path().join("outside");
    made(&outside.join("index.html"), "not Frameworks'")?;
    fs::remove_dir_all(folder.join("docs/manual"))?;
    symlink(&outside, folder.join("docs/manual"))?;
    assert!(installed(&places, &payload, &folder).is_err());
    made(&folder.join("notes.txt"), "the user's")?;
    made(&places.state.join("preferences.txt"), "mine")?;
    let keep = Keep {
        settings: true,
        added: false,
    };
    let left = removed(&places, &folder, keep)?;
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(outside.join("index.html").is_file());
    assert!(folder.join("notes.txt").is_file() && !folder.join("editor").exists());
    assert_eq!(fs::read_to_string(places.link())?, "another program");
    assert_eq!(fs::read_to_string(places.menu_entry())?, "another entry");
    assert!(places.state.join("preferences.txt").is_file());
    Ok(())
}

#[test]
fn only_the_folders_of_rustup_that_the_receipt_lists_are_removed() -> Tried {
    let root = Scratch::named("installation-rustup")?;
    let places = Places::under(root.path());
    let folder = places.default_folder();
    fs::create_dir_all(&folder)?;
    let mine = places.cargo_home.join("config.toml");
    let added = places.cargo_home.join("bin/rustup");
    let elsewhere = root.path().join("elsewhere");
    for file in [&mine, &added, &elsewhere] {
        made(file, "")?;
    }
    made(&places.rustup_home.join("settings.toml"), "")?;
    let mut receipt = Receipt::read(&folder)?;
    for item in [
        Item::Added(added.clone()),
        Item::Added(places.rustup_home.clone()),
        Item::Added(elsewhere.clone()),
        // Neither the toolchain nor rustup itself is there to be run.
        Item::Toolchain,
    ] {
        receipt.note(item)?;
    }
    assert_eq!(Receipt::read(&folder)?.items(), receipt.items());
    let left = removed(&places, &folder, Keep::default())?;
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(mine.is_file() && elsewhere.is_file());
    assert!(!added.exists() && !places.rustup_home.exists() && !folder.exists());
    Ok(())
}

#[test]
fn a_folder_that_holds_other_things_is_not_installed_into() -> Tried {
    let root = Scratch::named("installation-folder")?;
    let places = Places::under(root.path());
    let taken = places.home.join("Documents");
    made(&taken.join("letter.txt"), "")?;
    for bad in [
        taken,
        places.home.clone(),
        PathBuf::from("/"),
        PathBuf::from("relative"),
        places.home.join("a/../b"),
    ] {
        assert!(install::admit(&places, &bad).is_err(), "{}", bad.display());
    }
    assert!(install::admit(&places, &places.default_folder()).is_ok());
    assert!(inside(&places.home, "../x", false).is_err());
    Ok(())
}

#[test]
fn each_distribution_is_told_its_own_command() {
    let needed = [Need::Compiler, Need::Unzip];
    for (release, command) in [
        (
            "ID=cachyos\nID_LIKE=arch\n",
            "sudo pacman -S --needed gcc glibc unzip",
        ),
        (
            "ID=ubuntu\nID_LIKE=debian\n",
            "sudo apt install gcc libc6-dev unzip",
        ),
        ("ID=fedora\n", "sudo dnf install gcc glibc-devel unzip"),
        (
            "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n",
            "sudo zypper install gcc glibc-devel unzip",
        ),
    ] {
        assert_eq!(
            Family::of(release).command(&needed).as_deref(),
            Some(command)
        );
    }
    assert_eq!(Family::of("ID=other\n").command(&needed), None);
}

#[test]
fn the_machine_is_told_what_it_lacks_and_what_the_installer_brings() -> Tried {
    let root = Scratch::named("installation-plan")?;
    let places = Places::under(root.path());
    made(&root.path().join("etc/os-release"), "ID=arch\n")?;
    let report = "missing rustup\nmissing rust\nmissing linker\nmissing godot\n";
    let plan = Plan::of(Some(report), &places, root.path());
    assert!(plan.rustup && plan.toolchain && plan.godot);
    let all = [
        Need::Compiler,
        Need::Curl,
        Need::Unzip,
        Need::Xdg,
        Need::Graphics,
    ];
    assert_eq!(plan.system, all);
    let text = plan.describe();
    for part in ["rustup 1.29.4", "Godot 4.8", "sudo pacman", "License terms"] {
        assert!(text.contains(part), "{part}: {text}");
    }

    for program in ["curl", "unzip", "xdg-open", "rustup"] {
        made(&root.path().join("usr/bin").join(program), "")?;
    }
    made(&root.path().join("usr/lib/libGL.so.1"), "")?;
    assert_eq!(system::lacking(&places, root.path(), false, true, true), []);
    let ready = Plan::of(Some("ready\n"), &places, root.path());
    assert!(!ready.installs() && ready.system.is_empty());
    assert!(ready.describe().starts_with("Everything"));
    // rustup is brought only where there is none.
    assert!(!Plan::of(Some(report), &places, root.path()).rustup);
    assert!(
        Plan::of(None, &places, root.path())
            .describe()
            .contains("could not be checked")
    );
    Ok(())
}

#[test]
fn a_silent_installation_accepts_the_licences_only_when_told() {
    let words = |held: &[&str]| {
        let held: Vec<OsString> = held.iter().map(OsString::from).collect();
        SetupWords::read(&held)
    };
    assert!(words(&["--silent"]).is_some_and(|held| held.silent && !held.accepted));
    let all = words(&["--silent", "--accept-licenses", "--into", "/a"]);
    assert!(all.is_some_and(|held| held.accepted && held.into == Some("/a".into())));
    for bad in [&["--accept-licenses"][..], &["--into"], &["--other"]] {
        assert_eq!(words(bad), None);
    }
}

#[test]
fn what_is_kept_for_building_stays_listed_for_the_next_installation() -> Tried {
    let root = Scratch::named("installation-again")?;
    let places = Places::under(root.path());
    let folder = places.default_folder();
    let payload = package(root.path(), &[])?;
    installed(&places, &payload, &folder)?;
    let engine = folder.join("godot").join(super::ENGINE_FILE);
    made(&engine, "an engine")?;
    let mut receipt = Receipt::read(&folder)?;
    receipt.note(Item::File(["godot/", super::ENGINE_FILE].concat()))?;
    let keep = Keep {
        added: true,
        settings: false,
    };
    removed(&places, &folder, keep)?;
    assert!(engine.is_file() && !folder.join("editor").exists());
    installed(&places, &payload, &folder)?;
    assert_eq!(
        removed(&places, &folder, Keep::default())?,
        Vec::<String>::new()
    );
    assert!(!folder.exists());
    Ok(())
}
