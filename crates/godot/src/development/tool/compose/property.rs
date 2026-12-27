//! The properties of a node: what a scene may give them and what it may take back. A value is
//! held to the type the node declares, and read back once set.

mod source;

use self::source::{Source, written_by};
use super::super::super::dict::{number, text as word};
use super::act::{find, placeable, text};
use super::{Scene, Stop, refuse_property};
use godot::classes::{ClassDb, Node, Object, Resource, ResourceLoader};
use godot::global::var_to_str;
use godot::prelude::*;
use godot::register::info::{PropertyHint, PropertyUsageFlags};

/// The longest text shown for a value.
const SHOWN: usize = 1000;

/// What a property takes, by what the node declares of it.
enum Kind {
    Bool,
    Int,
    Float,
    Text(VariantType),
    Numbers(VariantType, usize),
    /// A path to a node of one of these classes.
    Path(Vec<String>),
    /// A node itself, of one of these classes.
    Node(Vec<String>),
    /// A resource of one of these classes, and of none named after a `-`.
    Resource(Vec<String>),
    Other,
}

impl Kind {
    /// The word the application knows the kind by.
    fn word(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Float => "float",
            Self::Text(_) => "text",
            Self::Numbers(..) => "numbers",
            Self::Path(_) | Self::Node(_) => "node",
            Self::Resource(_) => "resource",
            Self::Other => "other",
        }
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

fn is(declared: i64, ty: VariantType) -> bool {
    declared == i64::from(ty.ord())
}

fn hinted(item: &VarDictionary, hint: PropertyHint) -> bool {
    number(item, "hint") == i64::from(hint.ord())
}

fn listed(text: &str) -> Vec<String> {
    let parts = text.split(',').map(str::trim);
    parts
        .filter(|held| !held.is_empty())
        .map(str::to_owned)
        .collect()
}

fn kind(item: &VarDictionary) -> Kind {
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

/// What the node keeps in a scene and may be set, but for its script, which would run code.
fn declared(node: &Gd<Node>) -> Vec<(String, VarDictionary)> {
    let kept = PropertyUsageFlags::STORAGE.ord() | PropertyUsageFlags::CHECKABLE.ord();
    let fixed = PropertyUsageFlags::READ_ONLY.ord();
    node.get_property_list()
        .iter_shared()
        .filter(|item| {
            let usage = number(item, "usage");
            usage & kept as i64 != 0 && usage & fixed as i64 == 0
        })
        .map(|item| (word(&item, "name"), item))
        .filter(|(name, _)| name != "script" && !name.starts_with('_'))
        .collect()
}

fn named(node: &Gd<Node>, at: &str, name: &str) -> Result<VarDictionary, Stop> {
    let found = declared(node).into_iter().find(|(held, _)| held == name);
    found
        .map(|(_, item)| item)
        .ok_or_else(|| refuse_property("no_property", at, name))
}

fn object(value: &Variant) -> Option<Gd<Object>> {
    value.try_to::<Option<Gd<Object>>>().ok().flatten()
}

/// Whether the value is no value, or an empty reference.
fn empty(value: &Variant) -> bool {
    value.is_nil() || (value.get_type() == VariantType::OBJECT && object(value).is_none())
}

fn close(one: f64, other: f64) -> bool {
    (one - other).abs() <= 1e-6 * one.abs().max(1.0)
}

/// Whether the node holds what it was given. A single real number may be kept with less
/// precision than it was written with.
fn same(held: &Variant, wanted: &Variant) -> bool {
    if empty(held) || empty(wanted) {
        return empty(held) && empty(wanted);
    }
    let reals = (held.try_to::<f64>(), wanted.try_to::<f64>());
    if held.get_type() == VariantType::FLOAT
        && let (Ok(held), Ok(wanted)) = reals
    {
        return close(held, wanted);
    }
    held.get_type() == wanted.get_type() && held == wanted
}

/// A value in words: a node by its place under `root`, a resource by its file.
fn shown(root: &Gd<Node>, value: &Variant) -> String {
    let said = if value.get_type() == VariantType::OBJECT {
        match object(value).map(Gd::try_cast::<Node>) {
            None => String::from("null"),
            Some(Ok(node)) => {
                let place = if node == *root {
                    String::from(".")
                } else {
                    root.get_path_to(&node).to_string()
                };
                ["node ", &place].concat()
            }
            Some(Err(object)) => {
                let path = object
                    .clone()
                    .try_cast::<Resource>()
                    .map(|held| held.get_path().to_string());
                match path {
                    Ok(path) if path.starts_with("res://") && !path.contains("::") => path,
                    _ => ["a ", &object.get_class().to_string(), " of this scene"].concat(),
                }
            }
        }
    } else {
        var_to_str(value).to_string()
    };
    match said.char_indices().nth(SHOWN) {
        Some((end, _)) => [said.get(..end).map_or("", |held| held), "…"].concat(),
        None => said,
    }
}

fn numbers(ty: VariantType, held: &[f64]) -> Option<Variant> {
    let whole = |value: f64| {
        let fits = value.fract() == 0.0 && value >= f64::from(i32::MIN);
        (fits && value <= f64::from(i32::MAX)).then_some(value as i32)
    };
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

/// Whether `object` is of one of `classes`, or there is none to be of.
fn of_classes(object: &Gd<Object>, classes: &[String]) -> bool {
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
fn fitting(classes: &[String]) -> Vec<String> {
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

/// The value an edit writes, as the node takes it; nothing when it does not.
fn converted(
    scene: &Scene,
    holder: &Gd<Node>,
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
    Ok(match (kind, what.as_str()) {
        (Kind::Bool, "bool") => held()?.parse::<bool>().ok().map(|held| held.to_variant()),
        (Kind::Int, "int") => held()?.parse::<i64>().ok().map(|held| held.to_variant()),
        (Kind::Float, "float" | "int") => held()?.parse::<f64>().ok().map(|held| held.to_variant()),
        (Kind::Text(VariantType::STRING_NAME), "text") => {
            Some(StringName::from(held()?.as_str()).to_variant())
        }
        (Kind::Text(_), "text") => Some(GString::from(held()?.as_str()).to_variant()),
        (Kind::Numbers(ty, count), "numbers") => {
            let list = value.get(1).and_then(|held| held.try_to::<VarArray>().ok());
            let read: Vec<f64> = list
                .iter()
                .flat_map(VarArray::iter_shared)
                .filter_map(|held| held.try_to::<f64>().ok())
                .collect();
            numbers(*ty, &read).filter(|_| read.len() == *count)
        }
        (Kind::Path(classes), "node") => {
            target(classes)?.map(|node| holder.get_path_to(&node).to_variant())
        }
        (Kind::Node(classes), "node") => target(classes)?.map(|node| node.to_variant()),
        (Kind::Resource(classes), "resource") => {
            let path = held()?;
            let loaded = ResourceLoader::singleton().load(path.as_str());
            let loaded = loaded.ok_or_else(|| super::refuse("not_a_resource", "path", &path))?;
            of_classes(&loaded.clone().upcast::<Object>(), classes).then(|| loaded.to_variant())
        }
        (Kind::Path(_), "nothing") => Some(NodePath::default().to_variant()),
        (Kind::Node(_) | Kind::Resource(_), "nothing") => Some(Variant::nil()),
        _ => None,
    })
}

/// Give `node` the value and say the row, when it keeps it.
fn give(scene: &mut Scene, node: &Gd<Node>, at: &str, name: &str, value: &Variant) -> bool {
    let mut node = node.clone();
    let before = shown(&scene.root, &node.get(name));
    node.set(name, value);
    let held = node.get(name);
    if !same(&held, value) {
        return false;
    }
    let after = shown(&scene.root, &held);
    scene.row(at, name, before, after);
    true
}

/// `["set", node, property, [kind, held]]`.
pub(super) fn set(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, name) = (text(edit, 1)?, text(edit, 2)?);
    let node = placeable(scene, &at)?;
    let kind = kind(&named(&node, &at, &name)?);
    let value = edit.get(3).and_then(|held| held.try_to::<VarArray>().ok());
    let value = value.ok_or_else(|| String::from("tool: an edit is not well formed"))?;
    let bad = || refuse_property("bad_value", &at, &name);
    let wanted = converted(scene, &node, &kind, &value)?.ok_or_else(bad)?;
    scene
        .reset
        .retain(|(held, property)| *held != node || *property != name);
    if give(scene, &node, &at, &name, &wanted) {
        Ok(())
    } else {
        Err(bad())
    }
}

/// `["reset", node, property]`.
pub(super) fn reset(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let (at, name) = (text(edit, 1)?, text(edit, 2)?);
    let node = placeable(scene, &at)?;
    named(&node, &at, &name)?;
    let source = Source::of(scene, &node, &at)?;
    let refused = || refuse_property("unresettable", &at, &name);
    let done = source
        .value(&node, &name)
        .is_some_and(|value| give(scene, &node, &at, &name, &value));
    source.free();
    if !done {
        return Err(refused());
    }
    scene.reset.push((node, name));
    Ok(())
}

/// A property that was reset and that the scene would still write is refused.
pub(super) fn reset_kept(scene: &Scene) -> Result<(), Stop> {
    if scene.reset.is_empty() {
        return Ok(());
    }
    let written = written_by(&scene.root)?;
    for (node, name) in &scene.reset {
        // One that a later edit removed is gone.
        if !node.is_instance_valid() {
            continue;
        }
        let at = super::super::place(&scene.root, node);
        if written.get(&at).is_some_and(|names| names.contains(name)) {
            return Err(refuse_property("unresettable", &at, name));
        }
    }
    Ok(())
}

/// `["inspect", node]`: every property of the node, what it holds, what it would hold if the
/// scene said nothing and whether the scene writes it.
pub(super) fn inspect(scene: &Scene, edit: &VarArray) -> Result<VarDictionary, Stop> {
    let at = text(edit, 1)?;
    let node = placeable(scene, &at)?;
    let written = written_by(&scene.root)?;
    let written = written.get(&at);
    let source = Source::of(scene, &node, &at)?;
    let mut rows = VarArray::new();
    for (name, item) in declared(&node) {
        let kind = kind(&item);
        let value = node.get(name.as_str());
        let inherited = match source.value(&node, &name) {
            Some(held) => shown(&scene.root, &held),
            None => String::from("a node of the scene it comes from"),
        };
        let (count, classes) = match &kind {
            Kind::Numbers(_, count) => (count.to_string(), String::new()),
            Kind::Path(classes) | Kind::Node(classes) => (String::new(), classes.join(",")),
            Kind::Resource(classes) => (String::new(), fitting(classes).join(",")),
            _ => (String::new(), String::new()),
        };
        let mut row = VarDictionary::new();
        row.set("name", &name.to_variant());
        row.set("kind", &kind.word().to_variant());
        row.set("count", &count.to_variant());
        row.set("classes", &classes.to_variant());
        row.set("value", &shown(&scene.root, &value).to_variant());
        row.set("inherited", &inherited.to_variant());
        let over = written.is_some_and(|names| names.contains(&name));
        row.set("overridden", &over.to_variant());
        rows.push(&row.to_variant());
    }
    let mut answer = VarDictionary::new();
    answer.set("properties", &rows.to_variant());
    answer.set("from", &source.from.to_variant());
    source.free();
    Ok(answer)
}
