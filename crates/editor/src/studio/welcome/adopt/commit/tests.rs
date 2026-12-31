//! A publication that is cut, or that another writer gets into.

use super::super::plan::tests::with_classes;
use super::super::tests::{Desk, tree};
use super::*;
use crate::storage::{Disk, Held, StoreError, resolve as real};
use crate::studio::files::{Control, Dialog, FileCommand};
use crate::studio::trust::Consent;
use crate::studio::welcome::document::tests::{ENGINE, catalog as engine};
use crate::studio::welcome::{Msg as HubMsg, Screen, Step};
use crate::studio::{Message, files::Action};
use std::error::Error;
use std::fs;
use std::io;
use visual::authoring::Authoring;
use visual::document::decode;

type Test = Result<(), Box<dyn Error>>;

/// The name and engine base of every class a written document declares.
fn declared(bytes: &[u8]) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let data = decode(std::str::from_utf8(bytes)?).map_err(|_| "not decoded")?;
    let read = Authoring::restore(&data).map_err(|_| "not restored")?;
    let symbols = read.symbols();
    let mut found = Vec::new();
    for class in &symbols.classes {
        let base = class.base.and_then(|base| symbols.native(base));
        let base = base.ok_or("a class without an engine base")?;
        found.push((class.name.to_string(), base.name.to_string()));
    }
    found.sort();
    Ok(found)
}

#[test]
fn the_first_document_declares_the_classes_of_the_plan_only_when_asked() -> Test {
    let catalog = engine(ENGINE)?;
    let plan = with_classes(&catalog)?;
    let asked = plan.initial();
    assert!(asked.workspace && asked.skeletons);

    let wanted = [("Door", "Node3D"), ("Hero", "Node2D")];
    let wanted = wanted.map(|(name, base)| (name.to_owned(), base.to_owned()));
    let written = first_document(&plan, asked, Some(&catalog))?;
    assert_eq!(declared(&written)?, wanted);
    assert_eq!(library(&written)?.as_deref(), Some("Adopted"));

    let without = Options {
        skeletons: false,
        ..asked
    };
    let written = first_document(&plan, without, Some(&catalog))?;
    assert!(declared(&written)?.is_empty());
    assert_eq!(library(&written)?.as_deref(), Some("Adopted"));
    let written = first_document(&plan, asked, None)?;
    assert!(declared(&written)?.is_empty());
    assert_eq!(library(&written)?.as_deref(), Some("Adopted"));
    Ok(())
}

/// The class that shows the functions of a written document, when it names one.
fn library(bytes: &[u8]) -> Result<Option<String>, Box<dyn Error>> {
    let data = decode(std::str::from_utf8(bytes)?).map_err(|_| "not decoded")?;
    let read = Authoring::restore(&data).map_err(|_| "not restored")?;
    Ok(read.symbols().settings.library.as_deref().map(String::from))
}

/// The disk, with one name refused, taken by someone else first, or never
/// read back.
#[derive(Default)]
struct Faulty {
    refuse: Option<&'static str>,
    intrude: Option<&'static str>,
    mute: Option<&'static str>,
}

impl Fs for Faulty {
    fn read(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        if self.mute.is_some_and(|end| path.ends_with(end)) {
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
        real(path)
    }

    fn link(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        if self.refuse.is_some_and(|end| destination.ends_with(end)) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        if self.intrude.is_some_and(|end| destination.ends_with(end)) {
            fs::write(destination, "theirs")?;
        }
        Disk.link(staged, destination)
    }

    fn hold(&self, path: &Path) -> io::Result<Held> {
        Disk.hold(path)
    }

    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        Disk.replace(staged, destination)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        Disk.remove(path)
    }
}

/// The confirmation of the review that is in front of `desk`.
fn order(desk: &mut Desk) -> Result<Order, &'static str> {
    let options = desk.review()?;
    let held = desk.studio.hub.adoption().held().ok_or("no plan")?;
    Ok(Order {
        seen: Arc::clone(&held.plan),
        options,
        records: desk.studio.records(),
        store: desk.studio.build.store.clone(),
        preferences: desk.studio.preferences.clone(),
    })
}

#[test]
fn a_publication_cut_after_the_document_is_left_to_an_upgrade() -> Test {
    let mut desk = Desk::new()?;
    let order = order(&mut desk)?;
    let cut = Faulty {
        refuse: Some("Game.fwks"),
        ..Faulty::default()
    };
    let Outcome::Stopped(stopped) = adopt(&cut, &order) else {
        return Err("it did not stop".into());
    };
    assert_eq!(
        stopped.title,
        "Document created. Project registration incomplete."
    );
    assert!(stopped.upgrade);
    assert_eq!(stopped.published, [DOCUMENT]);
    assert!(desk.root.join(DOCUMENT).is_file());
    assert!(!desk.root.join("Game.fwks").exists());
    assert!(!desk.root.join(REPORT).exists());

    desk.send(HubMsg::Ask(Request::OpenFolder(desk.root.clone())));
    assert_eq!(desk.studio.hub.screen(), Screen::Welcome(Step::Upgrade));
    Ok(())
}

