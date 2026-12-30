use super::Form;
use builder::Json;
use std::fs;

const RECORD: &str = "[remap]\n\nimporter=\"scene\"\n\n[deps]\n\n[params]\n\nanimation/fps=30\ngltf/embedded_image_handling=1\n";

#[test]
fn the_dialog_offers_the_files_and_sends_only_what_changed() -> Result<(), String> {
    let folder = std::env::temp_dir().join("frameworks-import-options-dialog");
    let said = |error: std::io::Error| error.to_string();
    fs::create_dir_all(folder.join("art")).map_err(said)?;
    fs::write(folder.join("art/hero.glb"), "model").map_err(said)?;
    fs::write(folder.join("art/hero.glb.import"), RECORD).map_err(said)?;
    let mut form = Form::opened(&folder)?;
    assert_eq!(form.files, ["res://art/hero.glb"]);
    form.pick("res://art/hero.glb".to_owned());
    assert_eq!(form.values, ["30", "1"]);
    assert_eq!(form.changes()?, []);
    if let Some(held) = form.values.get_mut(1) {
        *held = "3".to_owned();
    }
    let option = "gltf/embedded_image_handling".to_owned();
    assert_eq!(form.changes()?, [(option, Json::Number("3".into()))]);
    if let Some(held) = form.values.get_mut(1) {
        *held = "embed".to_owned();
    }
    assert!(form.changes().is_err());
    fs::remove_dir_all(&folder).map_err(said)
}
