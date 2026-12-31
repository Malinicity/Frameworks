//! The edits of a scene as a request writes them.

use super::contract::Refusal;
use super::params::{Params, wrong};
use builder::{Call, Calls, Clip, Json, Looping, PropertyValue, SceneEdit, Track};

pub(super) fn decimal(name: &str, held: &Json) -> Result<f64, Refusal> {
    let read = match held {
        Json::Number(held) => held.parse::<f64>().ok(),
        _ => None,
    };
    read.filter(|held| held.is_finite())
        .ok_or_else(|| wrong(name, "a number"))
}

/// Exactly `N` numbers, when the parameter is given.
fn vector<const N: usize>(params: &mut Params, name: &str) -> Result<Option<[f64; N]>, Refusal> {
    let Some(held) = params.take(name) else {
        return Ok(None);
    };
    let expected = || wrong(name, &["a list of ", &N.to_string(), " numbers"].concat());
    let Json::List(held) = held else {
        return Err(expected());
    };
    let held: Vec<f64> = held
        .iter()
        .map(|held| decimal(name, held))
        .collect::<Result<_, _>>()?;
    held.try_into().map(Some).map_err(|_| expected())
}

fn angle(params: &mut Params, name: &str) -> Result<Option<f64>, Refusal> {
    let held = params.take(name);
    held.map(|held| decimal(name, &held)).transpose()
}

/// `{type, value}`, the type being one of those `inspect_scene` answers.
fn value(held: Json) -> Result<PropertyValue, Refusal> {
    let mut params = Params::within("value", held)?;
    let made = match params.text("type")?.as_str() {
        "bool" => {
            let held = params.flag("value")?;
            PropertyValue::Bool(held.ok_or_else(|| wrong("value", "true or false"))?)
        }
        "int" => {
            let held = params.given("value")?.whole();
            PropertyValue::Int(held.ok_or_else(|| wrong("value", "a whole number"))?)
        }
        "float" => {
            let held = params.given("value")?;
            PropertyValue::Float(decimal("value", &held)?)
        }
        "text" => PropertyValue::Text(params.text("value")?),
        "bus" => PropertyValue::Bus(params.text("value")?),
        "texts" => {
            let held = params.list("value")?;
            let held = held.iter().map(|held| held.text().map(str::to_owned));
            let held = held.collect::<Option<_>>();
            PropertyValue::Texts(held.ok_or_else(|| wrong("value", "a list of texts"))?)
        }
        "resource" => PropertyValue::Resource(params.text("value")?),
        "resources" => {
            let held = params.list("value")?;
            let held = held.iter().map(|held| held.text().map(str::to_owned));
            let held = held.collect::<Option<_>>();
            PropertyValue::Resources(held.ok_or_else(|| wrong("value", "a list of res:// paths"))?)
        }
        "new" => PropertyValue::New(params.text("value")?),
        "node" => PropertyValue::Node(params.text("value")?),
        "nodes" => {
            let held = params.list("value")?;
            let held = held.iter().map(|held| held.text().map(str::to_owned));
            let held = held.collect::<Option<_>>();
            PropertyValue::Nodes(held.ok_or_else(|| wrong("value", "a list of node places"))?)
        }
        "numbers" => {
            let held = params.list("value")?;
            let held = held.iter().map(|held| decimal("value", held));
            PropertyValue::Numbers(held.collect::<Result<_, _>>()?)
        }
        "nothing" => PropertyValue::Nothing,
        _ => {
            let kinds = "bool, int, float, text, bus, texts, numbers, resource, resources, new, \
                         node, nodes or nothing";
            return Err(wrong("type", kinds));
        }
    };
    params.end()?;
    Ok(made)
}

