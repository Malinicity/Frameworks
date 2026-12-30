//! The options a model is imported with are read, changed and imported with again.

use super::super::Game;
use super::local::MODEL;
use super::prepared;
use crate::support::Outcome;
use builder::{Json, import_record, reimport, with_import_options};
use std::fs;
use std::sync::atomic::AtomicBool;

#[test]
fn a_model_imported_again_with_embedded_textures_extracts_none() -> Outcome {
    let game: Game = prepared("import-options")?;
    let model = game.project.join("model.gltf");
    fs::write(&model, MODEL)?;
    let cancel = AtomicBool::new(false);
    builder::import(&game.engine, &game.project, &cancel)?;
    let asked = "res://model.gltf";
    let held = import_record(&game.project, asked)?.ok_or("not imported")?;
    let name = "gltf/embedded_image_handling";
    // A first import keeps the pictures inside the model: no file appears beside it.
    let found = held.options.iter().find(|option| option.name == name);
    assert_eq!(found.map(|option| option.value.as_str()), Some("3"));
    assert!(held.extracted.is_empty(), "{:?}", held.extracted);
    for (wrong, value) in [
        (name, Json::Number("9".into())),
        (name, Json::Bool(true)),
        ("no/such", Json::Bool(true)),
    ] {
        let changes = [(wrong.to_owned(), value)];
        assert!(with_import_options(&held, &changes).is_err(), "{changes:?}");
    }
    // Extracting stays a choice, and embedding again extracts no more.
    let changes = [(name.to_owned(), Json::Number("1".into()))];
    let after = with_import_options(&held, &changes)?;
    reimport(
        &game.engine,
        &game.project,
        asked,
        (&held.bytes, &after),
        &cancel,
    )?;
    let held = import_record(&game.project, asked)?.ok_or("not imported")?;
    assert_eq!(held.extracted.len(), 1, "{:?}", held.extracted);
    for picture in &held.extracted {
        fs::remove_file(game.project.join(picture.trim_start_matches("res://")))?;
    }
    let changes = [(name.to_owned(), Json::Number("3".into()))];
    let after = with_import_options(&held, &changes)?;
    reimport(
        &game.engine,
        &game.project,
        asked,
        (&held.bytes, &after),
        &cancel,
    )?;
    let held = import_record(&game.project, asked)?.ok_or("not imported")?;
    let found = held.options.iter().find(|option| option.name == name);
    assert_eq!(found.map(|option| option.value.as_str()), Some("3"));
    assert!(held.extracted.is_empty(), "{:?}", held.extracted);
    Ok(())
}
