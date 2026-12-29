//! A property that holds a list of strings or of names, typed or packed, and
//! what a list of paths to nodes declares: the engine takes a list only in the
//! form the node declares.

use super::super::super::super::dict::{number, text as word};
use godot::prelude::*;
use godot::register::info::PropertyHint;

/// How the node keeps the list.
#[derive(Clone, Copy)]
pub(super) enum Texts {
    Strings,
    Names,
    Packed,
}

fn of(ty: VariantType) -> String {
    ty.ord().to_string()
}

/// The classes a node of the list may be of, none being any, when `item` declares a list
/// of paths to nodes.
pub(super) fn paths(item: &VarDictionary) -> Option<Vec<String>> {
    if number(item, "type") != i64::from(VariantType::ARRAY.ord()) {
        return None;
    }
    let hint = number(item, "hint");
    let said = word(item, "hint_string");
    let path = of(VariantType::NODE_PATH);
    // A kept property states its items as `22:` or `22/35:Class,Class`.
    if hint == i64::from(PropertyHint::TYPE_STRING.ord()) {
        let (held, rest) = said.split_once(':')?;
        let mut parts = held.splitn(2, '/');
        let (held, of_item) = (parts.next()?, parts.next().map_or("", |held| held));
        if held != path {
            return None;
        }
        let valid = PropertyHint::NODE_PATH_VALID_TYPES.ord().to_string();
        let classes = if of_item == valid { rest } else { "" };
        let classes = classes.split(',').map(str::trim);
        return Some(
            classes
                .filter(|held| !held.is_empty())
                .map(str::to_owned)
                .collect(),
        );
    }
    let typed = hint == i64::from(PropertyHint::ARRAY_TYPE.ord()) && said == "NodePath";
    typed.then(Vec::new)
}

/// What `item` declares, when it declares a list of texts.
pub(super) fn declared_as(item: &VarDictionary) -> Option<Texts> {
    let ty = number(item, "type");
    if ty == i64::from(VariantType::PACKED_STRING_ARRAY.ord()) {
        return Some(Texts::Packed);
    }
    if ty != i64::from(VariantType::ARRAY.ord()) {
        return None;
    }
    let hint = number(item, "hint");
    let said = word(item, "hint_string");
    // A kept property states its items as `4:` or `4/hint:…`, one that is only
    // typed names their type.
    let held = if hint == i64::from(PropertyHint::TYPE_STRING.ord()) {
        said.split([':', '/']).next()?.to_owned()
    } else if hint == i64::from(PropertyHint::ARRAY_TYPE.ord()) {
        match said.as_str() {
            "String" => of(VariantType::STRING),
            "StringName" => of(VariantType::STRING_NAME),
            _ => return None,
        }
    } else {
        return None;
    };
    if held == of(VariantType::STRING) {
        Some(Texts::Strings)
    } else if held == of(VariantType::STRING_NAME) {
        Some(Texts::Names)
    } else {
        None
    }
}

/// The list an edit wrote, as the node takes it; nothing when it is no list of
/// texts.
pub(super) fn made(kept: Texts, held: &Variant) -> Option<Variant> {
    let list = held.try_to::<VarArray>().ok()?;
    let texts = list.iter_shared().map(|item| item.try_to::<GString>().ok());
    let texts: Vec<GString> = texts.collect::<Option<_>>()?;
    Some(match kept {
        Texts::Strings => Array::<GString>::from_iter(texts).to_variant(),
        Texts::Names => {
            let names = texts.iter().map(StringName::from);
            Array::<StringName>::from_iter(names).to_variant()
        }
        Texts::Packed => PackedStringArray::from_iter(texts).to_variant(),
    })
}