#[test]
fn a_document_another_wrote_first_is_left_as_it_is() -> Test {
    let mut desk = Desk::new()?;
    let order = order(&mut desk)?;
    let beaten = Faulty {
        intrude: Some(DOCUMENT),
        ..Faulty::default()
    };
    let Outcome::Stopped(stopped) = adopt(&beaten, &order) else {
        return Err("it did not stop".into());
    };
    assert!(!stopped.upgrade && stopped.published.is_empty());
    assert_eq!(fs::read(desk.root.join(DOCUMENT))?, b"theirs");
    assert!(!desk.root.join("Game.fwks").exists());
    assert!(!desk.root.join(REPORT).exists());
    Ok(())
}

#[test]
fn a_report_that_fails_waits_for_its_retry_and_holds_the_exit() -> Test {
    let mut desk = Desk::new()?;
    let order = order(&mut desk)?;
    let full = Faulty {
        refuse: Some(REPORT),
        ..Faulty::default()
    };
    let outcome = adopt(&full, &order);
    assert!(desk.root.join("Game.fwks").is_file());
    assert!(!desk.root.join(REPORT).exists());

    // What the worker of a confirmation would answer with.
    desk.studio.hub.adoption.writing = Some((900, Some(Consent::Trust)));
    desk.send(HubMsg::Review(super::super::Msg::Written(
        900,
        Some(Arc::new(outcome)),
    )));
    assert_eq!(desk.studio.hub.screen(), Screen::Workspace);
    let Some(Dialog::Report(pending)) = &desk.studio.files.dialog else {
        return Err("the report is not asked about".into());
    };
    let pending = (**pending).clone();
    let exit = Action::Command(FileCommand::Exit);
    drop(desk.studio.update(Message::File(exit)));
    assert!(matches!(desk.studio.files.dialog, Some(Dialog::Report(_))));

    let written = tree(&desk.root)?;
    drop(desk.studio.update(Message::File(Control::Confirm.action())));
    assert!(desk.studio.hub.publishing());
    desk.studio.deliver();
    assert!(desk.studio.files.dialog.is_none());
    assert_eq!(tree(&desk.root)?.len(), written.len() + 1);

    // Another report is never touched, nor one written over a changed project.
    fs::write(desk.root.join(REPORT), "mine")?;
    assert!(write_report(&Disk, &pending).is_err());
    assert_eq!(fs::read(desk.root.join(REPORT))?, b"mine");
    fs::remove_file(desk.root.join(REPORT))?;
    fs::write(desk.root.join("Game.fwks"), "frameworks-project 1\n")?;
    assert_eq!(write_report(&Disk, &pending), Err(String::from(UNLIKE)));
    assert!(!desk.root.join(REPORT).exists());
    Ok(())
}

#[test]
fn a_report_that_was_written_but_not_read_back_is_done_on_its_retry() -> Test {
    let mut desk = Desk::new()?;
    let order = order(&mut desk)?;
    let mute = Faulty {
        mute: Some(REPORT),
        ..Faulty::default()
    };
    let Outcome::Adopted(adopted) = adopt(&mute, &order) else {
        return Err("it did not adopt".into());
    };
    let pending = adopted.pending.ok_or("the report was confirmed")?;
    let written = tree(&desk.root)?;
    assert_eq!(write_report(&Disk, &pending), Ok(false));
    assert_eq!(tree(&desk.root)?, written);
    Ok(())
}

#[test]
fn a_registration_that_fails_grants_nothing() -> Test {
    let mut desk = Desk::new()?;
    let order = order(&mut desk)?;
    let cut = Faulty {
        refuse: Some("Game.fwks"),
        ..Faulty::default()
    };
    let outcome = adopt(&cut, &order);
    desk.studio.hub.adoption.writing = Some((900, Some(Consent::Trust)));
    desk.send(HubMsg::Review(super::super::Msg::Written(
        900,
        Some(Arc::new(outcome)),
    )));
    assert_eq!(desk.studio.hub.screen(), Screen::Welcome(Step::Review));
    assert!(desk.studio.prefs.trusted.is_empty());
    assert!(!crate::studio::trust::kept(
        desk.studio.preferences.as_deref(),
        &desk.root
    ));
    Ok(())
}
