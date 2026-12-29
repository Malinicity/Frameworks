//! A game whose document says what the cores need links them; one that does
//! not stays as it was.

use compiler::{Input, compile};
use visual::authoring::Authoring;

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[path = "link/limits.rs"]
mod limits;

fn sample() -> Result<Authoring, Box<dyn std::error::Error>> {
    let data =
        visual::document::decode(include_str!("../../../examples/action_sample/smith.fwdoc"))
            .map_err(|_| "the sample document does not decode")?;
    Ok(Authoring::restore(&data).map_err(|_| "the sample document does not restore")?)
}

/// The cores are laid out beside the sources, the manifest names them and the
/// content the document writes is a source of the crate.
#[test]
fn a_document_with_game_rules_links_the_cores() -> Outcome {
    let authoring = sample()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let paths: Vec<&str> = generated
        .cores
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    for wanted in [
        "cores/gas_core/Cargo.toml",
        "cores/rpg_godot/Cargo.toml",
        "cores/inventory_core/src/lib.rs",
        "cores/dialogue_core/Cargo.toml",
    ] {
        assert!(paths.contains(&wanted), "{wanted} is missing");
    }
    let manifest = generated
        .files
        .iter()
        .find(|file| file.path == "Cargo.toml")
        .ok_or("no manifest")?;
    assert!(
        manifest
            .text
            .contains("rpg_godot = { path = \"cores/rpg_godot\" }")
    );
    let content = generated
        .files
        .iter()
        .find(|file| file.path == "src/content.rs")
        .ok_or("no content")?;
    assert!(content.text.contains("pub fn install()"));
    assert!(
        content
            .text
            .contains("rpg_godot::install_game(world, library, content)")
    );
    Ok(())
}

/// What the cores are made of is part of what a generation is.
#[test]
fn the_identity_of_a_game_holds_the_cores() -> Outcome {
    let authoring = sample()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let mut other = generated.clone();
    let before = generated.identity();
    other.cores.pop();
    assert_ne!(before, other.identity());
    Ok(())
}

fn document(id: u128) -> Result<visual::document::DocumentData, Box<dyn std::error::Error>> {
    let mut data =
        visual::document::decode(include_str!("../../../examples/action_sample/smith.fwdoc"))
            .map_err(|_| "the sample document does not decode")?;
    data.id = visual::document::DocumentId::new(id);
    Ok(data)
}

/// A document of one empty graph and nothing else.
fn plain(id: u128) -> Result<Authoring, Box<dyn std::error::Error>> {
    let session = visual::graph::Session::new(256, 256).map_err(|_| "no session")?;
    Authoring::new(
        visual::document::DocumentId::new(id),
        [(Box::from("Main"), session)],
    )
    .map_err(|_| "no document".into())
}

fn restore(data: &visual::document::DocumentData) -> Result<Authoring, Box<dyn std::error::Error>> {
    Authoring::restore(data).map_err(|_| "the document does not restore".into())
}

fn restored(id: u128) -> Result<Authoring, Box<dyn std::error::Error>> {
    restore(&document(id)?)
}

fn linked(documents: &[&Authoring]) -> Result<compiler::Generated, compiler::Refusals> {
    compile(&Input::project(documents.iter().copied())?)
}

fn content_of(generated: &compiler::Generated) -> Option<&str> {
    generated
        .files
        .iter()
        .find(|file| file.path == "src/content.rs")
        .map(|file| file.text.as_str())
}

/// What the game installs does not depend on which document comes first.
#[test]
fn the_content_is_found_in_whichever_document_holds_it() -> Outcome {
    let (full_low, empty_high) = (restored(1)?, plain(2)?);
    let (empty_low, full_high) = (plain(1)?, restored(2)?);
    let before = linked(&[&full_low, &empty_high])?;
    let after = linked(&[&empty_low, &full_high])?;
    let (before, after) = (content_of(&before), content_of(&after));
    assert!(before.is_some_and(|text| text.contains("pub fn install()")));
    assert_eq!(before, after);
    // A document that holds no content installs nothing.
    let alone = linked(&[&plain(1)?])?;
    assert!(content_of(&alone).is_none() && alone.cores.is_empty());
    Ok(())
}

/// Two documents that declare the same tables are refused together, naming each other.
#[test]
fn two_games_in_one_project_are_refused_naming_both() -> Outcome {
    let one = restored(1)?;
    // The second one holds the same content and none of the code, so that only the games collide.
    let mut other = document(2)?;
    let base = plain(2)?.snapshot().map_err(|_| "no snapshot")?;
    (other.graphs, other.next_graph) = (base.graphs, base.next_graph);
    other.symbols.classes.clear();
    other.symbols.functions.clear();
    other.symbols.variables.clear();
    other.symbols.signals.clear();
    let two = restore(&other)?;
    let Err(refused) = linked(&[&one, &two]) else {
        return Err("two games were accepted".into());
    };
    let found = refused.all().first().ok_or("no refusal")?;
    assert!(matches!(
        found.reason,
        compiler::Reason::GameContent(why) if why.contains("declared in two documents")
    ));
    assert_eq!(found.others.len(), 1);
    assert!(found.origin.is_some());
    Ok(())
}

