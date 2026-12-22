//! The review against real folders. The scripts a scene names are never there.

use super::*;
use crate::storage::tests::Scratch;
use crate::studio::app::Sources;
use crate::studio::welcome::Request;
use crate::studio::welcome::document::tests::{ENGINE, keep};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Test = Result<(), Box<dyn Error>>;
/// Every entry of a folder, with what each file holds.
pub(super) type Tree = BTreeMap<PathBuf, Vec<u8>>;

const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\nconfig/features=PackedStringArray(\"4.8\")\n";
const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://actors/player.gd\" id=\"1\"]\n\n[node name=\"Player\" type=\"Node2D\"]\nscript = ExtResource(\"1\")\n";
const MANIFEST: &str = "Game.fwks";

pub(super) fn tree(root: &Path) -> std::io::Result<Tree> {
    let mut found = Tree::new();
    let mut folders = Vec::from([root.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                found.insert(path.clone(), Vec::new());
                folders.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path)?);
            }
        }
    }
    Ok(found)
}

pub(super) struct Desk {
    pub studio: Studio,
    pub root: PathBuf,
    /// Removes the folders when the desk goes.
    _scratch: Scratch,
}

impl Desk {
    /// An engine project with one scene, and a stored catalog.
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        let store = scratch.file("state").join("builds");
        keep(&store, "0a", ENGINE, 0)?;
        let root = scratch.file("Game");
        fs::create_dir_all(root.join("actors"))?;
        fs::write(root.join("project.godot"), SETTINGS)?;
        fs::write(root.join("actors").join("player.tscn"), SCENE)?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.build.store = Some(store);
        drop(studio.start_from(Sources {
            preferences: Some(scratch.file("state").join("preferences.txt")),
            folder: Some(scratch.path().to_path_buf()),
            drafts: Some(scratch.file("state").join("recovery")),
            projects: Some(scratch.file("state").join("projects.txt")),
            named: None,
            asked: None,
        }));
        studio.deliver();
        Ok(Self {
            studio,
            root,
            _scratch: scratch,
        })
    }

    pub fn send(&mut self, message: HubMsg) {
        drop(self.studio.update(Message::File(Action::Hub(message))));
        self.studio.deliver();
    }

    pub fn review(&mut self) -> Result<Options, &'static str> {
        self.send(HubMsg::Ask(Request::ImportFolder(self.root.clone())));
        assert_eq!(self.studio.hub.screen(), Screen::Welcome(Step::Review));
        let held = self.studio.hub.adoption().held().ok_or("no plan")?;
        Ok(held.options)
    }

    fn choose(&mut self, workspace: bool, report: bool) {
        self.send(HubMsg::Review(Msg::Workspace(workspace)));
        self.send(HubMsg::Review(Msg::Report(report)));
    }

    fn read(&self, file: &str) -> std::io::Result<String> {
        fs::read_to_string(self.root.join(file))
    }
}

#[test]
fn cancelling_a_review_leaves_the_folder_as_it_was() -> Test {
    let mut desk = Desk::new()?;
    let before = tree(&desk.root)?;
    let options = desk.review()?;
    assert!(options.workspace && options.report && !options.skeletons);
    let held = desk.studio.hub.adoption().held().ok_or("no plan")?;
    let statuses: Vec<&str> = held
        .plan
        .rows()
        .iter()
        .filter(|row| row.section == "Script uses")
        .filter_map(|row| row.status(options))
        .collect();
    assert_eq!(
        statuses,
        ["Manual migration — the script file is not in the project"]
    );
    // Nothing is confirmed without the consent an unknown root needs.
    desk.send(HubMsg::Review(Msg::Confirm));
    desk.send(HubMsg::Cancel);
    assert_eq!(tree(&desk.root)?, before);
    assert!(desk.studio.prefs.trusted.is_empty());
    Ok(())
}

