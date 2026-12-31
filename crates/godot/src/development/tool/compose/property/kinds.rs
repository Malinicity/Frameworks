//! What a property takes, by what its holder declares of it, and the value an edit writes as
//! the engine holds it.

use super::super::super::super::dict::{number, text as word};
use super::super::super::buses;
use super::super::act::{find, text};
use super::super::refuse;
use super::super::{Scene, Stop};
use super::texts::{self, Texts};
use super::{given, lists};
use godot::classes::{ClassDb, Node, Object, Resource};
use godot::prelude::*;
use godot::register::info::{PropertyHint, PropertyUsageFlags};

/// What a property takes.
pub(super) enum Kind {
    Bool,
    Int,
    Float,
    Text(VariantType),
    Numbers(VariantType, usize),
    /// A packed array of numbers, or of values of this many numbers each.
    Packed(VariantType, usize),
    /// A list of strings or of names.
    Texts(Texts),
    /// A path to a node of one of these classes.
    Path(Vec<String>),
    /// A list of paths to nodes of one of these classes.
    Paths(Vec<String>),
    /// A node itself, of one of these classes.
    Node(Vec<String>),
    /// A resource of one of these classes, and of none named after a `-`.
    Resource(Vec<String>),
    /// A list of resources of one of these classes.
    Resources(Vec<String>),
    Other,
}

impl Kind {
    /// The word the application knows the kind by.
    pub(super) fn word(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Float => "float",
            Self::Text(_) => "text",
            Self::Numbers(..) => "numbers",
            Self::Packed(..) => "packed",
            Self::Texts(_) => "texts",
            Self::Path(_) | Self::Node(_) => "node",
            Self::Paths(_) => "nodes",
            Self::Resource(_) => "resource",
            Self::Resources(_) => "resources",
            Self::Other => "other",
        }
    }

    /// The kind a parameter of no declared type takes: the plain one a value says it is.
    pub(super) fn said(word: &str) -> Self {
        let plain = [
            Self::Bool,
            Self::Int,
            Self::Float,
            Self::Text(VariantType::STRING),
        ];
        for kind in plain {
            if kind.word() == word {
                return kind;
            }
        }
        Self::Other
    }
}

const NUMBERS: [(VariantType, usize); 9] = [
    (VariantType::VECTOR2, 2),
    (VariantType::VECTOR2I, 2),
    (VariantType::VECTOR3, 3),
    (VariantType::VECTOR3I, 3),
    (VariantType::VECTOR4, 4),
    (VariantType::VECTOR4I, 4),
    (VariantType::RECT2, 4),
    (VariantType::RECT2I, 4),
    (VariantType::COLOR, 4),
];

/// The packed arrays written as a flat list of numbers, and how many each item takes.
const PACKED: [(VariantType, usize); 9] = [
    (VariantType::PACKED_BYTE_ARRAY, 1),
    (VariantType::PACKED_INT32_ARRAY, 1),
    (VariantType::PACKED_INT64_ARRAY, 1),
    (VariantType::PACKED_FLOAT32_ARRAY, 1),
    (VariantType::PACKED_FLOAT64_ARRAY, 1),
    (VariantType::PACKED_VECTOR2_ARRAY, 2),
    (VariantType::PACKED_VECTOR3_ARRAY, 3),
    (VariantType::PACKED_VECTOR4_ARRAY, 4),
    (VariantType::PACKED_COLOR_ARRAY, 4),
];

fn is(declared: i64, ty: VariantType) -> bool {
    declared == i64::from(ty.ord())
}

fn hinted(item: &VarDictionary, hint: PropertyHint) -> bool {
    number(item, "hint") == i64::from(hint.ord())
}