/// What is wrong in a later document is told and not left out, and names that document.
#[test]
fn content_that_cannot_be_built_in_the_second_document_is_refused() -> Outcome {
    let mut wrong = document(2)?;
    let (dialogue, at_beat, act) = wrong
        .symbols
        .contents
        .iter_mut()
        .filter_map(|held| match &mut held.what {
            visual::semantic::Held::Dialogue(dialogue) => Some((held.id, &mut dialogue.beats)),
            _ => None,
        })
        .flat_map(|(id, beats)| (0..).zip(beats).map(move |(at, beat)| (id, at, beat)))
        .find_map(|(id, at, beat)| match beat {
            visual::semantic::Beat::Do { act, .. } => Some((id, at, act)),
            _ => None,
        })
        .ok_or("the sample has no action")?;
    *act = visual::semantic::Act::AddTag(999.into());
    let (first, second) = (plain(1)?, restore(&wrong)?);
    let Err(refused) = linked(&[&first, &second]) else {
        return Err("content that names no tag was accepted".into());
    };
    let found = refused.all().first().ok_or("no refusal")?;
    assert!(matches!(
        found.reason,
        compiler::Reason::BeatContent { why, beat } if why.contains("tag") && beat == at_beat
    ));
    // The dialogue at fault is named, and which of its beats.
    assert!(matches!(
        found.origin,
        Some(compiler::Origin::Declaration { document: 2, symbol }) if symbol == dialogue
    ));
    assert!(found.to_string().contains("beat "), "{found}");
    Ok(())
}

/// Of two dialogues the one at fault is named, wherever each of them stands in the document.
#[test]
fn a_call_that_leads_nowhere_names_its_own_dialogue_and_beat_whatever_the_order() -> Outcome {
    use visual::graph::SymbolId;
    use visual::semantic::{Beat, Content, Dialogue, Held, Then};
    let call = |dialogue| Beat::Call {
        dialogue,
        then: Then::End,
    };
    let held = |id: u32, name: &str, beats| Content {
        id: SymbolId::new(id),
        name: name.into(),
        what: Held::Dialogue(Dialogue { beats }),
    };
    for reversed in [false, true] {
        let mut data = document(2)?;
        // A document keeps its contents by identity: the other order is the other identities.
        let first = data.next_symbol;
        data.next_symbol += 2;
        let (sound, broken) = if reversed {
            (first + 1, first)
        } else {
            (first, first + 1)
        };
        let mut added = vec![
            held(sound, "Sound", vec![call(Some(SymbolId::new(broken)))]),
            held(
                broken,
                "Broken",
                vec![call(Some(SymbolId::new(sound))), call(None)],
            ),
        ];
        if reversed {
            added.reverse();
        }
        data.symbols.contents.extend(added);
        let Err(refused) = linked(&[&restore(&data)?]) else {
            return Err("a call that names no dialogue was accepted".into());
        };
        let found = refused.all().first().ok_or("no refusal")?;
        assert!(found.to_string().starts_with("FC0033"), "{found}");
        assert!(matches!(
            found.reason,
            compiler::Reason::BeatContent { beat: 1, .. }
        ));
        assert!(matches!(
            found.origin,
            Some(compiler::Origin::Declaration { document: 2, symbol })
                if symbol == SymbolId::new(broken)
        ));
    }
    Ok(())
}

/// Text a player reads is only text: it changes neither the cores nor what installs them.
#[test]
fn a_line_that_looks_like_code_changes_nothing_of_the_game() -> Outcome {
    let plain_line = linked(&[&restored(1)?])?;
    let mut data = document(1)?;
    for held in &mut data.symbols.contents {
        if let visual::semantic::Held::Dialogue(dialogue) = &mut held.what {
            for beat in &mut dialogue.beats {
                if let visual::semantic::Beat::Say { text, .. } = beat {
                    *text = "pub fn content( pub fn tags( pub fn declare(".into();
                }
            }
        }
    }
    let code_line = linked(&[&restore(&data)?])?;
    let cores = |generated: &compiler::Generated| -> Vec<String> {
        let paths = generated.cores.iter().map(|file| file.path.clone());
        paths.collect()
    };
    assert_eq!(cores(&plain_line), cores(&code_line));
    for generated in [&plain_line, &code_line] {
        let text = content_of(generated).ok_or("no content")?;
        for once in [
            "\npub fn install() {",
            "rpg_godot::install_game(world, library, content)",
            "\npub fn forget() {",
            "rpg_godot::forget_game();",
        ] {
            assert_eq!(text.matches(once).count(), 1, "{once}");
        }
    }
    Ok(())
}

