//! What a document takes of another is taken again, without being asked, as
//! it is opened and before it is compiled.

use crate::storage::tests::Scratch;
use crate::storage::{self, Disk, EXTENSION};
use crate::studio::Studio;
use crate::studio::build::project::Folder;
use std::error::Error;
use std::path::PathBuf;
use visual::authoring::{Authoring, PortDraft, Refactor, StructureError};
use visual::document::DocumentId;
use visual::graph::{GraphError, Literal, Session, SymbolId};

type Outcome = Result<(), Box<dyn Error>>;

fn document(number: u128) -> Result<Authoring, Box<dyn Error>> {
    let session = Session::new(64, 64).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let made = Authoring::new(DocumentId::new(number), graphs);
    Ok(made.map_err(|error| error.message())?)
}

fn commit(document: &mut Authoring, refactor: &Refactor) -> Result<SymbolId, Box<dyn Error>> {
    let plan = document.plan(refactor).map_err(StructureError::message)?;
    let outcome = document.commit(plan).map_err(StructureError::message)?;
    outcome.symbol.ok_or_else(|| "nothing was declared".into())
}

fn field(name: &str) -> PortDraft {
    PortDraft {
        id: None,
        name: name.into(),
        default: Literal::Integer(0),
    }
}

/// The folder of a project whose second document took a structure and a table
/// before the first one gave the structure another field.
fn project() -> Result<(Scratch, PathBuf, SymbolId), Box<dyn Error>> {
    let mut items = document(1)?;
    let structure = commit(&mut items, &Refactor::CreateStructure)?;
    let fields = Refactor::SetFields {
        id: structure,
        fields: vec![field("price")],
    };
    commit(&mut items, &fields)?;
    let table = commit(&mut items, &Refactor::CreateTable(structure))?;
    let mut reader = document(2)?;
    let loans = items.lend(&[table]).map_err(StructureError::message)?;
    let taken = commit(&mut reader, &Refactor::Borrow(Box::new(loans)))?;
    let price = items.symbols().structure(structure);
    let price = price.and_then(|held| held.fields.first());
    let kept = PortDraft {
        id: price.map(|port| port.id),
        ..field("price")
    };
    let fields = Refactor::SetFields {
        id: structure,
        fields: vec![kept, field("weight")],
    };
    commit(&mut items, &fields)?;
    let folder = Scratch::new()?;
    let mut paths = Vec::new();
    for (name, held) in [("items", &items), ("reader", &reader)] {
        let data = held.snapshot().map_err(|error| error.message())?;
        let text = visual::document::encode(&data).map_err(|error| error.problem.message())?;
        let path = folder.file(&[name, ".", EXTENSION].concat());
        std::fs::write(&path, text)?;
        paths.push(path);
    }
    let reader = paths.pop().ok_or("nothing was written")?;
    Ok((folder, reader, taken))
}

/// How many fields the structure of the borrowed table has in front.
fn fields(studio: &Studio, table: SymbolId) -> Option<usize> {
    let symbols = studio.authoring()?.symbols();
    let of = symbols.content(table)?.table()?.of;
    Some(symbols.structure(of)?.fields.len())
}

