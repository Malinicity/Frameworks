//! One game from the content of several documents.

use compiler::{Input, Reason, Refusals};
use visual::authoring::Authoring;
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, decode};
use visual::graph::{GraphData, SymbolId};
use visual::semantic::{
    Act, Beat, CellRef, Check, Content, Held, RowIndex, RowRef, StateTree, Symbols, TreeTask,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// What a call of the libraries under test said it could not do.
#[derive(Debug)]
struct Failed(Box<dyn std::fmt::Debug>);

impl std::fmt::Display for Failed {
    fn fmt(&self, shown: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(shown)
    }
}

impl std::error::Error for Failed {}

fn failed(what: impl std::fmt::Debug + 'static) -> Failed {
    Failed(Box::new(what))
}

fn whole() -> Result<DocumentData, Box<dyn std::error::Error>> {
    let text = include_str!("../../../examples/action_sample/smith.fwdoc");
    Ok(decode(text).map_err(failed)?)
}

/// The sample as it is once it has been opened: its rows named.
fn named() -> Result<DocumentData, Box<dyn std::error::Error>> {
    let data = whole()?;
    let opened = Authoring::restore(&data).map_err(failed)?;
    let symbols = opened.symbols().clone();
    Ok(DocumentData { symbols, ..data })
}

fn is_dialogue(held: &Content) -> bool {
    held.dialogue().is_some()
}

/// The sample split in two: everything but its dialogues, and its dialogues alone.
fn split(data: &DocumentData) -> (DocumentData, DocumentData) {
    let mut tables = data.clone();
    tables.symbols.contents.retain(|held| !is_dialogue(held));
    let mut talks = data.clone();
    talks.id = DocumentId::new(data.id.number().wrapping_add(1));
    talks.graphs = vec![NamedGraph {
        id: GraphId::new(1),
        name: "Talks.graph".into(),
        data: GraphData::default(),
    }];
    talks.next_graph = talks.next_graph.max(2);
    let mut symbols = Symbols::default();
    symbols.contents = data.symbols.contents.clone();
    symbols.contents.retain(is_dialogue);
    talks.symbols = symbols;
    (tables, talks)
}

fn built(
    documents: &[&DocumentData],
) -> Result<Result<String, Refusals>, Box<dyn std::error::Error>> {
    let authorings: Vec<Authoring> = documents
        .iter()
        .map(|data| Authoring::restore(data))
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    let compiled = Input::project(&authorings).and_then(|input| compiler::compile(&input));
    Ok(compiled.map(|generated| {
        let mut files = generated.files.into_iter();
        let content = files.find(|file| file.path == "src/content.rs");
        content.map_or_else(String::new, |file| file.text)
    }))
}

fn content(documents: &[&DocumentData]) -> Result<String, Box<dyn std::error::Error>> {
    Ok(built(documents)?.map_err(failed)?)
}

/// Whether it was refused as content of the game, saying `words`.
fn refused(documents: &[&DocumentData], words: &str) -> Result<usize, Box<dyn std::error::Error>> {
    let Err(refusals) = built(documents)? else {
        return Err("it was built".into());
    };
    let found = refusals.all().iter().find(|refusal| {
        matches!(&refusal.reason,
            Reason::GameContent(why)
            | Reason::BeatContent { why, .. }
            | Reason::StateContent { why, .. } if why.contains(words))
    });
    let Some(found) = found else {
        return Err(failed(refusals).into());
    };
    Ok(found.others.len())
}

#[test]
fn a_document_of_an_earlier_form_is_named_when_opened_and_builds_the_same() -> Outcome {
    let opened = named()?;
    let rows: Vec<_> = opened
        .symbols
        .contents
        .iter()
        .flat_map(|held| held.what.rows_named())
        .collect();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|(_, row)| row.name().is_some()), "{rows:?}");
    // What is written has the numbers the earlier form states.
    let written = compiler::content(&opened.symbols)?.ok_or("nothing written")?;
    for stated in [
        "Action::Trade { key: 0, count: 2, give: 2, units: 1 }",
        "cx.view.item_count(0) >= 2",
        "cx.view.attribute(2) >= 15.0",
        "Action::StartQuest(0)",
        "Action::ActivateAbility(0)",
    ] {
        assert!(written.contains(stated), "{stated}\n{written}");
    }
    // Saved in the newest form and opened again, it is the same.
    let saved = visual::document::encode(&opened).map_err(failed)?;
    let again = decode(&saved).map_err(failed)?;
    assert_eq!(again.symbols, opened.symbols);
    Ok(())
}

#[test]
fn dialogues_of_another_document_build_the_content_of_one() -> Outcome {
    let data = named()?;
    let (tables, talks) = split(&data);
    assert_eq!(content(&[&tables, &talks])?, content(&[&data])?);
    Ok(())
}

#[test]
fn a_row_moved_in_another_document_is_still_the_row_named() -> Outcome {
    let data = named()?;
    let (mut tables, talks) = split(&data);
    let items = tables
        .symbols
        .contents
        .iter_mut()
        .find_map(|held| match &mut held.what {
            Held::Table(table) if &*held.name == "Items" => Some(table),
            _ => None,
        })
        .ok_or("no items")?;
    // The dialogue trades the herb, row 0, for the potion, row 2.
    items.rows.swap(0, 2);
    let moved = content(&[&tables, &talks])?;
    assert!(
        moved.contains("Action::Trade { key: 2, count: 2, give: 0, units: 1 }"),
        "{moved}"
    );
    assert!(moved.contains("cx.view.item_count(2) >= 2"), "{moved}");
    Ok(())
}