/// Each `[x, y, source, atlas_x, atlas_y]`, with the alternative or without it.
fn cells(held: Vec<Json>) -> Result<Vec<[i32; 6]>, Refusal> {
    let shape = "a list of [x, y, source, atlas_x, atlas_y] or with the alternative after them";
    let bad = || wrong("cells", shape);
    let one = |held: &Json| {
        let numbers = held.list().iter();
        let numbers = numbers.map(|held| held.whole().and_then(|held| i32::try_from(held).ok()));
        let mut numbers = numbers.collect::<Option<Vec<i32>>>().ok_or_else(bad)?;
        if numbers.len() == 5 {
            numbers.push(0);
        }
        <[i32; 6]>::try_from(numbers).map_err(|_| bad())
    };
    held.iter().map(one).collect()
}

/// The `[x, y]` points of the outline of a 2D region, when one is given.
fn outline(params: &mut Params) -> Result<Option<Vec<[f64; 2]>>, Refusal> {
    let shape = "a list of at least three [x, y] points";
    let bad = || wrong("outline", shape);
    let held = match params.take("outline") {
        None => return Ok(None),
        Some(Json::List(held)) if held.len() >= 3 => held,
        Some(_) => return Err(bad()),
    };
    let point = |held: &Json| match held.list() {
        [x, y] => Ok([decimal("outline", x)?, decimal("outline", y)?]),
        _ => Err(bad()),
    };
    held.iter().map(point).collect::<Result<_, _>>().map(Some)
}

/// The clip of a `key_animation`, on the player `node`.
fn clip(params: &mut Params) -> Result<Clip, Refusal> {
    let player = params.text("node")?;
    let name = params.text("clip")?;
    let keep = params.flag("keep")?.is_some_and(|held| held);
    // A clip that is kept holds its length; a new one needs it said.
    let length = match params.take("length") {
        Some(held) => Some(decimal("length", &held)?),
        None if keep => None,
        None => Some(decimal("length", &params.given("length")?)?),
    };
    let looping = match params.take("loop") {
        None => None,
        Some(held) => Some(match held.text() {
            Some("none") => Looping::Once,
            Some("linear") => Looping::Linear,
            Some("pingpong") => Looping::PingPong,
            _ => return Err(wrong("loop", "none, linear or pingpong")),
        }),
    };
    let mut clip = Clip {
        player,
        name,
        length,
        looping,
        tracks: Vec::new(),
        calls: Vec::new(),
        keep,
    };
    for held in params.list("tracks")? {
        track(held, &mut clip)?;
    }
    Ok(clip)
}

/// `{node, bone?, property, keys}`, each key `[time, {type, value}]`, or `{node, calls}`, each
/// call `[time, method, [{type, value}]]`.
fn track(held: Json, clip: &mut Clip) -> Result<(), Refusal> {
    let mut params = Params::within("tracks", held)?;
    let node = params.text("node")?;
    if let Some(held) = params.take("calls") {
        params.end()?;
        let Json::List(held) = held else {
            return Err(wrong("calls", "a list of [time, method, [{type, value}]]"));
        };
        let calls = held.into_iter().map(call).collect::<Result<_, _>>()?;
        clip.calls.push(Calls { node, calls });
        return Ok(());
    }
    let bone = match params.take("bone") {
        None => None,
        Some(Json::Text(held)) => Some(held),
        Some(_) => return Err(wrong("bone", "the name of a bone")),
    };
    let property = params.text("property")?;
    let keys = params.list("keys")?.into_iter().map(key);
    let keys = keys.collect::<Result<_, _>>()?;
    params.end()?;
    clip.tracks.push(Track {
        node,
        bone,
        property,
        keys,
    });
    Ok(())
}

/// The arguments of a call that takes none may be left out.
fn call(held: Json) -> Result<Call, Refusal> {
    let shape = || wrong("calls", "a list of [time, method, [{type, value}]]");
    let Json::List(mut held) = held else {
        return Err(shape());
    };
    if held.len() == 2 {
        held.push(Json::List(Vec::new()));
    }
    let [time, method, arguments] = <[Json; 3]>::try_from(held).map_err(|_| shape())?;
    let (Json::Text(method), Json::List(arguments)) = (method, arguments) else {
        return Err(shape());
    };
    Ok(Call {
        time: decimal("calls", &time)?,
        method,
        arguments: arguments.into_iter().map(value).collect::<Result<_, _>>()?,
    })
}