pub(super) fn listed(text: &str) -> Vec<String> {
    let parts = text.split(',').map(str::trim);
    parts
        .filter(|held| !held.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn kind(item: &VarDictionary) -> Kind {
    let ty = number(item, "type");
    if is(ty, VariantType::BOOL) {
        return Kind::Bool;
    }
    if is(ty, VariantType::INT) {
        return Kind::Int;
    }
    if is(ty, VariantType::FLOAT) {
        return Kind::Float;
    }
    for named in [VariantType::STRING, VariantType::STRING_NAME] {
        if is(ty, named) {
            return Kind::Text(named);
        }
    }
    if let Some((held, count)) = NUMBERS.iter().find(|(held, _)| is(ty, *held)) {
        return Kind::Numbers(*held, *count);
    }
    if let Some((held, count)) = PACKED.iter().find(|(held, _)| is(ty, *held)) {
        return Kind::Packed(*held, *count);
    }
    if let Some(held) = texts::declared_as(item) {
        return Kind::Texts(held);
    }
    if let Some(classes) = texts::paths(item) {
        return Kind::Paths(classes);
    }
    if let Some(classes) = lists::declared_as(item) {
        return Kind::Resources(classes);
    }
    if is(ty, VariantType::NODE_PATH) {
        let classes = if hinted(item, PropertyHint::NODE_PATH_VALID_TYPES) {
            listed(&word(item, "hint_string"))
        } else {
            Vec::new()
        };
        return Kind::Path(classes);
    }
    if !is(ty, VariantType::OBJECT) {
        return Kind::Other;
    }
    let mut classes = listed(&word(item, "hint_string"));
    if classes.is_empty() {
        classes = listed(&word(item, "class_name"));
    }
    if hinted(item, PropertyHint::NODE_TYPE) {
        return Kind::Node(classes);
    }
    let class = StringName::from(&word(item, "class_name"));
    let database = ClassDb::singleton();
    // A node held without the hint for one is not saved with its scene.
    if database.class_exists(&class) && database.is_parent_class(&class, "Node") {
        return Kind::Other;
    }
    Kind::Resource(classes)
}

/// What `holder` keeps in a scene and may be set, but for its script, which would run code.
pub(super) fn declared(holder: &Gd<Object>) -> Vec<(String, VarDictionary)> {
    let kept = PropertyUsageFlags::STORAGE.ord() | PropertyUsageFlags::CHECKABLE.ord();
    of_usage(holder, kept)
}

/// What a track may move: what a scene keeps and what the Inspector only shows, as
/// the `rotation` of a node is.
pub(super) fn animatable(holder: &Gd<Object>) -> Vec<(String, VarDictionary)> {
    let kept = PropertyUsageFlags::STORAGE.ord() | PropertyUsageFlags::EDITOR.ord();
    of_usage(holder, kept)
}

fn of_usage(holder: &Gd<Object>, kept: u64) -> Vec<(String, VarDictionary)> {
    let fixed = PropertyUsageFlags::READ_ONLY.ord();
    holder
        .get_property_list()
        .iter_shared()
        .filter(|item| {
            let usage = number(item, "usage");
            usage & kept as i64 != 0 && usage & fixed as i64 == 0
        })
        .map(|item| (word(&item, "name"), item))
        .filter(|(name, _)| name != "script" && !name.starts_with('_'))
        .collect()
}

fn whole(value: f64) -> Option<i32> {
    let fits = value.fract() == 0.0 && value >= f64::from(i32::MIN);
    (fits && value <= f64::from(i32::MAX)).then_some(value as i32)
}

fn numbers(ty: VariantType, held: &[f64]) -> Option<Variant> {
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
        _ => return None,
    })
}

