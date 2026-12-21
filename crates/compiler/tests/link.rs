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
