//! The recent projects: how their writes follow each other, what their rows say
//! and what the hub does with them through real openings.

use super::{Intent, Recents};
use crate::storage::recent_projects::Refused;
use crate::storage::tests::Scratch;
use crate::studio::app::Sources;
use crate::studio::files::{Action, FileCommand};
use crate::studio::welcome::cards::Place;
use crate::studio::welcome::rows::{Row, age};
use crate::studio::welcome::{Msg, Request, Screen, Step};
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn Error>>;

const HOME: Screen = Screen::Welcome(Step::Home);
const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/features=PackedStringArray(\"4.8\", \"Forward Plus\")\n";

/// An editor at the hub, over a folder of its own.
struct Desk {
    studio: Studio,
    base: PathBuf,
    /// Removes `base` with the desk.
    _folder: Scratch,
}

impl Desk {
    /// A start over a folder `name` that holds `list` as its recent projects.
    fn new(name: &str, list: Option<&str>) -> Result<Self, Box<dyn Error>> {
        let folder = Scratch::named(&["recents-", name].concat())?;
        let base = folder.path().to_path_buf();
        if let Some(list) = list {
            fs::write(base.join("projects.txt"), list)?;
        }
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.build.store = Some(base.join("state/builds"));
        drop(studio.start_from(Sources {
            preferences: Some(base.join("preferences.txt")),
            folder: Some(base.clone()),
            drafts: Some(base.join("recovery")),
            projects: Some(base.join("projects.txt")),
            named: None,
            asked: None,
        }));
        studio.deliver();
        Ok(Self {
            studio,
            base,
            _folder: folder,
        })
    }

    /// A native project without documents, in the folder `folder`.
    fn game(&self, folder: &str, name: &str) -> Result<PathBuf, Box<dyn Error>> {
        let root = self.base.join(folder);
        fs::create_dir_all(&root)?;
        fs::write(root.join("Game.fwks"), "frameworks-project 1\n")?;
        let named = [SETTINGS, "config/name=\"", name, "\"\n"].concat();
        fs::write(root.join("project.godot"), named)?;
        Ok(root)
    }

    fn send(&mut self, message: Message) {
        drop(self.studio.update(message));
        self.studio.deliver();
    }

    fn hub(&mut self, message: Msg) {
        self.send(Message::File(Action::Hub(message)));
    }

    /// Open a project in Safe Mode and come back to the hub.
    fn visit(&mut self, root: &Path) {
        self.hub(Msg::Ask(Request::OpenFolder(root.to_path_buf())));
        self.hub(Msg::OpenSafe);
        self.hub(Msg::Home);
    }

    fn rows(&self) -> &[Row] {
        self.studio.hub.recents().rows()
    }

    fn titles(&self) -> Vec<&str> {
        self.rows().iter().map(Row::title).collect()
    }

    fn root_of(&self, title: &str) -> Result<PathBuf, Box<dyn Error>> {
        let mut rows = self.rows().iter();
        let held = rows.find(|row| row.title() == title);
        Ok(held.ok_or("no such row")?.root().to_path_buf())
    }
}

#[test]
fn the_age_of_a_use_is_said_by_days_of_utc() {
    let day = 86_400;
    let now = 10 * day + 5;
    assert_eq!(age(10 * day + 900, now), "Today");
    assert_eq!(age(10 * day - 1, now), "Yesterday");
    assert_eq!(age(7 * day, now), "3 days ago");
    assert_eq!(age(11 * day, now), "Unknown date");
}

#[test]
fn one_write_runs_at_a_time_and_only_the_latest_opening_waits() {
    let mut recents = Recents::kept(None);
    let pin = || Intent::SetPinned {
        root: PathBuf::from("a"),
        pinned: true,
    };
    let touch = |root: &str| Intent::Touch {
        root: PathBuf::from(root),
        at: 1,
    };
    assert_eq!(recents.begin(pin()), Some(pin()));
    assert!(recents.writing());
    assert_eq!(recents.begin(touch("a")), None);
    assert_eq!(recents.begin(touch("b")), None);
    // A change of a row never takes the place of an opening.
    assert_eq!(recents.begin(pin()), None);
    assert_eq!(recents.done(), Some(touch("b")));
    assert!(recents.writing());
    assert_eq!(recents.done(), None);
    assert!(!recents.writing());
}

#[test]
fn rows_are_filled_pinned_filtered_and_removed() -> Outcome {
    let mut desk = Desk::new("rows", None)?;
    let alpha = desk.game("Alpha", "Alpha Quest")?;
    let beta = desk.game("Beta", "Beta Run")?;
    desk.visit(&alpha);
    desk.visit(&beta);
    assert_eq!(desk.titles(), ["Beta Run", "Alpha Quest"]);
    for row in desk.rows() {
        assert_eq!(row.place(), Some(Place::Folder));
        // Opening a project without a document walked it and found none.
        assert_eq!(row.details(), "Godot 4.8 · Game.fwks · 0 documents · Today");
    }

    desk.hub(Msg::Pin(desk.root_of("Alpha Quest")?, true));
    assert_eq!(desk.titles(), ["Alpha Quest", "Beta Run"]);
    desk.hub(Msg::Filter(String::from("beta")));
    assert_eq!(desk.titles(), ["Beta Run"]);
    desk.hub(Msg::Filter(String::new()));

    desk.send(Message::File(Action::Command(FileCommand::CloseProject)));
    fs::remove_dir_all(&beta)?;
    desk.hub(Msg::Home);
    let missing: Vec<_> = desk.rows().iter().map(Row::missing).collect();
    assert_eq!(missing, [false, true]);

    desk.hub(Msg::Forget(desk.root_of("Beta")?));
    assert_eq!(desk.titles(), ["Alpha Quest"]);
    let stored = fs::read_to_string(desk.base.join("projects.txt"))?;
    assert!(stored.contains("1\t") && !stored.contains("Beta"));
    assert!(alpha.join("Game.fwks").exists());
    Ok(())
}

#[test]
fn a_tile_is_always_chosen_and_going_back_only_closes_its_menu() -> Outcome {
    let mut desk = Desk::new("tiles", None)?;
    let alpha = desk.game("Alpha", "Alpha Quest")?;
    let beta = desk.game("Beta", "Beta Run")?;
    desk.visit(&alpha);
    desk.visit(&beta);
    fn chosen(desk: &Desk) -> Option<&str> {
        desk.studio.hub.recents().selected().map(Row::title)
    }
    assert_eq!(chosen(&desk), Some("Beta Run"));
    assert!(!desk.studio.escape_goes_back());

    let root = desk.root_of("Alpha Quest")?;
    desk.hub(Msg::TileMenu(Some(root.clone())));
    assert_eq!(chosen(&desk), Some("Alpha Quest"));
    assert!(desk.studio.escape_goes_back());
    desk.send(Message::Escape);
    assert_eq!(desk.studio.hub.recents().menu(), None);
    assert_eq!(desk.studio.hub.screen(), HOME);

    // Anything else that is done closes it, and a choice the filter hides
    // gives way to a tile that is shown.
    desk.hub(Msg::TileMenu(Some(root)));
    desk.hub(Msg::Filter(String::from("beta")));
    assert_eq!(desk.studio.hub.recents().menu(), None);
    assert_eq!(chosen(&desk), Some("Beta Run"));
    Ok(())
}

#[test]
fn a_damaged_list_is_kept_until_the_user_resets_it() -> Outcome {
    let mut desk = Desk::new("damaged", Some("not a list\n"))?;
    let file = desk.base.join("projects.txt");
    let held = desk.studio.hub.recents().refused();
    assert_eq!(held, Some(Refused::Damaged));
    assert_eq!(fs::read_to_string(&file)?, "not a list\n");
    desk.hub(Msg::ResetList);
    assert_eq!(desk.studio.hub.recents().refused(), None);
    assert_eq!(fs::read_to_string(&file)?, "frameworks-recent-projects 1\n");
    assert_eq!(desk.studio.hub.screen(), HOME);
    Ok(())
}

#[test]
fn a_late_failure_of_the_first_read_leaves_a_newer_list_alone() -> Outcome {
    let mut desk = Desk::new("late", None)?;
    let root = desk.game("Alpha", "Alpha Quest")?;
    desk.visit(&root);
    assert_eq!(desk.titles(), ["Alpha Quest"]);
    let said = desk.studio.status;
    let lost = Refused::Read(crate::storage::StoreError::Interrupted);
    desk.hub(Msg::Projects(Err(lost)));
    assert_eq!(desk.studio.hub.recents().refused(), None);
    assert_eq!(desk.studio.status, said);
    Ok(())
}

#[test]
fn a_moved_project_keeps_one_row_and_its_name_after_locate() -> Outcome {
    let mut desk = Desk::new("located", None)?;
    let old = desk.game("Old", "Alpha Quest")?;
    desk.visit(&old);
    let gone = desk.root_of("Alpha Quest")?;
    let new = desk.base.join("New");
    fs::rename(&old, &new)?;
    let settings = fs::read(new.join("project.godot"))?;

    desk.hub(Msg::Ask(Request::OpenManifest {
        path: new.join("Game.fwks"),
        replacing: Some(gone),
    }));
    desk.hub(Msg::OpenSafe);
    desk.hub(Msg::Home);
    assert_eq!(desk.titles(), ["Alpha Quest"]);
    let held = fs::canonicalize(desk.root_of("Alpha Quest")?)?;
    assert_eq!(held, fs::canonicalize(&new)?);
    assert_eq!(fs::read(new.join("project.godot"))?, settings);
    Ok(())
}
