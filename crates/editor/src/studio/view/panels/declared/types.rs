//! The types an author can choose for a variable, port or field, by name.

use visual::graph::{DataType, Element, Key};
use visual::semantic::Symbols;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TypeOption {
    pub ty: DataType,
    label: String,
}

impl std::fmt::Display for TypeOption {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label)
    }
}

pub(super) fn option(symbols: &Symbols, ty: DataType) -> TypeOption {
    TypeOption {
        ty,
        label: symbols.type_name(ty),
    }
}

/// Single values first, then lists, sets and maps of them.
pub(super) fn options(symbols: &Symbols) -> Vec<TypeOption> {
    let structures = symbols.structures.iter().map(|s| DataType::Struct(s.id));
    let enumerations = symbols.enumerations.iter().map(|e| DataType::Enum(e.id));
    let classes = symbols.classes.iter().map(|c| DataType::Object(c.id));
    let imports = symbols.imports.iter().map(|i| DataType::Object(i.id));
    let single: Vec<DataType> = DataType::PRIMITIVE
        .into_iter()
        .chain(structures)
        .chain(enumerations)
        .chain(classes)
        .chain(imports)
        .collect();
    let mut all = single.clone();
    let elements = single.iter().filter_map(|ty| Element::of(*ty));
    all.extend(elements.clone().map(DataType::List));
    let keys = single.iter().filter_map(|ty| Key::of(*ty));
    all.extend(keys.map(DataType::Set));
    for key in [Key::Text, Key::Integer] {
        all.extend(elements.clone().map(|of| DataType::Map(key, of)));
    }
    all.into_iter().map(|ty| option(symbols, ty)).collect()
}

/// An example of what is typed into the value field of `ty`.
pub(super) const fn hint(ty: DataType) -> &'static str {
    match ty {
        DataType::Float => "0.0",
        DataType::Integer => "0",
        DataType::Boolean => "true or false",
        DataType::Text => "Text",
        DataType::Struct(_) => "{ field: value }",
        DataType::Enum(_) => "Case name, or empty",
        DataType::Object(_) => "null, or empty",
        DataType::List(_) | DataType::Set(_) => "[a, b, c]",
        DataType::Map(..) => "[key: value]",
    }
}
