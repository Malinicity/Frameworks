use super::read;
use builder::{PropertyValue, SceneEdit, parse_json};

#[test]
fn a_bus_and_a_list_of_resources_are_read_as_values() -> Result<(), Box<dyn std::error::Error>> {
    let asked = [
        r#"{"op":"set_property","node":"Step","property":"bus",
                "value":{"type":"bus","value":"Music"}}"#,
        r#"{"op":"set_property","node":"Hero","property":"burst:sounds",
                "value":{"type":"resources","value":["res://cut.ogg","res://chop.ogg"]}}"#,
    ];
    let asked = asked.iter().filter_map(|held| parse_json(held)).collect();
    let edits = read(asked).map_err(|_| "refused")?;
    let values: Vec<_> = edits
        .iter()
        .filter_map(|held| match held {
            SceneEdit::Set { value, .. } => Some(value),
            _ => None,
        })
        .collect();
    let sounds = vec!["res://cut.ogg".into(), "res://chop.ogg".into()];
    let wanted = [
        &PropertyValue::Bus("Music".into()),
        &PropertyValue::Resources(sounds),
    ];
    assert_eq!(values, wanted);
    let asked = r#"{"op":"set_property","node":"Hero","property":"burst:sounds",
            "value":{"type":"resources","value":[1]}}"#;
    let asked = parse_json(asked).ok_or("not JSON")?;
    assert!(read(vec![asked]).is_err());
    Ok(())
}

#[test]
fn a_clip_of_keys_is_read_as_one_edit() -> Result<(), Box<dyn std::error::Error>> {
    let asked = r#"{"op":"key_animation","node":"AnimationPlayer","clip":"death","length":1.2,
            "loop":"none","tracks":[{"node":"Model","property":"rotation","keys":
            [[0,{"type":"numbers","value":[0,0,0]}],[1.2,{"type":"numbers","value":[1.57,0,0]}]]},
            {"node":"Skeleton","bone":"Hips","property":"position","keys":
            [[0,{"type":"numbers","value":[0,1,0]}]]}]}"#;
    let asked = parse_json(asked).ok_or("not JSON")?;
    let edits = read(vec![asked]).map_err(|_| "refused")?;
    let [SceneEdit::Key(clip)] = edits.as_slice() else {
        return Err("not a clip".into());
    };
    assert_eq!(
        (clip.player.as_str(), clip.name.as_str()),
        ("AnimationPlayer", "death")
    );
    let bones: Vec<_> = clip
        .tracks
        .iter()
        .map(|held| held.bone.as_deref())
        .collect();
    assert_eq!(bones, [None, Some("Hips")]);
    assert_eq!(clip.tracks.first().map(|held| held.keys.len()), Some(2));
    assert_eq!((clip.keep, clip.length), (false, Some(1.2)));
    Ok(())
}

#[test]
fn calls_added_to_a_kept_clip_are_read() -> Result<(), Box<dyn std::error::Error>> {
    let asked = r#"{"op":"key_animation","node":"AnimationPlayer","clip":"attack","keep":true,
            "tracks":[{"node":"Hitbox","calls":[[0.4,"strike",[{"type":"int","value":1}]],
            [0.6,"rest"]]}]}"#;
    let asked = parse_json(asked).ok_or("not JSON")?;
    let edits = read(vec![asked]).map_err(|_| "refused")?;
    let [SceneEdit::Key(clip)] = edits.as_slice() else {
        return Err("not a clip".into());
    };
    assert_eq!(
        (clip.keep, clip.length, clip.looping, clip.tracks.len()),
        (true, None, None, 0)
    );
    let calls = clip.calls.first().ok_or("no calls")?;
    assert_eq!(calls.node, "Hitbox");
    let held: Vec<_> = calls
        .calls
        .iter()
        .map(|call| (call.time, call.method.as_str(), call.arguments.len()))
        .collect();
    assert_eq!(held, [(0.4, "strike", 1), (0.6, "rest", 0)]);
    // A new clip is not made without its length.
    let asked = r#"{"op":"key_animation","node":"A","clip":"attack","tracks":[]}"#;
    let asked = parse_json(asked).ok_or("not JSON")?;
    assert!(read(vec![asked]).is_err());
    Ok(())
}