fn key(held: Json) -> Result<(f64, PropertyValue), Refusal> {
    let shape = || wrong("keys", "a list of [time, {type, value}]");
    let Json::List(held) = held else {
        return Err(shape());
    };
    let [time, held] = <[Json; 2]>::try_from(held).map_err(|_| shape())?;
    Ok((decimal("keys", &time)?, value(held)?))
}

fn edit(held: Json) -> Result<SceneEdit, Refusal> {
    let mut params = Params::within("edits", held)?;
    let made = match params.text("op")?.as_str() {
        "add_node" => SceneEdit::Add {
            parent: params.text("parent")?,
            name: params.text("name")?,
            class: params.text("class")?,
        },
        "instance_scene" => SceneEdit::Instance {
            parent: params.text("parent")?,
            name: params.text("name")?,
            scene: params.text("scene")?,
        },
        "remove_node" => SceneEdit::Remove {
            node: params.text("node")?,
        },
        "rename_node" => SceneEdit::Rename {
            node: params.text("node")?,
            name: params.text("name")?,
        },
        "change_class" => SceneEdit::ChangeClass {
            node: params.text("node")?,
            class: params.text("class")?,
        },
        "reparent_node" => SceneEdit::Reparent {
            node: params.text("node")?,
            parent: params.text("parent")?,
        },
        "reorder_node" => SceneEdit::Reorder {
            node: params.text("node")?,
            index: params.number("index")?,
        },
        "transform_2d" => SceneEdit::Transform2D {
            node: params.text("node")?,
            position: vector(&mut params, "position")?,
            rotation: angle(&mut params, "rotation")?,
            scale: vector(&mut params, "scale")?,
            skew: angle(&mut params, "skew")?,
        },
        "transform_3d" => SceneEdit::Transform3D {
            node: params.text("node")?,
            position: vector(&mut params, "position")?,
            rotation: vector(&mut params, "rotation")?,
            scale: vector(&mut params, "scale")?,
        },
        "set_property" => SceneEdit::Set {
            node: params.text("node")?,
            property: params.text("property")?,
            value: value(params.given("value")?)?,
        },
        "set_cells" => SceneEdit::Cells {
            node: params.text("node")?,
            cells: cells(params.list("cells")?)?,
        },
        "bake_navigation" => SceneEdit::BakeNavigation {
            node: params.text("node")?,
            outline: outline(&mut params)?,
        },
        "reset_property" => SceneEdit::Reset {
            node: params.text("node")?,
            property: params.text("property")?,
        },
        "make_unique" => SceneEdit::MakeUnique {
            node: params.text("node")?,
            property: params.text("property")?,
        },
        "key_animation" => SceneEdit::Key(clip(&mut params)?),
        "make_local" => SceneEdit::MakeLocal {
            node: params.text("node")?,
        },
        "clear_inheritance" => SceneEdit::ClearInheritance,
        "copy_animations" => SceneEdit::CopyAnimations {
            from: params.text("from")?,
            node: params.text("node")?,
        },
        "rename_animation" => SceneEdit::RenameAnimation {
            node: params.text("node")?,
            animation: params.text("animation")?,
            name: params.text("name")?,
        },
        "copy_property" => SceneEdit::CopyProperty {
            from: params.text("from")?,
            node: params.text("node")?,
            property: params.text("property")?,
        },
        _ => return Err(wrong("op", "an edit of a scene")),
    };
    params.end()?;
    Ok(made)
}

/// At least one edit, made in the order they are written.
pub(super) fn read(held: Vec<Json>) -> Result<Vec<SceneEdit>, Refusal> {
    if held.is_empty() {
        return Err(wrong("edits", "a list of at least one edit"));
    }
    held.into_iter().map(edit).collect()
}

#[cfg(test)]
mod tests {
    use super::read;
    use builder::{PropertyValue, SceneEdit, parse_json};

    #[test]
    fn a_bus_and_a_list_of_resources_are_read_as_values() -> Result<(), Box<dyn std::error::Error>>
    {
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
}
