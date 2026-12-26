use super::*;
use crate::storage::Disk;
use crate::storage::manifest::tests::folder_link;
use crate::storage::resolve;
use crate::storage::tests::Scratch;
use crate::studio::welcome::templates::{self, ProjectTemplate};
use std::error::Error;
use std::io;

type Outcome = Result<(), Box<dyn Error>>;

const FILES: [&str; 5] = [
    "graphs/main.fwdoc",
    "scenes/main.tscn",
    "export_presets.cfg",
    "project.godot",
    "Quest.fwks",
];

/// The disk, with one step failing or one outsider writing at a chosen file.
#[derive(Default)]
struct Faulty {
    refuse: Option<&'static str>,
    unreadable: Option<&'static str>,
    /// Written when the file ending so is named.
    intrude: Option<(&'static str, PathBuf)>,
}

impl Fs for Faulty {
    fn read(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        if self.unreadable.is_some_and(|end| path.ends_with(end)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Disk.read(path, limit)
    }

    fn create(&self, path: &Path) -> io::Result<()> {
        Disk.create(path)
    }

    fn fill(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        Disk.fill(path, bytes)
    }

    fn resolve(&self, path: &Path) -> Result<PathBuf, StoreError> {
        resolve(path)
    }

    fn link(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        if self.refuse.is_some_and(|end| destination.ends_with(end)) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        if let Some((end, outsider)) = &self.intrude
            && destination.ends_with(end)
        {
            fs::write(outsider, "frameworks-project 1\n")?;
        }
        Disk.link(staged, destination)
    }

    fn exchange(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        Disk.exchange(staged, destination)
    }

    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        Disk.replace(staged, destination)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        Disk.remove(path)
    }
}

fn planned(scratch: &Scratch) -> Result<Plan, Box<dyn Error>> {
    let target = templates::target("Quest", Some(scratch.path()), &[])
        .map_err(templates::Problem::message)?;
    let document = b"document".to_vec();
    Ok(templates::plan(
        target,
        ProjectTemplate::Blank2D,
        "Quest",
        document,
    )?)
}

fn run(files: &Faulty, plan: &Plan, before: Option<&Made>) -> Report {
    write(files, plan, &Records::default(), before)
}

fn intact(plan: &Plan) -> Outcome {
    for output in plan.all() {
        assert_eq!(fs::read(under(&plan.root, &output.path))?, output.bytes);
    }
    Ok(())
}

#[test]
fn a_whole_publication_leaves_the_five_files_and_nothing_else() -> Outcome {
    let scratch = Scratch::new()?;
    let plan = planned(&scratch)?;
    let report = run(&Faulty::default(), &plan, None);
    assert_eq!(report.stopped, None);
    assert!(report.alone && !report.staging_left);
    assert_eq!(report.published, FILES);
    assert!(report.missing.is_empty());
    intact(&plan)?;
    // A second publication over it replaces nothing.
    let again = run(&Faulty::default(), &plan, None);
    assert!(again.stopped.is_some() && again.published.is_empty());
    intact(&plan)
}

#[test]
fn a_failure_at_each_file_is_listed_and_a_retry_finishes_only_what_is_missing() -> Outcome {
    for (at, name) in FILES.into_iter().enumerate() {
        let scratch = Scratch::new()?;
        let plan = planned(&scratch)?;
        let faulty = Faulty {
            refuse: Some(name),
            ..Faulty::default()
        };
        let report = run(&faulty, &plan, None);
        assert!(report.stopped.is_some(), "{name}");
        assert_eq!(report.published, FILES[..at], "{name}");
        assert_eq!(report.missing, FILES[at..], "{name}");
        assert!(!report.alone);
        assert!(!under(&plan.root, "Quest.fwks").exists(), "it comes last");
        let again = run(&Faulty::default(), &plan, Some(&report.made));
        assert_eq!(again.stopped, None, "{name}");
        assert!(again.alone);
        assert_eq!(again.published, FILES);
        intact(&plan)?;
    }
    Ok(())
}

#[test]
fn a_retry_stops_at_a_changed_file_or_anything_that_is_not_ours() -> Outcome {
    let refused = Faulty {
        refuse: Some("project.godot"),
        ..Faulty::default()
    };
    for (name, text) in [
        ("scenes/main.tscn", "changed"),
        ("notes.txt", "mine"),
        ("graphs/.hidden", ""),
    ] {
        let scratch = Scratch::new()?;
        let plan = planned(&scratch)?;
        let report = run(&refused, &plan, None);
        fs::write(under(&plan.root, name), text)?;
        let again = run(&Faulty::default(), &plan, Some(&report.made));
        let stop = again.stopped.ok_or("it went on")?;
        assert!(stop.path.ends_with(name), "{name}: {}", stop.path.display());
        assert_eq!(fs::read_to_string(under(&plan.root, name))?, text);
        assert!(!under(&plan.root, "project.godot").exists());
    }
    Ok(())
}

#[test]
fn a_root_that_appears_or_a_folder_made_by_another_is_not_used() -> Outcome {
    let scratch = Scratch::new()?;
    let plan = planned(&scratch)?;
    fs::create_dir(&plan.root)?;
    let report = run(&Faulty::default(), &plan, None);
    assert!(report.stopped.is_some());
    assert_eq!(fs::read_dir(&plan.root)?.count(), 0);

    // Planned over an empty folder, which another instance then fills.
    let plan = planned(&scratch)?;
    assert_eq!(plan.expected, Expected::Empty);
    fs::create_dir(plan.root.join("graphs"))?;
    let report = run(&Faulty::default(), &plan, None);
    assert!(report.stopped.is_some() && report.published.is_empty());
    assert_eq!(fs::read_dir(&plan.root)?.count(), 1);
    Ok(())
}

#[test]
fn a_file_that_cannot_be_read_back_stops_the_chain() -> Outcome {
    let scratch = Scratch::new()?;
    let plan = planned(&scratch)?;
    let faulty = Faulty {
        unreadable: Some("scenes/main.tscn"),
        ..Faulty::default()
    };
    let report = run(&faulty, &plan, None);
    let stop = report.stopped.ok_or("it went on")?;
    assert_eq!(stop.why, Warning::Unconfirmed.message());
    assert_eq!(report.published, FILES[..2]);
    assert!(!under(&plan.root, "export_presets.cfg").exists());
    Ok(())
}

#[test]
fn a_second_project_file_written_meanwhile_is_shown_and_both_are_kept() -> Outcome {
    let scratch = Scratch::new()?;
    let plan = planned(&scratch)?;
    let other = plan.root.join("Other.fwks");
    let faulty = Faulty {
        intrude: Some(("Quest.fwks", other.clone())),
        ..Faulty::default()
    };
    let report = run(&faulty, &plan, None);
    let stop = report.stopped.ok_or("it was activated")?;
    assert!(stop.why.contains("Other.fwks") && stop.why.contains("Quest.fwks"));
    assert!(other.exists() && plan.root.join("Quest.fwks").exists());
    assert!(!report.alone);
    Ok(())
}

#[test]
fn a_project_with_content_admits_its_real_folder_and_is_never_sole() -> Outcome {
    let scratch = Scratch::new()?;
    let root = scratch.file("Quest");
    fs::create_dir_all(root.join("graphs"))?;
    fs::write(root.join("project.godot"), "config_version=5\n")?;
    let plan = Plan {
        root: root.clone(),
        expected: Expected::Present,
        folders: Vec::from([String::from("graphs")]),
        outputs: Vec::from([Output::new("graphs/main.fwdoc", b"document".to_vec())]),
        manifest: Output::new("Quest.fwks", b"frameworks-project 1\n".to_vec()),
    };
    let report = run(&Faulty::default(), &plan, None);
    assert_eq!(report.stopped, None);
    assert!(!report.alone);
    intact(&plan)?;
    assert_eq!(
        fs::read_to_string(root.join("project.godot"))?,
        "config_version=5\n"
    );
    Ok(())
}

#[test]
fn a_link_in_the_way_is_refused_and_nothing_goes_through_it() -> Outcome {
    let scratch = Scratch::new()?;
    let outside = Scratch::new()?;
    let plan = planned(&scratch)?;
    // In the place of the whole project.
    folder_link(&plan.root, outside.path())?;
    let report = run(&Faulty::default(), &plan, None);
    assert!(report.stopped.is_some() && report.published.is_empty());
    let target = templates::target("Quest", Some(scratch.path()), &[]);
    assert!(matches!(target, Err(templates::Problem::NotFolder)));
    fs::remove_file(&plan.root)?;

    // In the place of a folder inside it, after the plan was made.
    fs::create_dir(&plan.root)?;
    let plan = planned(&scratch)?;
    folder_link(&plan.root.join("graphs"), outside.path())?;
    let report = run(&Faulty::default(), &plan, None);
    assert!(report.stopped.is_some() && report.published.is_empty());
    assert_eq!(fs::read_dir(outside.path())?.count(), 0);
    assert!(!plan.root.join("Quest.fwks").exists());
    Ok(())
}
