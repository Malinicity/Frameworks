//! The surface a built library must register with the engine.

use compiler::{BoundaryType, Export};
use std::collections::BTreeSet;
use std::io;
use visual::graph::Builtin;

mod load;

pub(crate) use load::verify;

/// The engine's number for the type of a value.
/// The number the engine gives each of its value types.
fn value(of: Builtin) -> &'static str {
    match of {
        Builtin::Vector2 => "5",
        Builtin::Vector2i => "6",
        Builtin::Rect2 => "7",
        Builtin::Rect2i => "8",
        Builtin::Vector3 => "9",
        Builtin::Vector3i => "10",
        Builtin::Transform2D => "11",
        Builtin::Vector4 => "12",
        Builtin::Vector4i => "13",
        Builtin::Plane => "14",
        Builtin::Quaternion => "15",
        Builtin::Aabb => "16",
        Builtin::Basis => "17",
        Builtin::Transform3D => "18",
        Builtin::Projection => "19",
        Builtin::Color => "20",
        Builtin::StringName => "21",
        Builtin::NodePath => "22",
        Builtin::Rid => "23",
        Builtin::Callable => "25",
    }
}

fn variant(ty: BoundaryType) -> &'static str {
    match ty {
        BoundaryType::Unit => "0",
        BoundaryType::Bool => "1",
        BoundaryType::Int => "2",
        BoundaryType::Float => "3",
        BoundaryType::Text => "4",
        BoundaryType::Object => "24",
        BoundaryType::Dictionary => "27",
        BoundaryType::Array => "28",
        BoundaryType::Value(of) => value(of),
    }
}

fn types(held: &[BoundaryType]) -> String {
    let numbers: Vec<&str> = held.iter().map(|ty| variant(*ty)).collect();
    numbers.join(",")
}

fn row(export: &Export) -> [String; 6] {
    match export {
        Export::Class { name, parent } => [
            "C".into(),
            name.clone(),
            parent.clone(),
            String::new(),
            String::new(),
            String::new(),
        ],
        Export::Method {
            class,
            name,
            args,
            result,
            is_static,
        } => [
            "M".into(),
            class.clone(),
            name.clone(),
            types(args),
            variant(*result).into(),
            String::from(if *is_static { "1" } else { "0" }),
        ],
        Export::Property {
            class,
            name,
            ty,
            hint,
            default,
        } => [
            "P".into(),
            class.clone(),
            name.clone(),
            variant(*ty).into(),
            hint.as_ref().map_or_else(String::new, |(number, text)| {
                [&number.to_string(), ":", text].concat()
            }),
            default.clone(),
        ],
        Export::Signal { class, name, args } => [
            "S".into(),
            class.clone(),
            name.clone(),
            types(args),
            String::new(),
            String::new(),
        ],
    }
}

/// The contract as the rows the engine checks, one per line. A name that could
/// break a row, or a repeated entry, is refused: names are data here and are
/// never turned into code.
pub(crate) fn rows(api: &[Export]) -> io::Result<String> {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for export in api {
        let fields = row(export);
        if fields
            .iter()
            .any(|field| field.contains(['\t', '\r', '\n']))
        {
            return Err(io::Error::other("a name that cannot be checked"));
        }
        let [kind, class, name, ..] = &fields;
        if !seen.insert([kind.as_str(), "\t", class, "\t", name].concat()) {
            return Err(io::Error::other("an entry registered twice"));
        }
        out.push_str(&fields.join("\t"));
        out.push('\n');
    }
    Ok(out)
}
