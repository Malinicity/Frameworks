//! The values of the engine that are built from numbers.

use godot::prelude::*;

fn whole(value: f64) -> Option<i32> {
    let fits = value.fract() == 0.0 && value >= f64::from(i32::MIN);
    (fits && value <= f64::from(i32::MAX)).then_some(value as i32)
}

pub(super) fn numbers(ty: VariantType, held: &[f64]) -> Option<Variant> {
    let real = |value: f64| value as f32;
    Some(match (ty, held) {
        (VariantType::VECTOR2, &[x, y]) => Vector2::new(real(x), real(y)).to_variant(),
        (VariantType::VECTOR2I, &[x, y]) => Vector2i::new(whole(x)?, whole(y)?).to_variant(),
        (VariantType::VECTOR3, &[x, y, z]) => Vector3::new(real(x), real(y), real(z)).to_variant(),
        (VariantType::VECTOR3I, &[x, y, z]) => {
            Vector3i::new(whole(x)?, whole(y)?, whole(z)?).to_variant()
        }
        (VariantType::VECTOR4, &[x, y, z, w]) => {
            Vector4::new(real(x), real(y), real(z), real(w)).to_variant()
        }
        (VariantType::VECTOR4I, &[x, y, z, w]) => {
            Vector4i::new(whole(x)?, whole(y)?, whole(z)?, whole(w)?).to_variant()
        }
        (VariantType::RECT2, &[x, y, w, h]) => {
            let position = Vector2::new(real(x), real(y));
            Rect2::new(position, Vector2::new(real(w), real(h))).to_variant()
        }
        (VariantType::RECT2I, &[x, y, w, h]) => {
            let position = Vector2i::new(whole(x)?, whole(y)?);
            Rect2i::new(position, Vector2i::new(whole(w)?, whole(h)?)).to_variant()
        }
        (VariantType::COLOR, &[r, g, b, a]) => {
            Color::from_rgba(real(r), real(g), real(b), real(a)).to_variant()
        }
        // The rest in the order the engine writes them in a scene.
        (VariantType::PLANE, &[x, y, z, d]) => {
            let normal = Vector3::new(real(x), real(y), real(z));
            Plane { normal, d: real(d) }.to_variant()
        }
        (VariantType::QUATERNION, &[x, y, z, w]) => {
            Quaternion::new(real(x), real(y), real(z), real(w)).to_variant()
        }
        (VariantType::AABB, &[x, y, z, w, h, d]) => {
            let position = Vector3::new(real(x), real(y), real(z));
            Aabb::new(position, Vector3::new(real(w), real(h), real(d))).to_variant()
        }
        (VariantType::TRANSFORM2D, &[a, b, c, d, x, y]) => {
            let first = Vector2::new(real(a), real(b));
            let second = Vector2::new(real(c), real(d));
            Transform2D::from_cols(first, second, Vector2::new(real(x), real(y))).to_variant()
        }
        (VariantType::BASIS, held) => basis(held)?.to_variant(),
        (VariantType::TRANSFORM3D, held) if held.len() == 12 => {
            let (turned, origin) = held.split_at(9);
            let &[x, y, z] = origin else {
                return None;
            };
            let origin = Vector3::new(real(x), real(y), real(z));
            Transform3D::new(basis(turned)?, origin).to_variant()
        }
        _ => return None,
    })
}

/// A basis of nine numbers, row by row.
fn basis(held: &[f64]) -> Option<Basis> {
    let &[a, b, c, d, e, f, g, h, i] = held else {
        return None;
    };
    let row = |x: f64, y: f64, z: f64| Vector3::new(x as f32, y as f32, z as f32);
    Some(Basis::from_rows(row(a, b, c), row(d, e, f), row(g, h, i)))
}

/// A packed array of `count` numbers to each item; nothing when a number is left over or
/// does not fit the item.
pub(super) fn packed(ty: VariantType, count: usize, held: &[f64]) -> Option<Variant> {
    if !held.len().is_multiple_of(count) {
        return None;
    }
    let real = |value: f64| value as f32;
    // Past this a number read from JSON is no longer the whole number that was written.
    let exact = |value: f64| {
        (value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0).then_some(value as i64)
    };
    let items = held.chunks_exact(count);
    Some(match ty {
        VariantType::PACKED_BYTE_ARRAY => {
            let held = held
                .iter()
                .map(|held| whole(*held).and_then(|held| u8::try_from(held).ok()));
            let held: Vec<u8> = held.collect::<Option<_>>()?;
            PackedByteArray::from(held.as_slice()).to_variant()
        }
        VariantType::PACKED_INT32_ARRAY => {
            let held: Vec<i32> = held
                .iter()
                .map(|held| whole(*held))
                .collect::<Option<_>>()?;
            PackedInt32Array::from(held.as_slice()).to_variant()
        }
        VariantType::PACKED_INT64_ARRAY => {
            let held: Vec<i64> = held
                .iter()
                .map(|held| exact(*held))
                .collect::<Option<_>>()?;
            PackedInt64Array::from(held.as_slice()).to_variant()
        }
        VariantType::PACKED_FLOAT32_ARRAY => {
            let held: Vec<f32> = held.iter().map(|held| real(*held)).collect();
            PackedFloat32Array::from(held.as_slice()).to_variant()
        }
        VariantType::PACKED_FLOAT64_ARRAY => PackedFloat64Array::from(held).to_variant(),
        VariantType::PACKED_VECTOR2_ARRAY => items
            .filter_map(|held| match held {
                &[x, y] => Some(Vector2::new(real(x), real(y))),
                _ => None,
            })
            .collect::<PackedVector2Array>()
            .to_variant(),
        VariantType::PACKED_VECTOR3_ARRAY => items
            .filter_map(|held| match held {
                &[x, y, z] => Some(Vector3::new(real(x), real(y), real(z))),
                _ => None,
            })
            .collect::<PackedVector3Array>()
            .to_variant(),
        VariantType::PACKED_VECTOR4_ARRAY => items
            .filter_map(|held| match held {
                &[x, y, z, w] => Some(Vector4::new(real(x), real(y), real(z), real(w))),
                _ => None,
            })
            .collect::<PackedVector4Array>()
            .to_variant(),
        VariantType::PACKED_COLOR_ARRAY => items
            .filter_map(|held| match held {
                &[r, g, b, a] => Some(Color::from_rgba(real(r), real(g), real(b), real(a))),
                _ => None,
            })
            .collect::<PackedColorArray>()
            .to_variant(),
        _ => return None,
    })
}
