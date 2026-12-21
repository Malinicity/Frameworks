//! A game whose document says what the cores need links them; one that does
//! not stays as it was.

use compiler::{Input, compile};
use visual::authoring::Authoring;

type Outcome = Result<(), Box<dyn std::error::Error>>;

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

/// Two documents that each install a game are refused together, naming each other.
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
        compiler::Reason::GameContent(why) if why.contains("Only one")
    ));
    assert_eq!(found.others.len(), 1);
    assert!(found.origin.is_some());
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

/// A line of dialogue that spells out a function of the content does not make a game of it.
#[test]
fn a_line_that_looks_like_code_does_not_pass_for_content() -> Outcome {
    let mut data = document(1)?;
    data.symbols
        .contents
        .retain(|held| matches!(&held.what, visual::semantic::Held::Dialogue(_)));
    for held in &mut data.symbols.contents {
        if let visual::semantic::Held::Dialogue(dialogue) = &mut held.what {
            for beat in &mut dialogue.beats {
                if let visual::semantic::Beat::Say { text, .. } = beat {
                    *text = "pub fn content( pub fn tags( pub fn declare(".into();
                }
            }
        }
    }
    let authoring = restore(&data)?;
    // Dialogues alone are source, not a game: the build refuses, it does not guess from text.
    let refused = compile(&Input::capture(&authoring, |_| None)?);
    assert!(refused.is_err_and(|why| matches!(
        why.all().first().map(|found| &found.reason),
        Some(compiler::Reason::GameContent(_))
    )));
    Ok(())
}