/// The dialogue of the smith, with one more beat that gives `key`.
fn gives(talks: &mut DocumentData, key: RowRef) -> Outcome {
    let asked = talks
        .symbols
        .contents
        .iter_mut()
        .find_map(|held| match &mut held.what {
            Held::Dialogue(dialogue) if &*held.name == "Smith" => Some(dialogue),
            _ => None,
        })
        .ok_or("no dialogue")?;
    asked.beats.push(Beat::Do {
        act: Act::GiveItem { key, count: 1 },
        then: visual::semantic::Then::End,
    });
    Ok(())
}

#[test]
fn rows_named_before_and_after_another_document_grew_are_each_their_own() -> Outcome {
    let data = named()?;
    let (mut tables, mut talks) = split(&data);
    let items = tables
        .symbols
        .contents
        .iter_mut()
        .find_map(|held| match &mut held.what {
            Held::Table(table) if &*held.name == "Items" => Some(table),
            _ => None,
        })
        .ok_or("no items")?;
    // A row put before every other one, and a beat that names it beside those
    // that named the rows as they stood.
    let mut shield = items.rows.first().ok_or("no row")?.clone();
    shield.name = "shield".into();
    items.rows.insert(0, shield);
    gives(&mut talks, "shield".into())?;
    let written = content(&[&tables, &talks])?;
    for line in [
        "Action::GiveItem { key: 0, count: 1 }",
        "Action::Trade { key: 1, count: 2, give: 3, units: 1 }",
    ] {
        assert!(written.contains(line), "{line}\n{written}");
    }
    Ok(())
}

#[test]
fn a_row_given_by_number_where_its_table_is_known_is_refused() -> Outcome {
    let data = named()?;
    let (tables, mut talks) = split(&data);
    gives(&mut talks, RowRef::Number(1))?;
    refused(&[&tables, &talks], "names an item by number")?;
    Ok(())
}

#[test]
fn a_name_that_no_table_has_is_refused() -> Outcome {
    let data = named()?;
    let (tables, mut talks) = split(&data);
    let asked = talks
        .symbols
        .contents
        .iter_mut()
        .find_map(|held| match &mut held.what {
            Held::Dialogue(dialogue) if &*held.name == "Smith" => Some(dialogue),
            _ => None,
        })
        .ok_or("no dialogue")?;
    asked.beats.push(Beat::Do {
        act: Act::GiveItem {
            key: "gone".into(),
            count: 1,
        },
        then: visual::semantic::Then::End,
    });
    refused(&[&tables, &talks], "names an item")?;
    Ok(())
}

#[test]
fn a_table_declared_in_two_documents_is_refused_with_both() -> Outcome {
    let data = named()?;
    let (tables, mut talks) = split(&data);
    let items = data
        .symbols
        .contents
        .iter()
        .find(|held| &*held.name == "Items")
        .ok_or("no items")?;
    let of = items.table().ok_or("not a table")?.of;
    let structure = data.symbols.structure(of).ok_or("no structure")?;
    talks.symbols.structures.push(structure.clone());
    talks.symbols.contents.push(items.clone());
    talks.symbols.contents.sort_by_key(|held| held.id);
    assert_eq!(
        refused(&[&tables, &talks], "table Item is declared in two")?,
        1
    );
    Ok(())
}

#[test]
fn two_dialogues_of_one_name_in_two_documents_are_refused() -> Outcome {
    let data = named()?;
    let (_, talks) = split(&data);
    assert_eq!(refused(&[&data, &talks], "dialogue of the same name")?, 1);
    Ok(())
}

/// A tree that runs a dialogue and asks for an item, in the document of the dialogues.
fn tree(talks: &DocumentData) -> Result<Content, Box<dyn std::error::Error>> {
    let talk = talks.symbols.contents.first().ok_or("no dialogue")?.id;
    let mut tree = StateTree::new();
    let root = tree.states.first_mut().ok_or("no root")?;
    root.asks = Check::Item {
        key: 2.into(),
        at_least: 1,
    };
    root.tasks = vec![TreeTask::Talk(Some(talk))];
    tree.number();
    let mut held = Held::StateTree(tree);
    held.name_rows(&RowIndex::of([&whole()?.symbols]), None);
    Ok(Content {
        // An identity the other document gives to something else.
        id: SymbolId::new(14),
        name: "Keeper".into(),
        what: held,
    })
}

#[test]
fn a_cell_that_is_not_there_names_the_state_that_reads_it() -> Outcome {
    let data = named()?;
    let (tables, mut talks) = split(&data);
    let mut keeper = tree(&talks)?;
    let cell = CellRef::of("@Nope.Row.column").ok_or("not a cell")?;
    if let Held::StateTree(held) = &mut keeper.what {
        let root = held.states.first_mut().ok_or("no root")?;
        root.tasks.push(TreeTask::WaitFor(cell));
    }
    talks.symbols.contents.push(keeper);
    talks.symbols.contents.sort_by_key(|held| held.id);
    let Err(refusals) = built(&[&tables, &talks])? else {
        return Err("it was built".into());
    };
    let said = refusals.all().iter().any(|refusal| {
        matches!(refusal.reason, Reason::StateContent { why, state: 0 } if why.contains("no table"))
    });
    assert!(said, "{refusals:?}");
    Ok(())
}

#[test]
fn a_tree_of_another_document_is_written_as_it_is_in_one() -> Outcome {
    let data = named()?;
    let (tables, mut talks) = split(&data);
    talks.symbols.contents.push(tree(&talks)?);
    talks.symbols.contents.sort_by_key(|held| held.id);
    let apart = content(&[&tables, &talks])?;
    let mut together = data.clone();
    let mut held = tree(&talks)?;
    held.id = SymbolId::new(together.next_symbol);
    together.next_symbol += 1;
    together.symbols.contents.push(held);
    assert_eq!(apart, content(&[&together])?);
    Ok(())
}
