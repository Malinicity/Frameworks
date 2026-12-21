//! Reading the dictionaries the engine describes its classes with. A key that is missing or of
//! another type is the empty text, zero, an empty dictionary or an empty list: what the engine
//! leaves out it means as nothing.

use godot::prelude::*;

pub(super) fn text(item: &VarDictionary, key: &str) -> String {
    item.get(key)
        .map_or_else(String::new, |value| value.stringify().to_string())
}

pub(super) fn number(item: &VarDictionary, key: &str) -> i64 {
    match item.get(key).map(|value| value.try_to::<i64>()) {
        Some(Ok(value)) => value,
        _ => 0,
    }
}

pub(super) fn table(item: &VarDictionary, key: &str) -> VarDictionary {
    match item.get(key).map(|value| value.try_to::<VarDictionary>()) {
        Some(Ok(value)) => value,
        _ => VarDictionary::new(),
    }
}

pub(super) fn list(item: &VarDictionary, key: &str) -> Array<VarDictionary> {
    match item
        .get(key)
        .map(|value| value.try_to::<Array<VarDictionary>>())
    {
        Some(Ok(value)) => value,
        _ => Array::new(),
    }
}

pub(super) fn plain_list(item: &VarDictionary, key: &str) -> VarArray {
    match item.get(key).map(|value| value.try_to::<VarArray>()) {
        Some(Ok(value)) => value,
        _ => VarArray::new(),
    }
}
