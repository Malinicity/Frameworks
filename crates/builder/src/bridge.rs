//! Asking something of a Godot editor that has the project open.
//!
//! A small plugin of the project listens there. The author adds it and turns
//! it on; without it nothing answers, and nothing else depends on it.

use crate::paths;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const FOLDER: &str = "addons/frameworks_bridge";
/// The engine neither scans nor exports a folder with a `.gdignore`, and still
/// runs the plugin in it: its scripts never ship with the game.
const FILES: [(&str, &str); 5] = [
    (".gdignore", ""),
    ("plugin.cfg", include_str!("bridge/plugin.cfg")),
    ("plugin.gd", include_str!("bridge/plugin.gd")),
    ("tools.gd", include_str!("bridge/tools.gd")),
    ("used.gd", include_str!("bridge/used.gd")),
];
const CACHE: &str = ".godot";
const PLACE: &str = "frameworks";
const ASKED: &str = "request.txt";
const PENDING: &str = "request.new";
const ANSWERED: &str = "answer.txt";

/// How long an open editor may take to answer.
const PATIENCE: Duration = Duration::from_millis(1500);
/// How long it may work on what it has taken: a scene can be large.
const WORK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_millis(40);

static ASKS: AtomicU64 = AtomicU64::new(0);

/// What an editor can be asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ask<'a> {
    /// Show the scene, with its first node of the class selected.
    Open {
        scene: &'a str,
        class: Option<&'a str>,
    },
    /// Offer its author a restart: there is a new library.
    Built,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Reply {
    Done,
    /// It could not, and why.
    Refused(String),
    /// No editor has the project open with the plugin on.
    Silent,
}

/// Add the plugin to the project, or bring it up to date.
pub fn connect(root: &Path) -> io::Result<()> {
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    for (name, text) in FILES {
        let target = folder.join(name);
        let before = match fs::read(&target) {
            Ok(held) => Some(held),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        if before.as_deref() != Some(text.as_bytes()) {
            paths::replace(&target, root, before.as_deref(), Some(text.as_bytes()))?;
        }
    }
    Ok(())
}

fn text(asks: Ask<'_>, id: &str) -> String {
    match asks {
        Ask::Open { scene, class } => {
            let class = class.map_or("", |class| class);
            [id, "open", scene, class].join("\n")
        }
        Ask::Built => [id, "built"].join("\n"),
    }
}

/// Ask the editor that has the project open.
pub fn ask(root: &Path, asks: Ask<'_>) -> io::Result<Reply> {
    let cache = root.join(CACHE);
    if !root.join(FOLDER).is_dir() || !cache.is_dir() {
        return Ok(Reply::Silent);
    }
    let place = cache.join(PLACE);
    fs::create_dir_all(&place)?;
    let count = ASKS.fetch_add(1, Ordering::Relaxed);
    let id = [std::process::id().to_string(), count.to_string()].join("-");
    let [asked, pending, answered] = [ASKED, PENDING, ANSWERED].map(|name| place.join(name));
    fs::write(&pending, text(asks, &id))?;
    fs::rename(&pending, &asked)?;
    let began = Instant::now();
    loop {
        std::thread::sleep(EVERY);
        if let Ok(said) = fs::read_to_string(&answered)
            && let Some((first, why)) = said.split_once('\n')
            && first == id
        {
            return Ok(match why.trim() {
                "" => Reply::Done,
                why => Reply::Refused(String::from(why)),
            });
        }
        if began.elapsed() > PATIENCE && asked.exists() {
            // Nobody took it, and nobody may take it later.
            return match fs::remove_file(&asked) {
                Ok(()) => Ok(Reply::Silent),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => Err(error),
            };
        }
        if began.elapsed() > WORK {
            return Ok(Reply::Silent);
        }
    }
}
