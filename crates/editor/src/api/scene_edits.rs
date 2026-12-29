//! The edits of a scene as a request writes them.

use super::contract::Refusal;
use super::params::{Params, wrong};
use builder::{Json, PropertyValue, SceneEdit};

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
        "texts" => {
            let held = params.list("value")?;
            let held = held.iter().map(|held| held.text().map(str::to_owned));
            let held = held.collect::<Option<_>>();
            PropertyValue::Texts(held.ok_or_else(|| wrong("value", "a list of texts"))?)
        }
        "resource" => PropertyValue::Resource(params.text("value")?),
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
            let kinds =
                "bool, int, float, text, texts, numbers, resource, new, node, nodes or nothing";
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
        "reset_property" => SceneEdit::Reset {
            node: params.text("node")?,
            property: params.text("property")?,
        },
        "make_unique" => SceneEdit::MakeUnique {
            node: params.text("node")?,
            property: params.text("property")?,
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
