//! A row of one document named by a dialogue of another: it is offered there, renamed
//! there, and undone there with the table.

use super::super::{Msg, RowMsg, RowPart};
use crate::storage::tests::Scratch;
use crate::studio::declare::Act;
use crate::studio::workspace::Binding;
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use std::path::Path;
use visual::authoring::{Authoring, PortDraft, Refactor};
use visual::document::{DocumentId, encode};
use visual::graph::{Literal, MAX_TEXT, SymbolId};
use visual::semantic::{Beat, Content, Dialogue, Held, Purity, Row, Settings, Table, Then};

type Outcome = Result<(), Box<dyn Error>>;

fn commit(
    authoring: &mut Authoring,
    refactor: &Refactor,
) -> Result<Option<SymbolId>, &'static str> {
    let plan = authoring.plan(refactor).map_err(|error| error.message())?;
    let made = authoring.commit(plan).map_err(|error| error.message())?;
    Ok(made.symbol)
}

fn document(id: u128, library: &str) -> Result<Authoring, &'static str> {
    let mut authoring = Authoring::new(DocumentId::new(id), []).map_err(|error| error.message())?;
    let settings = Settings {
        library: Some(library.into()),
        ..Settings::default()
    };
    commit(&mut authoring, &Refactor::CreateFunction)?;
    commit(&mut authoring, &Refactor::Configure(settings))?;
    Ok(authoring)
}

fn save(authoring: &Authoring, path: &Path) -> Outcome {
    let data = authoring.snapshot().map_err(|error| error.message())?;
    let text = encode(&data).map_err(|error| error.problem.message())?;
    fs::write(path, text)?;
    Ok(())
}

/// The table of the tags `a` and `b`, and its identity.
fn tables() -> Result<(Authoring, SymbolId), Box<dyn Error>> {
    let mut authoring = document(1, "Tables")?;
    let of = commit(&mut authoring, &Refactor::CreateStructure)?.ok_or("no structure")?;
    let name = "Tag".into();
    commit(&mut authoring, &Refactor::Rename { id: of, name })?;
    let id = commit(&mut authoring, &Refactor::CreateTable(of))?.ok_or("no table")?;
    let rows = ["a", "b"].map(|name| Row {
        name: name.into(),
        value: Literal::Record {
            of,
            fields: Box::default(),
        },
    });
    let what = Box::new(Held::Table(Table {
        of,
        rows: rows.into(),
        source: Default::default(),
    }));
    commit(&mut authoring, &Refactor::SetContent { id, what })?;
    Ok((authoring, id))
}

/// A dialogue that tags with `b`.
fn talks() -> Result<Authoring, Box<dyn Error>> {
    let mut authoring = document(2, "Talks")?;
    let id = commit(&mut authoring, &Refactor::CreateDialogue)?.ok_or("no dialogue")?;
    let beats = vec![Beat::Do {
        act: visual::semantic::Act::AddTag("b".into()),
        then: Then::End,
    }];
    let what = Box::new(Held::Dialogue(Dialogue { beats }));
    commit(&mut authoring, &Refactor::SetContent { id, what })?;
    Ok(authoring)
}

/// The names the dialogue of the project keeps, wherever it is open.
fn named(studio: &Studio) -> Vec<String> {
    let documents = studio.workspace.documents().iter();
    let contents = documents.flat_map(|held| held.authoring().symbols().contents.iter());
    let rows = contents.flat_map(|held| held.what.rows_named());
    rows.map(|(_, row)| row.to_string()).collect()
}

/// Type the name of the open row and submit it.
fn rename(studio: &mut Studio, name: &str) {
    let typed = Msg::Rows(RowMsg::Type(RowPart::Name, name.into()));
    drop(studio.update(Message::Content(typed)));
    let commit = Msg::Rows(RowMsg::Commit(RowPart::Name));
    drop(studio.update(Message::Content(commit)));
}

#[test]
fn a_row_renamed_is_renamed_in_the_dialogues_of_the_project_as_one_change() -> Outcome {
    let held = Scratch::new()?;
    let (tables, table) = tables()?;
    save(&tables, &held.file("Tables.fwdoc"))?;
    save(&talks()?, &held.file("Talks.fwdoc"))?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let loaded = crate::storage::load(&crate::storage::Disk, &held.file("Tables.fwdoc"));
    let loaded = loaded.map_err(|error| error.message())?;
    let binding = Binding {
        path: loaded.path,
        base: loaded.base,
    };
    let adopted = studio
        .workspace
        .adopt(&loaded.document, "Tables".into(), Some(binding));
    let key = adopted.map_err(|error| error.message())?;
    studio.workspace.activate(key);
    studio.choose_project(Some(held.path().to_path_buf()));
    drop(studio.update(Message::Declare(Act::Select(table))));
    drop(studio.update(Message::Content(Msg::Rows(RowMsg::Select(1)))));
    // A name another row has is refused, and no closed document stays open.
    let open = studio.workspace.documents().len();
    rename(&mut studio, "a");
    assert_eq!(studio.workspace.documents().len(), open);
    rename(&mut studio, "c");
    assert_eq!(named(&studio), ["c"], "{:?}", studio.status);
    assert_eq!(studio.workspace.documents().len(), open + 1);
    drop(studio.update(Message::Undo));
    assert_eq!(named(&studio), ["b"]);
    drop(studio.update(Message::Redo));
    assert_eq!(named(&studio), ["c"]);
    Ok(())
}