#[test]
fn a_build_says_which_change_of_another_document_it_could_not_take() -> Outcome {
    let (folder, reader, table) = project()?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    for path in [reader, folder.file(&["items", ".", EXTENSION].concat())] {
        let loaded = storage::load(&Disk, &path).map_err(|_| "unreadable")?;
        let name = path.file_stem().ok_or("no name")?.to_string_lossy();
        let binding = crate::studio::workspace::Binding {
            path: path.clone(),
            base: loaded.base,
        };
        let opened = studio
            .workspace
            .adopt(&loaded.document, name.into_owned(), Some(binding));
        opened.map_err(|_| "not opened")?;
    }
    let key = |studio: &Studio, id| {
        let mut open = studio.workspace.documents().iter();
        open.find(|held| held.id() == DocumentId::new(id))
            .map(|held| held.key())
    };
    // The reader gives a structure of its own the name the lender then takes.
    let name = |studio: &mut Studio, key, refactor: Refactor| -> Result<SymbolId, Box<dyn Error>> {
        let document = studio.workspace.get(key).ok_or("not open")?;
        let plan = document.plan(&refactor).map_err(StructureError::message)?;
        let outcome = studio.workspace.commit(key, plan);
        let outcome = outcome.map_err(StructureError::message)?;
        outcome.symbol.ok_or_else(|| "nothing was declared".into())
    };
    let reader = key(&studio, 2).ok_or("the reader is not open")?;
    let items = key(&studio, 1).ok_or("the lender is not open")?;
    let own = name(&mut studio, reader, Refactor::CreateStructure)?;
    let renamed = Refactor::Rename {
        id: own,
        name: "Ware".into(),
    };
    name(&mut studio, reader, renamed)?;
    let lent = studio.workspace.get(items).ok_or("not open")?;
    let lent = lent.authoring().symbols().structures.first();
    let lent = lent.ok_or("no structure")?.id;
    let renamed = Refactor::Rename {
        id: lent,
        name: "Ware".into(),
    };
    name(&mut studio, items, renamed)?;
    studio.workspace.activate(reader);
    studio.choose_project(Some(folder.path().to_path_buf()));
    let work = studio.admit(false).ok_or("no request was taken")?;
    let token = work.token();
    drop(studio.conclude(token, work.run()));
    assert_eq!(fields(&studio, table), Some(1));
    let lines = studio.build.lines.iter().map(|line| &*line.text);
    let lines = lines.collect::<Vec<_>>();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("could not take again")),
        "{lines:?}"
    );
    Ok(())
}

#[test]
fn opening_a_document_takes_again_what_changed_in_the_project() -> Outcome {
    let (folder, reader, table) = project()?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let loaded = storage::load(&Disk, &reader).map_err(|_| "unreadable")?;
    let project = Folder::of(folder.path()).ok_or("no folder")?;
    drop(studio.integrate(&loaded, Some(&project))?);
    assert_eq!(fields(&studio, table), Some(2));
    // It is a change of the document, which can be undone and saved.
    assert!(studio.workspace.can_undo());
    Ok(())
}

/// Both documents of `project` open and the reader in front, with no folder
/// chosen as a project.
fn both_open(folder: &Scratch, reader: PathBuf) -> Result<Studio, Box<dyn Error>> {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    for path in [reader, folder.file(&["items", ".", EXTENSION].concat())] {
        let loaded = storage::load(&Disk, &path).map_err(|_| "unreadable")?;
        let name = path.file_stem().ok_or("no name")?.to_string_lossy();
        let binding = crate::studio::workspace::Binding {
            path: path.clone(),
            base: loaded.base,
        };
        let opened = studio
            .workspace
            .adopt(&loaded.document, name.into_owned(), Some(binding));
        opened.map_err(|_| "not opened")?;
    }
    let reader = studio.workspace.documents().iter();
    let mut reader = reader.filter(|held| held.id() == DocumentId::new(2));
    let key = reader.next().ok_or("the reader is not open")?.key();
    studio.workspace.activate(key);
    Ok(studio)
}

#[test]
fn a_document_outside_a_project_is_built_with_every_one_it_borrows_from() -> Outcome {
    let (folder, reader, _) = project()?;
    let studio = both_open(&folder, reader)?;
    let source = studio.workspace.source(None).ok_or("no source")?;
    assert_eq!(source.keys().count(), 2);
    Ok(())
}

#[test]
fn a_build_takes_again_what_changed_in_the_open_documents() -> Outcome {
    let (folder, reader, table) = project()?;
    let mut studio = both_open(&folder, reader)?;
    assert_eq!(fields(&studio, table), Some(1));
    assert!(studio.admit(false).is_some());
    assert_eq!(fields(&studio, table), Some(2));
    Ok(())
}
