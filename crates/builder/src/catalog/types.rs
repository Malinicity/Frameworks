//! How the engine writes a type, read as one a document can hold.

use super::extract::Names;
use visual::catalog::{Slot, Type, Unavailable};
use visual::graph::{Builtin, DataType};
use visual::semantic::{Passing, Width};

const fn plain(ty: DataType) -> Type {
    Type::Plain(ty)
}

fn list(of: Type) -> Type {
    Type::List(Box::new(of))
}

/// What a packed array holds.
fn packed(name: &str) -> Option<DataType> {
    Some(match name {
        "PackedByteArray" | "PackedInt32Array" | "PackedInt64Array" => DataType::Integer,
        "PackedFloat32Array" | "PackedFloat64Array" => DataType::Float,
        "PackedStringArray" => DataType::Text,
        "PackedVector2Array" => DataType::Builtin(Builtin::Vector2),
        "PackedVector3Array" => DataType::Builtin(Builtin::Vector3),
        "PackedVector4Array" => DataType::Builtin(Builtin::Vector4),
        "PackedColorArray" => DataType::Builtin(Builtin::Color),
        _ => return None,
    })
}

/// The width of a whole number the engine does not keep in 64 bits.
fn width(meta: &str) -> Option<Width> {
    Some(match meta {
        "int8" => Width::I8,
        "uint8" => Width::U8,
        "int16" => Width::I16,
        "uint16" => Width::U16,
        "int32" => Width::I32,
        "uint32" | "char32" => Width::U32,
        "uint64" => Width::U64,
        _ => return None,
    })
}

/// The element of a typed array, past the hint the engine puts before it.
fn element(text: &str) -> &str {
    match text.split_once(':') {
        Some((hint, name)) if hint.bytes().all(|b| b.is_ascii_digit() || b == b'/') => name,
        _ => text,
    }
}

/// The type `text` with the width or nullability `meta` states.
pub(super) fn slot(names: &Names<'_>, text: &str, meta: Option<&str>) -> Result<Slot, Unavailable> {
    let given = |ty, passing| Ok(Slot { ty, passing });
    if text.ends_with('*') {
        return Err(Unavailable::Address);
    }
    match text {
        "int" => {
            let passing = meta
                .and_then(width)
                .map_or(Passing::Natural, Passing::Narrow);
            return given(plain(DataType::Integer), passing);
        }
        "float" => {
            let passing = if meta == Some("float") {
                Passing::Single
            } else {
                Passing::Natural
            };
            return given(plain(DataType::Float), passing);
        }
        "bool" => return given(plain(DataType::Boolean), Passing::Natural),
        "String" => return given(plain(DataType::Text), Passing::Natural),
        "Variant" => return given(Type::Any, Passing::Variant),
        "Array" => return given(list(Type::Any), Passing::Untyped),
        "Dictionary" => {
            let any = Type::Map(Box::new(Type::Any), Box::new(Type::Any));
            return given(any, Passing::Untyped);
        }
        _ => {}
    }
    if let Some(of) = packed(text) {
        let passing = match text {
            "PackedByteArray" => Passing::Bytes,
            "PackedInt32Array" | "PackedFloat32Array" => Passing::Short,
            _ => Passing::Packed,
        };
        return given(list(plain(of)), passing);
    }
    if let Some(of) = Builtin::of_label(text) {
        return given(plain(DataType::Builtin(of)), Passing::Natural);
    }
    if let Some(name) = text.strip_prefix("bitfield::") {
        return names.flags(name);
    }
    if let Some(name) = text.strip_prefix("enum::") {
        return if names.is_flags(name) {
            names.flags(name)
        } else if names.has_domain(name) {
            given(Type::Enumeration(name.into()), Passing::Natural)
        } else {
            Err(Unavailable::Untyped)
        };
    }
    if let Some(of) = text.strip_prefix("typedarray::") {
        let held = slot(names, element(of), None)?;
        let passing = match held.passing {
            // What is in a typed array is never absent and says its own type.
            packed @ (Passing::Packed | Passing::Short | Passing::Bytes) => packed,
            Passing::Variant => return Err(Unavailable::Untyped),
            _ => Passing::Natural,
        };
        return given(list(held.ty), passing);
    }
    if let Some(of) = text.strip_prefix("typeddictionary::") {
        let (by, of) = of.split_once(';').ok_or(Unavailable::Untyped)?;
        let (by, of) = (
            slot(names, element(by), None)?,
            slot(names, element(of), None)?,
        );
        if [&by, &of]
            .iter()
            .any(|held| held.passing != Passing::Natural)
        {
            return Err(Unavailable::Untyped);
        }
        let ty = Type::Map(Box::new(by.ty), Box::new(of.ty));
        return given(ty, Passing::Natural);
    }
    if names.has_class(text) {
        let passing = if meta == Some("required") {
            Passing::Required
        } else {
            Passing::Natural
        };
        return given(Type::Object(text.into()), passing);
    }
    Err(Unavailable::Untyped)
}