/// A studio that shows the document `name` of the project in `held`.
fn showing(held: &Scratch, name: &str) -> Result<(Studio, u64), Box<dyn Error>> {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let loaded = crate::storage::load(&crate::storage::Disk, &held.file(name));
    let loaded = loaded.map_err(|error| error.message())?;
    let binding = Binding {
        path: loaded.path,
        base: loaded.base,
    };
    let adopted = studio
        .workspace
        .adopt(&loaded.document, name.into(), Some(binding));
    let key = adopted.map_err(|error| error.message())?;
    studio.workspace.activate(key);
    studio.choose_project(Some(held.path().to_path_buf()));
    Ok((studio, key))
}

#[test]
fn content_is_written_with_the_rows_that_a_closed_document_declares() -> Outcome {
    let held = Scratch::new()?;
    let (tables, _) = tables()?;
    save(&tables, &held.file("Tables.fwdoc"))?;
    save(&talks()?, &held.file("Talks.fwdoc"))?;
    let (mut studio, key) = showing(&held, "Talks.fwdoc")?;
    studio.write_content(key, &held.file("talks.rs"));
    assert_eq!(studio.status, "Game content written");
    let written = fs::read_to_string(held.file("talks.rs"))?;
    assert!(written.contains("Action::AddTag(1)"), "{written}");
    Ok(())
}

/// The dialogue of `talks`, and an ability whose cell of cues names `b` and has no room
/// for a longer name.
fn crowded() -> Result<Authoring, Box<dyn Error>> {
    let mut authoring = talks()?;
    for made in [
        Refactor::CreateQuests,
        Refactor::CreateRules,
        Refactor::CreateItems,
        Refactor::CreateHost,
    ] {
        commit(&mut authoring, &made)?;
    }
    let symbols = authoring.symbols();
    let structure = symbols
        .structures
        .iter()
        .find(|held| *held.name == *"Ability");
    let structure = structure.ok_or("no structure of abilities")?;
    let cue = structure.fields.iter().find(|port| *port.name == *"Cue");
    let (of, cue) = (structure.id, cue.ok_or("no field of cues")?.id);
    let of_abilities = |held: &&Content| held.table().is_some_and(|table| table.of == of);
    let id = symbols.contents.iter().find(of_abilities);
    let id = id.ok_or("no table of abilities")?.id;
    let cues = ["b, ", &"x".repeat(MAX_TEXT - 3)].concat();
    let row = Row {
        name: "strike".into(),
        value: Literal::Record {
            of,
            fields: [(cue, Literal::Text(cues.into()))].into(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of,
        rows: vec![row],
        source: Default::default(),
    }));
    commit(&mut authoring, &Refactor::SetContent { id, what })?;
    Ok(authoring)
}

#[test]
fn a_rename_that_another_document_cannot_follow_is_refused_whole() -> Outcome {
    let held = Scratch::new()?;
    let (tables, table) = tables()?;
    save(&tables, &held.file("Tables.fwdoc"))?;
    save(&crowded()?, &held.file("Talks.fwdoc"))?;
    let (mut studio, _) = showing(&held, "Tables.fwdoc")?;
    drop(studio.update(Message::Declare(Act::Select(table))));
    drop(studio.update(Message::Content(Msg::Rows(RowMsg::Select(1)))));
    let open = studio.workspace.documents().len();
    rename(&mut studio, "longer");
    assert!(studio.declarations.error.is_some());
    assert_eq!(studio.workspace.documents().len(), open);
    let symbols = studio.content().and_then(|held| held.table());
    let names = symbols.map(|held| held.rows.iter().map(|row| &*row.name).collect::<Vec<_>>());
    assert_eq!(names, Some(vec!["a", "b"]));
    Ok(())
}

/// The rules of a game, whose ability `strike` runs the class `Slash`.
fn runs() -> Result<Authoring, Box<dyn Error>> {
    let mut authoring = document(1, "Rules")?;
    for made in [Refactor::CreateRules, Refactor::CreateHost] {
        commit(&mut authoring, &made)?;
    }
    let symbols = authoring.symbols();
    let structure = symbols
        .structures
        .iter()
        .find(|held| *held.name == *"Ability");
    let structure = structure.ok_or("no structure of abilities")?;
    let graph = structure.fields.iter().find(|port| *port.name == *"Graph");
    let (of, graph) = (structure.id, graph.ok_or("no field of graphs")?.id);
    let of_abilities = |held: &&Content| held.table().is_some_and(|table| table.of == of);
    let id = symbols.contents.iter().find(of_abilities);
    let id = id.ok_or("no table of abilities")?.id;
    let row = Row {
        name: "strike".into(),
        value: Literal::Record {
            of,
            fields: [(graph, Literal::Text("Slash".into()))].into(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of,
        rows: vec![row],
        source: Default::default(),
    }));
    commit(&mut authoring, &Refactor::SetContent { id, what })?;
    Ok(authoring)
}