#[test]
fn each_choice_writes_exactly_its_files_and_changes_no_original() -> Test {
    for (workspace, report) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut desk = Desk::new()?;
        let before = tree(&desk.root)?;
        desk.review()?;
        desk.choose(workspace, report);
        desk.send(HubMsg::TrustAndOpen);
        assert_eq!(desk.studio.hub.screen(), Screen::Workspace);
        assert_eq!(desk.studio.prefs.trusted.len(), 1);

        let after = tree(&desk.root)?;
        for (path, bytes) in &before {
            assert_eq!(after.get(path), Some(bytes));
        }
        let mut added = Vec::new();
        if workspace {
            added.extend(["graphs", plan::DOCUMENT]);
        }
        added.push(MANIFEST);
        if report {
            added.push(plan::REPORT);
        }
        assert_eq!(after.len(), before.len() + added.len());
        assert!(added.iter().all(|file| desk.root.join(file).exists()));
        let entry = if workspace {
            "frameworks-project 1\nentry graphs/adopted.fwdoc\n"
        } else {
            "frameworks-project 1\n"
        };
        assert_eq!(desk.read(MANIFEST)?, entry);
        if report {
            let written = desk.read(plan::REPORT)?;
            assert!(written.contains("actors/player.tscn · node ."));
            assert!(written.contains(if workspace {
                "Startup document: graphs/adopted.fwdoc"
            } else {
                "Startup document: No visual documents"
            }));
            assert!(!written.contains("res://") && !written.contains(":\\"));
        }

        // A second adoption finds a project and only offers to open it.
        let once = tree(&desk.root)?;
        desk.send(HubMsg::Ask(Request::ImportFolder(desk.root.clone())));
        assert_eq!(desk.studio.hub.screen(), Screen::Welcome(Step::Home));
        assert!(matches!(
            desk.studio.hub.shown(),
            Shown::Decided(decision)
                if matches!(**decision, Decision::Open(..) | Decision::Bare(_))
        ));
        assert_eq!(tree(&desk.root)?, once);
    }
    Ok(())
}

#[test]
fn a_change_after_the_review_needs_a_new_confirmation() -> Test {
    let mut desk = Desk::new()?;
    desk.review()?;
    let other = SCENE.replace("name=\"Player\"", "name=\"Other\"");
    fs::write(desk.root.join("other.tscn"), other)?;
    let changed = tree(&desk.root)?;
    desk.send(HubMsg::TrustAndOpen);
    assert_eq!(tree(&desk.root)?, changed);
    assert_eq!(desk.studio.hub.screen(), Screen::Welcome(Step::Review));
    let note = desk.studio.hub.adoption().note().ok_or("no note")?;
    assert!(note.contains("Scripts of scene nodes"), "{note}");
    assert!(desk.studio.prefs.trusted.is_empty());
    desk.send(HubMsg::OpenSafe);
    assert_eq!(desk.studio.hub.screen(), Screen::Workspace);
    assert!(desk.root.join(MANIFEST).is_file());
    assert!(desk.studio.prefs.trusted.is_empty());
    Ok(())
}

#[test]
fn a_document_that_appears_turns_the_adoption_into_an_upgrade() -> Test {
    let mut desk = Desk::new()?;
    desk.review()?;
    fs::create_dir(desk.root.join("graphs"))?;
    let other = crate::studio::welcome::document::empty()?.bytes;
    fs::write(desk.root.join("graphs").join("own.fwdoc"), other)?;
    let changed = tree(&desk.root)?;
    desk.send(HubMsg::TrustAndOpen);
    assert_eq!(tree(&desk.root)?, changed);
    assert_eq!(desk.studio.hub.screen(), Screen::Welcome(Step::Upgrade));
    Ok(())
}

#[test]
fn a_report_that_is_there_is_never_touched() -> Test {
    let mut desk = Desk::new()?;
    fs::write(desk.root.join(plan::REPORT), "mine")?;
    assert!(!desk.review()?.report);
    desk.send(HubMsg::Review(Msg::Report(true)));
    let held = desk.studio.hub.adoption().held().ok_or("no plan")?;
    assert!(!held.options.report);
    desk.send(HubMsg::TrustAndOpen);
    assert_eq!(desk.studio.hub.screen(), Screen::Workspace);
    assert_eq!(desk.read(plan::REPORT)?, "mine");
    Ok(())
}
