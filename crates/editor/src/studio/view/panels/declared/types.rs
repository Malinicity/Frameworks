//! The types an author can choose for a variable, port or field, by name.

use visual::graph::{Builtin, DataType, Element, Form, Key, Literal};
use visual::semantic::{Native, Symbols, carried};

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

/// Single values first, then lists, sets and maps of them. Collections of
/// collections follow: the ones the document uses, the selected type, and one
/// more list or map around the selected collection while that still fits.
pub(super) fn options(symbols: &Symbols, current: DataType) -> Vec<TypeOption> {
    let structures = symbols.structures.iter().map(|s| DataType::Struct(s.id));
    let enumerations = symbols.enumerations.iter().map(|e| DataType::Enum(e.id));
    let classes = symbols.classes.iter().map(|c| DataType::Object(c.id));
    let imports = symbols.imports.iter().map(|i| DataType::Object(i.id));
    let natives = symbols.natives.iter().filter(|held| !held.is_scripting());
    let natives = natives.filter_map(Native::instance);
    let natives = natives.filter(|ty| matches!(ty, DataType::Object(_)));
    let single: Vec<DataType> = DataType::PRIMITIVE
        .into_iter()
        .chain(Builtin::ALL.map(DataType::Builtin))
        .chain(structures)
        .chain(enumerations)
        .chain(classes)
        .chain(imports)
        .chain(natives)
        .collect();
    let mut all = single.clone();
    let objects = single.iter().filter_map(|ty| match ty {
        DataType::Object(id) => Some(*id),
        _ => None,
    });
    all.extend(objects.clone().map(DataType::Weak));
    all.extend(objects.map(DataType::Stored));
    let elements = single.iter().filter_map(|ty| Element::of(*ty));
    all.extend(elements.clone().map(DataType::List));
    let keys = single.iter().filter_map(|ty| Key::of(*ty));
    all.extend(keys.map(DataType::Set));
    for key in [Key::Text, Key::Integer] {
        all.extend(elements.clone().map(|of| DataType::Map(key, of)));
    }
    let collection = Element::of(current).filter(|of| matches!(of, Element::Nested(_)));
    let around = collection.into_iter().flat_map(|of| {
        [
            DataType::List(of),
            DataType::Map(Key::Text, of),
            DataType::Map(Key::Integer, of),
        ]
    });
    // A map can be keyed by whatever a set holds. The keys beyond text and
    // integer are offered for the selected map, so that the list does not grow
    // by each of them for every value.
    let selected = match current {
        DataType::Map(_, of) => Some(of),
        _ => None,
    };
    let rekeyed = selected.into_iter().flat_map(|of| {
        let keys = single.iter().filter_map(|ty| Key::of(*ty));
        keys.map(move |key| DataType::Map(key, of))
    });
    let used = symbols.each_default().map(Literal::data_type);
    for ty in used.chain([current]).chain(around).chain(rekeyed) {
        let beyond = ty.nests() || matches!(ty, DataType::Map(..));
        if beyond && !all.contains(&ty) {
            all.push(ty);
        }
    }
    all.into_iter().map(|ty| option(symbols, ty)).collect()
}

/// The same, of those a signal can carry.
pub(super) fn carried_options(symbols: &Symbols, current: DataType) -> Vec<TypeOption> {
    let mut offered = options(symbols, current);
    offered.retain(|option| carried(option.ty));
    offered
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
        DataType::Object(_) | DataType::Weak(_) => "null, or empty",
        DataType::Stored(_) => "uid://..., or empty",
        DataType::Builtin(of) => match of.form() {
            Form::Text => "Text",
            Form::Reals(_) => "(0.0, 0.0, ...)",
            Form::Wholes(_) => "(0, 0, ...)",
            Form::Handle => "Given by the engine",
        },
        DataType::List(Element::Nested(_)) => "[[...], [...]]",
        DataType::List(_) | DataType::Set(_) => "[a, b, c]",
        DataType::Map(_, Element::Nested(_)) => "[key: [...]]",
        DataType::Map(..) => "[key: value]",
    }
}

#[cfg(test)]
mod tests {
    use super::{Builtin, DataType, Element, Key, Literal, carried_options, options};
    use std::error::Error;
    use visual::graph::SymbolId;
    use visual::semantic::{
        Access, Class, Holding, Native, NativeSort, Scope, Symbols, Variable, Visibility,
    };