/// Only the rules of a game: its world is built and installed, with no content to go with it.
#[test]
fn rules_without_content_install_the_world_alone() -> Outcome {
    let mut data = document(1)?;
    let gas = ["Attribute", "Tag", "Effect", "Change", "Ability"];
    let kept: Vec<_> = data
        .symbols
        .structures
        .iter()
        .filter(|held| gas.contains(&&*held.name))
        .map(|held| held.id)
        .collect();
    data.symbols.contents.retain(|held| {
        matches!(&held.what, visual::semantic::Held::Table(table) if kept.contains(&table.of))
    });
    let authoring = restore(&data)?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let text = content_of(&generated).ok_or("no content")?;
    assert!(text.contains("gas_godot::install(world, library)"));
    assert!(!text.contains("rpg_godot::install_game"));
    assert!(!text.contains("pub fn content("));
    assert!(text.contains("pub fn forget()"));
    Ok(())
}

/// Tables of kits and rewards without rows leave nothing to change, so what is
/// written declares nothing as changeable.
#[test]
fn empty_kits_and_rewards_are_written_without_mutation() -> Outcome {
    let mut data = document(1)?;
    let emptied: Vec<_> = data
        .symbols
        .structures
        .iter()
        .filter(|held| ["Kit", "Reward"].contains(&&*held.name))
        .map(|held| held.id)
        .collect();
    // With no rewards left, the quests pay none: one that names a reward needs its row.
    let quest = data.symbols.structures.iter();
    let quest = quest
        .filter(|held| &*held.name == "Quest")
        .find_map(|held| {
            let mut fields = held.fields.iter();
            let reward = fields.find(|field| &*field.name == "Reward")?;
            Some((held.id, reward.id))
        })
        .ok_or("no quests")?;
    for held in &mut data.symbols.contents {
        let visual::semantic::Held::Table(table) = &mut held.what else {
            continue;
        };
        if emptied.contains(&table.of) {
            table.rows.clear();
        }
        if table.of != quest.0 {
            continue;
        }
        for row in &mut table.rows {
            if let visual::graph::Literal::Record { fields, .. } = &mut row.value {
                let mut taken = fields.to_vec();
                for (id, value) in &mut taken {
                    if *id == quest.1 {
                        *value = visual::graph::Literal::Text("".into());
                    }
                }
                *fields = taken.into();
            }
        }
    }
    let authoring = restore(&data)?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let text = content_of(&generated).ok_or("no content")?;
    assert!(text.contains("    let kits = "));
    assert!(text.contains("    let rewards = "));
    Ok(())
}

/// Rows that declare something of the game are never left out of it in silence: without
/// the tables they stand on, the build refuses them.
#[test]
fn a_table_that_nothing_takes_in_is_refused() -> Outcome {
    for name in [
        "Ability",
        "Change",
        "Objective",
        "Bag",
        "Kit",
        "Reward",
        "Event",
        "Level",
    ] {
        let mut data = document(1)?;
        let of = data
            .symbols
            .structures
            .iter()
            .find(|held| &*held.name == name)
            .map(|held| held.id);
        data.symbols.contents.retain(|held| {
            matches!(&held.what, visual::semantic::Held::Table(table) if Some(table.of) == of)
        });
        assert_eq!(data.symbols.contents.len(), 1, "the sample has {name} rows");
        let authoring = restore(&data)?;
        let refused = compile(&Input::capture(&authoring, |_| None)?);
        assert!(
            refused.is_err_and(|why| matches!(
                why.all().first().map(|found| &found.reason),
                Some(compiler::Reason::GameContent(_))
            )),
            "{name} was dropped"
        );
    }
    Ok(())
}

/// A line of dialogue that spells out a function of the content is only a line: what a game
/// installs comes from what the document holds, never from its text.
#[test]
fn a_line_that_looks_like_code_changes_nothing_of_what_is_installed() -> Outcome {
    let installed = |line: &str| -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let mut data = document(1)?;
        data.symbols.contents.retain_mut(|held| {
            let visual::semantic::Held::Dialogue(dialogue) = &mut held.what else {
                return false;
            };
            dialogue.beats = vec![visual::semantic::Beat::Say {
                speaker: 1,
                text: line.into(),
                then: visual::semantic::Then::End,
            }];
            true
        });
        let authoring = restore(&data)?;
        let generated = compile(&Input::capture(&authoring, |_| None)?)?;
        let paths = generated.cores.iter().map(|file| file.path.clone());
        Ok(paths.collect())
    };
    let spelled = installed("pub fn content( pub fn tags( pub fn declare(")?;
    assert_eq!(spelled, installed("Good morning.")?);
    Ok(())
}
