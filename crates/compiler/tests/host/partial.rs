//! A document installs the cores it has content for, with no rows that only fill a table.

use super::{sample, written};
use compiler::{Input, compile};
use visual::authoring::Authoring;
use visual::semantic::{Act, Beat, Held, Symbols, Then};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The sample with only the tables called as `kept`.
fn only(kept: &[&str]) -> Symbols {
    let mut symbols = sample();
    symbols.contents.retain(|held| kept.contains(&&*held.name));
    symbols
        .structures
        .retain(|held| kept.contains(&&*held.name));
    symbols
}

fn holds(source: &str, has: &[&str], lacks: &[&str]) {
    for line in has {
        assert!(source.contains(line), "{line}\n{source}");
    }
    for line in lacks {
        assert!(!source.contains(line), "{line}\n{source}");
    }
}

#[test]
fn items_and_a_bag_are_a_game_on_their_own() -> Outcome {
    holds(
        &written(&only(&["Item", "Bag"]))?,
        &[
            "catalog()?.with_schema(",
            "quest_core::BookBuilder::new()",
            "quests: Vec::new(),",
            "_library: &gas_core::library::Library,",
            "_table: &gas_core::tags::TagTable,",
        ],
        &["QUESTS", "book(&Names"],
    );
    Ok(())
}

#[test]
fn quests_are_a_game_on_their_own() -> Outcome {
    holds(
        &written(&only(&["Quest", "Objective", "Event", "Tag"]))?,
        &[
            "max_items: 1,",
            "inventory_core::CatalogBuilder::new().build().with_schema(",
            "items: Vec::new(),",
            "quests: QUESTS.to_vec(),",
        ],
        &["catalog()?", "ITEMS"],
    );
    Ok(())
}

#[test]
fn a_reward_that_gives_what_no_table_holds_is_refused() {
    let held = compiler::content(&only(&["Quest", "Objective", "Event", "Reward"]));
    assert!(matches!(held, Err(why) if why.contains("table of items")));
}

/// The content source a build of the sample's dialogue writes, saying `beat` and nothing else.
fn built(beat: Beat, kept: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
    let text = include_str!("../../../../examples/action_sample/smith.fwdoc");
    let mut data = visual::document::decode(text).map_err(|_| "the sample does not decode")?;
    let of: Vec<_> = data
        .symbols
        .structures
        .iter()
        .filter(|held| kept.contains(&&*held.name))
        .map(|held| held.id)
        .collect();
    data.symbols
        .contents
        .retain_mut(|held| match &mut held.what {
            Held::Dialogue(dialogue) => {
                dialogue.beats = vec![beat.clone()];
                true
            }
            Held::Table(table) => of.contains(&table.of),
            _ => false,
        });
    let authoring = Authoring::restore(&data).map_err(|_| "the sample does not restore")?;
    match compile(&Input::capture(&authoring, |_| None)?) {
        Ok(generated) => {
            let found = generated.files.iter().find(|f| f.path == "src/content.rs");
            Ok(found.ok_or("no content")?.text.clone())
        }
        Err(refused) => Err(refused
            .all()
            .first()
            .ok_or("nothing was said")?
            .to_string()
            .into()),
    }
}

#[test]
fn a_dialogue_is_a_game_on_its_own() -> Outcome {
    let said = Beat::Say {
        speaker: 1,
        text: "Hello.".into(),
        then: Then::End,
    };
    holds(
        &built(said, &[])?,
        &[
            "rpg_godot::install_game",
            "scripts: Box::new(Dialogues),",
            "quests: Vec::new(),",
            "items: Vec::new(),",
        ],
        &[],
    );
    Ok(())
}

#[test]
fn a_build_names_the_table_that_rows_lack() {
    let give = Beat::Do {
        act: Act::GiveItem { key: 0, count: 1 },
        then: Then::End,
    };
    for (kept, lack) in [(&[][..], "table of items"), (&["Item"][..], "table Bag")] {
        let refused = built(give.clone(), kept).map_err(|why| why.to_string());
        assert!(
            matches!(&refused, Err(why) if why.contains(lack)),
            "{refused:?}"
        );
    }
}

/// Source may leave a tag to the code that uses it; a game has no other place to declare it.
#[test]
fn a_game_that_names_a_tag_of_an_absent_table_is_refused() -> Outcome {
    let said = Beat::Say {
        speaker: 1,
        text: "Hello.".into(),
        then: Then::End,
    };
    let kept = ["Quest", "Objective", "Event"];
    let refused = built(said, &kept).map_err(|why| why.to_string());
    assert!(
        matches!(&refused, Err(why) if why.contains("table of tags")),
        "{refused:?}"
    );
    // As source it is written, the tag looked up in the table the code hands in.
    holds(&written(&only(&kept))?, &["table.find(\"Event.Kill"], &[]);
    Ok(())
}

/// A quest names events, levels and rewards by the rows of their tables: a game that lacks
/// one could not load its content.
#[test]
fn a_game_whose_quests_name_an_absent_row_is_refused() {
    let said = Beat::Say {
        speaker: 1,
        text: "Hello.".into(),
        then: Then::End,
    };
    let kept = ["Quest", "Objective", "Event", "Tag"];
    let refused = built(said, &kept).map_err(|why| why.to_string());
    assert!(
        matches!(&refused, Err(why) if why.contains("table of levels")
            || why.contains("table of rewards")),
        "{refused:?}"
    );
}