    type Outcome = Result<(), Box<dyn Error>>;

    fn list(of: DataType) -> Result<DataType, Box<dyn Error>> {
        Ok(DataType::List(Element::of(of).ok_or("too deep")?))
    }

    fn offered(symbols: &Symbols, current: DataType) -> Vec<DataType> {
        let options = options(symbols, current);
        options.into_iter().map(|option| option.ty).collect()
    }

    #[test]
    fn a_collection_can_be_wrapped_in_one_more_list_or_map() -> Outcome {
        let row = DataType::List(Element::Integer);
        let of = Element::of(row).ok_or("too deep")?;
        let types = offered(&Symbols::default(), row);
        assert!(types.contains(&DataType::List(of)));
        assert!(types.contains(&DataType::Map(Key::Text, of)));
        assert!(types.contains(&DataType::Map(Key::Integer, of)));
        Ok(())
    }

    #[test]
    fn a_selected_map_is_offered_every_key() {
        let map = DataType::Map(Key::Text, Element::Text);
        let types = offered(&Symbols::default(), map);
        let cell = DataType::Map(Key::Builtin(Builtin::Vector2i), Element::Text);
        assert!(types.contains(&cell));
        assert!(types.contains(&DataType::Map(Key::Boolean, Element::Text)));
        assert_eq!(types.iter().filter(|ty| **ty == map).count(), 1);
        assert!(offered(&Symbols::default(), cell).contains(&map));
    }

    #[test]
    fn a_signal_parameter_is_offered_only_what_the_engine_carries() {
        let mut symbols = Symbols::default();
        symbols
            .classes
            .push(Class::new(SymbolId::new(0), "Actor".into()));
        let weak = DataType::Weak(SymbolId::new(0));
        let signal = carried_options(&symbols, weak).into_iter();
        let signal: Vec<DataType> = signal.map(|option| option.ty).collect();
        assert!(offered(&symbols, weak).contains(&weak));
        assert!(!signal.iter().any(|ty| matches!(ty, DataType::Weak(_))));
        assert!(signal.contains(&DataType::Object(SymbolId::new(0))));
    }

    #[test]
    fn a_single_value_is_offered_no_nested_type() {
        let types = offered(&Symbols::default(), DataType::Integer);
        assert!(!types.iter().any(|ty| ty.nests()));
    }

    #[test]
    fn the_selected_type_is_among_the_options_and_nothing_deeper_than_fits() -> Outcome {
        let deepest = list(list(list(list(DataType::Integer)?)?)?)?;
        let types = offered(&Symbols::default(), deepest);
        assert_eq!(types.iter().filter(|ty| **ty == deepest).count(), 1);
        assert_eq!(types.iter().filter(|ty| ty.nests()).count(), 1);
        Ok(())
    }

    /// A document taken before the engine's scripting classes were withdrawn keeps them;
    /// nothing new is made of one.
    #[test]
    fn a_class_of_a_scripting_language_is_not_offered() {
        let mut symbols = Symbols::default();
        for (id, name) in [(1, "Script"), (2, "Curve")] {
            symbols.natives.push(Native {
                id: SymbolId::new(id),
                name: name.into(),
                sort: NativeSort::Class,
                holding: Holding::Counted,
                lineage: Vec::from([Box::from("Resource")]),
                required: Vec::new(),
                members: Vec::new(),
            });
        }
        let types = offered(&symbols, DataType::Integer);
        assert!(types.contains(&DataType::Object(SymbolId::new(2))));
        assert!(!types.contains(&DataType::Object(SymbolId::new(1))));
    }

    #[test]
    fn a_nested_type_the_document_uses_is_offered_to_the_rest_of_it() -> Outcome {
        let grid = list(list(DataType::Text)?)?;
        let mut symbols = Symbols::default();
        symbols.variables.push(Variable {
            id: SymbolId::new(0),
            name: "grid".into(),
            default: Literal::default_of(grid),
            access: Access::default(),
            scope: Scope::Member,
            visibility: Visibility::Public,
            export: None,
            deprecated: None,
        });
        assert!(offered(&symbols, DataType::Boolean).contains(&grid));
        Ok(())
    }
}