/// What the cells of the abilities say of the class they run.
fn run_by(studio: &Studio) -> Vec<String> {
    let documents = studio.workspace.documents().iter();
    let symbols = documents.map(|held| held.authoring().symbols());
    let named = symbols.flat_map(|held| {
        let tables = held.contents.iter().filter_map(Content::table);
        tables.flat_map(|table| {
            let structure = held.structure(table.of);
            let graph = structure
                .and_then(|structure| structure.fields.iter().find(|port| *port.name == *"Graph"));
            let rows = graph.into_iter().flat_map(|port| {
                let rows = table.rows.iter();
                rows.map(|row| port.in_row(&row.value))
            });
            rows.filter_map(|value| match value {
                Literal::Text(text) => Some(text.to_string()),
                _ => None,
            })
        })
    });
    named.collect()
}

#[test]
fn a_class_renamed_is_renamed_in_the_cells_of_the_project() -> Outcome {
    let held = Scratch::new()?;
    save(&runs()?, &held.file("Rules.fwdoc"))?;
    let mut ability = document(2, "Ability")?;
    let class = commit(&mut ability, &Refactor::CreateClass)?.ok_or("no class")?;
    let name = "Slash".into();
    commit(&mut ability, &Refactor::Rename { id: class, name })?;
    let set = Refactor::SetAbility {
        class,
        ability: true,
    };
    commit(&mut ability, &set)?;
    save(&ability, &held.file("Ability.fwdoc"))?;
    let (mut studio, _) = showing(&held, "Ability.fwdoc")?;
    drop(studio.update(Message::Declare(Act::Select(class))));
    drop(studio.update(Message::Declare(Act::Name("Cleave".into()))));
    drop(studio.update(Message::Declare(Act::CommitName)));
    assert_eq!(run_by(&studio), ["Cleave"], "{:?}", studio.status);
    drop(studio.update(Message::Undo));
    assert_eq!(run_by(&studio), ["Slash"]);
    Ok(())
}

/// A pure function that reads an attribute of the source, and an empty table of
/// changes to name it in.
fn reads_health() -> Result<(Authoring, SymbolId), Box<dyn Error>> {
    let mut authoring = document(2, "Math")?;
    let id = commit(&mut authoring, &Refactor::CreateFunction)?.ok_or("no function")?;
    let number = |name: &str| PortDraft {
        id: None,
        name: name.into(),
        default: Literal::Float(Default::default()),
    };
    let signature = Refactor::SetSignature {
        id,
        inputs: vec![number("Source_Health")],
        outputs: vec![number("amount")],
    };
    commit(&mut authoring, &signature)?;
    let pure = Refactor::SetPurity {
        id,
        purity: Purity::Pure,
    };
    commit(&mut authoring, &pure)?;
    let of = commit(&mut authoring, &Refactor::CreateStructure)?.ok_or("no structure")?;
    let name = "Change".into();
    commit(&mut authoring, &Refactor::Rename { id: of, name })?;
    let table = commit(&mut authoring, &Refactor::CreateTable(of))?.ok_or("no table")?;
    Ok((authoring, table))
}

#[test]
fn a_calculation_is_judged_by_the_rows_that_a_closed_document_declares() -> Outcome {
    let held = Scratch::new()?;
    let mut rules = document(1, "Rules")?;
    commit(&mut rules, &Refactor::CreateRules)?;
    let symbols = rules.symbols();
    let structure = symbols
        .structures
        .iter()
        .find(|held| *held.name == *"Attribute");
    let of = structure.ok_or("no structure of attributes")?.id;
    let of_attributes = |held: &&Content| held.table().is_some_and(|table| table.of == of);
    let id = symbols.contents.iter().find(of_attributes);
    let id = id.ok_or("no table of attributes")?.id;
    let row = Row {
        name: "Health".into(),
        value: Literal::Record {
            of,
            fields: Box::default(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of,
        rows: vec![row],
        source: Default::default(),
    }));
    commit(&mut rules, &Refactor::SetContent { id, what })?;
    save(&rules, &held.file("Rules.fwdoc"))?;
    let (math, table) = reads_health()?;
    save(&math, &held.file("Math.fwdoc"))?;
    let (mut studio, _) = showing(&held, "Math.fwdoc")?;
    drop(studio.update(Message::Declare(Act::Select(table))));
    let offered = studio.named_in("Change", "Calculation");
    let offered = offered.map(|(names, _)| names.len());
    assert_eq!(offered, Some(1));
    Ok(())
}
