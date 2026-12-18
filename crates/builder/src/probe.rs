//! The surface a built library must register with the engine.

use compiler::{BoundaryType, Export};
use std::collections::BTreeSet;
use std::io;

mod load;

pub(crate) use load::verify;

/// The engine's number for the type of a value.
fn variant(ty: BoundaryType) -> &'static str {
    match ty {
        BoundaryType::Unit => "0",
        BoundaryType::Bool => "1",
        BoundaryType::Int => "2",
        BoundaryType::Float => "3",
        BoundaryType::Text => "4",
        BoundaryType::Object => "24",
        BoundaryType::Array => "28",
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
