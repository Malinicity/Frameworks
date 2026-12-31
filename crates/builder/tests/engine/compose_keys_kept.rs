//! Tracks added to a clip that keeps the others, as a notify or a curve is added to an
//! imported sequence: nothing of the imported movement is sent again.

use super::super::Game;
use super::prepared;
use crate::support::{Made, Outcome};
use builder::{Call, Calls, Clip, ComposeError, Looping, PropertyValue, Refusal, SceneEdit, Track};
use std::fs;
use std::sync::atomic::AtomicBool;

/// A node, `Body`, with one clip, `Walk`, of its movement over one second.
const MOVING: &str = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
"nodes":[{"name":"Body"}],
"animations":[{"name":"Walk","channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}],"samplers":[{"input":0,"output":1}]}],
"accessors":[{"bufferView":0,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
{"bufferView":1,"componentType":5126,"count":2,"type":"VEC3"}],
"bufferViews":[{"buffer":0,"byteLength":8},{"buffer":0,"byteOffset":8,"byteLength":24}],
"buffers":[{"byteLength":32,"uri":"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPwAAAAA="}]}"#;

const PLAYER: &str = "Model/AnimationPlayer";
const BODY: &str = "Model/Body";

fn kept(tracks: Vec<Track>, calls: Vec<Calls>) -> Clip {
    Clip {
        player: PLAYER.into(),
        name: "Walk".into(),
        length: None,
        looping: None,
        tracks,
        calls,
        keep: true,
    }
}

fn moved(property: &str, value: PropertyValue) -> Track {
    Track {
        node: BODY.into(),
        bone: None,
        property: property.into(),
        keys: vec![(0.5, value)],
    }
}

fn called(calls: &[(f64, &str, Vec<PropertyValue>)]) -> Calls {
    Calls {
        node: BODY.into(),
        calls: calls
            .iter()
            .map(|(time, method, arguments)| Call {
                time: *time,
                method: (*method).into(),
                arguments: arguments.clone(),
            })
            .collect(),
    }
}

fn imported(name: &str) -> Made<Game> {
    let game = prepared(name)?;
    fs::write(game.project.join("walk.gltf"), MOVING)?;
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let edits = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Model".into(),
            scene: "res://walk.gltf".into(),
        },
        SceneEdit::MakeLocal {
            node: "Model".into(),
        },
    ];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    game.publish(&proposal)?;
    Ok(game)
}

fn composed(game: &Game, clip: Clip) -> Made<String> {
    let proposal = game.compose("res://stage.tscn", &[SceneEdit::Key(clip)])?;
    game.publish(&proposal)
}

#[test]
fn tracks_added_to_an_imported_clip_keep_its_movement() -> Outcome {
    let game = imported("compose-keys-kept")?;
    let shown = moved("visible", PropertyValue::Bool(false));
    let calls = called(&[
        (0.25, "hide", Vec::new()),
        (0.75, "rotate_y", vec![PropertyValue::Float(1.5)]),
    ]);
    let longer = Clip {
        length: Some(2.0),
        looping: Some(Looping::Linear),
        ..kept(vec![shown], vec![calls])
    };
    let text = composed(&game, longer)?;
    for held in [
        "type = \"position_3d\"",
        "NodePath(\"Body:visible\")",
        "type = \"method\"",
        "&\"hide\"",
        "&\"rotate_y\"",
        "length = 2.0",
        "loop_mode = 1",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    // Neither length nor loop is given: both stay. The same node's calls are replaced.
    let again = kept(Vec::new(), vec![called(&[(1.5, "show", Vec::new())])]);
    let text = composed(&game, again)?;
    for held in [
        "type = \"position_3d\"",
        "NodePath(\"Body:visible\")",
        "&\"show\"",
        "length = 2.0",
        "loop_mode = 1",
    ] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    assert!(!text.contains("&\"hide\""), "{text}");
    assert_eq!(text.matches("type = \"method\"").count(), 1, "{text}");
    // The position of the node is what the imported track moves: the given one takes its place.
    let numbers = PropertyValue::Numbers(vec![1.0, 2.0, 3.0]);
    let text = composed(&game, kept(vec![moved("position", numbers)], Vec::new()))?;
    assert!(!text.contains("position_3d"), "{text}");
    assert!(text.contains("NodePath(\"Body:position\")"), "{text}");
    assert!(text.contains("NodePath(\"Body:visible\")"), "{text}");
    // Without `keep` the whole clip is replaced, as before.
    let fresh = Clip {
        length: Some(1.0),
        keep: false,
        ..kept(
            vec![moved("visible", PropertyValue::Bool(true))],
            Vec::new(),
        )
    };
    let text = composed(&game, fresh)?;
    for gone in ["Body:position", "type = \"method\"", "loop_mode"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    Ok(())
}

#[test]
fn a_node_has_one_call_track_however_its_calls_are_listed() -> Outcome {
    let game = imported("compose-keys-kept-listed")?;
    let listed = |first: (f64, &str), second: (f64, &str)| {
        let held = |(time, method)| called(&[(time, method, Vec::new())]);
        kept(Vec::new(), vec![held(first), held(second)])
    };
    let text = composed(&game, listed((0.25, "hide"), (0.75, "show")))?;
    assert_eq!(text.matches("type = \"method\"").count(), 1, "{text}");
    for held in ["&\"hide\"", "&\"show\""] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    // Two calls of that track at one time, however they are listed.
    let expected = Refusal::BadValue {
        node: BODY.into(),
        property: "show".into(),
    };
    let twice = SceneEdit::Key(listed((0.5, "hide"), (0.5, "show")));
    game.refused("res://stage.tscn", twice, &expected)
}

#[test]
fn a_call_or_a_kept_clip_that_cannot_be_is_refused() -> Outcome {
    let game = imported("compose-keys-kept-refused")?;
    let calls = |held: &[(f64, &str, Vec<PropertyValue>)]| {
        SceneEdit::Key(kept(Vec::new(), vec![called(held)]))
    };
    let expected = Refusal::NoMethod {
        node: BODY.into(),
        method: "strike".into(),
    };
    game.refused(
        "res://stage.tscn",
        calls(&[(0.5, "strike", Vec::new())]),
        &expected,
    )?;
    let expected = Refusal::BadValue {
        node: BODY.into(),
        property: "rotate_y".into(),
    };
    for arguments in [Vec::new(), vec![PropertyValue::Text("left".into())]] {
        let edit = calls(&[(0.5, "rotate_y", arguments)]);
        game.refused("res://stage.tscn", edit, &expected)?;
    }
    // Two calls of one track at one time: the engine would keep only one.
    let expected = Refusal::BadValue {
        node: BODY.into(),
        property: "show".into(),
    };
    let twice = calls(&[(0.5, "hide", Vec::new()), (0.5, "show", Vec::new())]);
    game.refused("res://stage.tscn", twice, &expected)?;
    let absent = SceneEdit::Key(Clip {
        name: "Run".into(),
        ..kept(Vec::new(), Vec::new())
    });
    let done = game.compose("res://stage.tscn", &[absent]);
    assert!(
        matches!(&done, Err(ComposeError::Failed(why)) if why.contains("Run")),
        "{done:?}"
    );
    // A clip that is made anew needs its length.
    let expected = Refusal::BadValue {
        node: PLAYER.into(),
        property: "length".into(),
    };
    let unmeasured = SceneEdit::Key(Clip {
        keep: false,
        ..kept(Vec::new(), Vec::new())
    });
    game.refused("res://stage.tscn", unmeasured, &expected)
}