/// A packed array of `count` numbers to each item; nothing when a number is left over or
/// does not fit the item.
fn packed(ty: VariantType, count: usize, held: &[f64]) -> Option<Variant> {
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

/// Whether `object` is of one of `classes`, or there is none to be of.
pub(super) fn of_classes(object: &Gd<Object>, classes: &[String]) -> bool {
    let excluded = classes.iter().filter_map(|held| held.strip_prefix('-'));
    let mut wanted = classes
        .iter()
        .filter(|held| !held.starts_with('-'))
        .peekable();
    if { excluded }.any(|class| object.is_class(class)) {
        return false;
    }
    wanted.peek().is_none() || wanted.any(|class| object.is_class(class))
}

/// Every class of the engine a resource may be of where one of `classes` is taken, so that
/// whoever knows only the class of a file can tell whether it fits; none when any does.
pub(super) fn fitting(classes: &[String]) -> Vec<String> {
    let (excluded, wanted): (Vec<&String>, Vec<&String>) =
        classes.iter().partition(|held| held.starts_with('-'));
    let any = |held: &&String| matches!(held.as_str(), "Object" | "RefCounted" | "Resource");
    if wanted.is_empty() || wanted.iter().any(any) {
        return Vec::new();
    }
    let database = ClassDb::singleton();
    let kept = |class: &String| {
        let mut left_out = excluded.iter().filter_map(|held| held.strip_prefix('-'));
        !left_out.any(|held| database.is_parent_class(class.as_str(), held))
    };
    let family = |wanted: &String| {
        let below = database.get_inheriters_from_class(wanted.as_str());
        let below = below.as_slice().iter().map(ToString::to_string);
        std::iter::once(wanted.clone()).chain(below.collect::<Vec<_>>())
    };
    wanted.into_iter().flat_map(family).filter(kept).collect()
}

/// Whether a scene may be given a new resource of `class` of its own. A script is code.
pub(super) fn creatable(class: &str) -> bool {
    let database = ClassDb::singleton();
    database.class_exists(class)
        && database.is_parent_class(class, "Resource")
        && !database.is_parent_class(class, "Script")
        && database.can_instantiate(class)
}

/// A resource of `class` as its class starts it.
pub(super) fn fresh(class: &str) -> Option<Gd<Resource>> {
    let made = ClassDb::singleton().instantiate(class);
    made.try_to::<Gd<Resource>>().ok()
}

/// The value an edit writes, as the holder takes it; nothing when it does not. `holder` is
/// the node, for what names another node; a resource of the scene has none.
pub(super) fn converted(
    scene: &Scene,
    holder: Option<&Gd<Node>>,
    kind: &Kind,
    value: &VarArray,
) -> Result<Option<Variant>, Stop> {
    let what = text(value, 0)?;
    let held = || text(value, 1);
    let target = |classes: &[String]| -> Result<Option<Gd<Node>>, Stop> {
        let node = find(scene, &held()?)?;
        let fits = of_classes(&node.clone().upcast::<Object>(), classes);
        Ok(fits.then_some(node))
    };
    let listed = || {
        let list = value.get(1).and_then(|held| held.try_to::<VarArray>().ok());
        let read: Vec<f64> = list
            .iter()
            .flat_map(VarArray::iter_shared)
            .filter_map(|held| held.try_to::<f64>().ok())
            .collect();
        read
    };
    Ok(match (kind, what.as_str()) {
        (Kind::Bool, "bool") => held()?.parse::<bool>().ok().map(|held| held.to_variant()),
        (Kind::Int, "int") => held()?.parse::<i64>().ok().map(|held| held.to_variant()),
        (Kind::Float, "float" | "int") => held()?.parse::<f64>().ok().map(|held| held.to_variant()),
        (Kind::Text(VariantType::STRING_NAME), "text") => {
            Some(StringName::from(held()?.as_str()).to_variant())
        }
        (Kind::Text(_), "text") => Some(GString::from(held()?.as_str()).to_variant()),
        (Kind::Text(VariantType::STRING_NAME), "bus") => {
            let name = held()?;
            buses::declare(&name);
            (!name.is_empty()).then(|| StringName::from(name.as_str()).to_variant())
        }
        (Kind::Numbers(ty, count), "numbers") => {
            let read = listed();
            numbers(*ty, &read).filter(|_| read.len() == *count)
        }
        (Kind::Packed(ty, count), "numbers") => packed(*ty, *count, &listed()),
        (Kind::Texts(kept), "texts") => value.get(1).and_then(|held| texts::made(*kept, &held)),
        (Kind::Path(classes), "node") => match holder {
            Some(holder) => target(classes)?.map(|node| holder.get_path_to(&node).to_variant()),
            None => None,
        },
        (Kind::Paths(classes), "nodes") => {
            let places = value.get(1).and_then(|held| held.try_to::<VarArray>().ok());
            let (Some(holder), Some(places)) = (holder, places) else {
                return Ok(None);
            };
            let mut paths = Array::<NodePath>::new();
            for place in places.iter_shared() {
                let Ok(place) = place.try_to::<GString>() else {
                    return Ok(None);
                };
                let node = find(scene, &place.to_string())?;
                if !of_classes(&node.clone().upcast::<Object>(), classes) {
                    return Ok(None);
                }
                paths.push(&holder.get_path_to(&node));
            }
            Some(paths.to_variant())
        }
        (Kind::Node(classes), "node") if holder.is_some() => {
            target(classes)?.map(|node| node.to_variant())
        }
        (Kind::Resource(classes), "resource") => {
            let loaded = given::resource(scene, &held()?)?;
            of_classes(&loaded.clone().upcast::<Object>(), classes).then(|| loaded.to_variant())
        }
        (Kind::Resource(classes), "new") => {
            let class = held()?;
            let made = creatable(&class).then(|| fresh(&class)).flatten();
            let made = made.ok_or_else(|| refuse("not_creatable", "class", &class))?;
            of_classes(&made.clone().upcast::<Object>(), classes).then(|| made.to_variant())
        }
        (Kind::Resources(classes), "resources") => match value.get(1) {
            Some(paths) => lists::loaded(scene, classes, &paths)?,
            None => None,
        },
        (Kind::Path(_), "nothing") => Some(NodePath::default().to_variant()),
        (Kind::Node(_) | Kind::Resource(_), "nothing") => Some(Variant::nil()),
        _ => None,
    })
}
