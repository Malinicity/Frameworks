//! The words of quests and objectives are optional columns, written on the book
//! and kept out of what saved journals are signed with.

use super::{sample, signatures, text, written};
use visual::graph::{Literal, SymbolId};
use visual::semantic::{Held, Port, Symbols};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The sample with the column `name` added to the structure `of`, its first row saying `words`.
fn with(symbols: &mut Symbols, of: &str, name: &str, words: Literal) {
    // A column no structure of the sample has: its identity follows from its name.
    let id = SymbolId::new(name.bytes().map(u32::from).sum::<u32>() + 9_000);
    let Some(structure) = symbols.structures.iter_mut().find(|held| &*held.name == of) else {
        return;
    };
    structure.fields.push(Port {
        id,
        name: name.into(),
        default: text(""),
    });
    for held in &mut symbols.contents {
        if let Held::Table(table) = &mut held.what
            && &*held.name == of
            && let Some(row) = table.rows.first_mut()
            && let Literal::Record { fields, .. } = &mut row.value
        {
            let mut said = fields.to_vec();
            said.push((id, words.clone()));
            *fields = said.into();
        }
    }
}

#[test]
fn the_words_of_a_quest_are_written_on_its_book() -> Outcome {
    let mut symbols = sample();
    with(&mut symbols, "Quest", "Title", text("Herbs \"wanted\""));
    with(&mut symbols, "Quest", "Description", text("Two\nlines"));
    with(&mut symbols, "Objective", "Text", text("Look around"));
    let source = written(&symbols)?;
    let line = "quest_core::QuestText { quest: quest_core::QuestId(0), title: \"Herbs \\\"wanted\\\"\", description: \"Two\\nlines\", objectives: &[\"Look around\"] },";
    for line in [".with_texts(&[", line] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    assert_eq!(signatures(&symbols)?, signatures(&sample())?);
    Ok(())
}

#[test]
fn a_document_without_words_is_written_as_before() -> Outcome {
    let mut symbols = sample();
    with(&mut symbols, "Quest", "Title", text(""));
    assert_eq!(written(&symbols)?, written(&sample())?);
    Ok(())
}

#[test]
fn words_that_are_not_text_are_refused() {
    let mut symbols = sample();
    with(&mut symbols, "Objective", "Text", Literal::Integer(1));
    let refused = compiler::content(&symbols);
    assert!(
        matches!(refused, Err(why) if why.contains("Text of an objective")),
        "{refused:?}"
    );
}
