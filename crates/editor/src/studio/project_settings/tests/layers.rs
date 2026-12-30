//! The Layer Names of Project Settings: what is saved of them.

use super::{Outcome, SETTINGS, form, held, opened, say, send};
use crate::studio::files::{Action, FileCommand};
use crate::studio::project_settings::Msg;
use crate::studio::project_settings::layers::Msg as Layers;
use builder::LayerKind;

#[test]
fn a_layer_is_named_saved_and_shown_again() -> Outcome {
    let (mut studio, dir) = opened("layers", SETTINGS)?;
    assert_eq!(form(&studio)?.layers().name(1), "");
    say(&mut studio, Msg::Layers(Layers::Name(1, "world".into())));
    say(&mut studio, Msg::Layers(Layers::Kind(LayerKind::Render2d)));
    assert_eq!(form(&studio)?.layers().name(1), "");
    say(&mut studio, Msg::Layers(Layers::Name(3, "glow".into())));
    send(&mut studio, Action::Submit);
    let written = held(&dir)?;
    assert!(
        written.contains("3d_physics/layer_1=\"world\""),
        "{written}"
    );
    assert!(written.contains("2d_render/layer_3=\"glow\""), "{written}");
    assert!(written.starts_with(SETTINGS), "{written}");
    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    assert_eq!(form(&studio)?.layers().name(1), "world");
    say(&mut studio, Msg::Layers(Layers::Name(1, String::new())));
    send(&mut studio, Action::Submit);
    assert!(!held(&dir)?.contains("3d_physics/layer_1"));
    Ok(())
}
