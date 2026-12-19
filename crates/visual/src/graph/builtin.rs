//! The value types the engine defines, beyond numbers, booleans and text.
//!
//! They are one closed family: each has a word, a shape and a starting value,
//! and everything else asks this table instead of naming them one by one.

use super::literal::{Float, MAX_TEXT};

/// A value type of the engine.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Builtin {
    StringName,
    NodePath,
    Rid,
    Vector2,
    Vector2i,
    Vector3,
    Vector3i,
    Vector4,
    Vector4i,
    Rect2,
    Rect2i,
    Transform2D,
    Transform3D,
    Basis,
    Quaternion,
    Aabb,
    Plane,
    Projection,
    Color,
    Callable,
}

/// What a value of a type is made of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Form {
    /// A short text with a meaning of its own.
    Text,
    /// Single-precision numbers, stated as `f64` and narrowed by the engine.
    Reals(&'static [&'static str]),
    /// 32-bit whole numbers.
    Wholes(&'static [&'static str]),
    /// A handle the engine gives; no value of it can be written.
    Handle,
}

const XY: &[&str] = &["X", "Y"];
const XYZ: &[&str] = &["X", "Y", "Z"];
const XYZW: &[&str] = &["X", "Y", "Z", "W"];
const RECT: &[&str] = &["X", "Y", "Width", "Height"];
const COLUMNS_2D: &[&str] = &["X.x", "X.y", "Y.x", "Y.y", "Origin.x", "Origin.y"];
const BASIS: &[&str] = &[
    "X.x", "X.y", "X.z", "Y.x", "Y.y", "Y.z", "Z.x", "Z.y", "Z.z",
];
const COLUMNS_3D: &[&str] = &[
    "X.x", "X.y", "X.z", "Y.x", "Y.y", "Y.z", "Z.x", "Z.y", "Z.z", "Origin.x", "Origin.y",
    "Origin.z",
];
const BOX: &[&str] = &["X", "Y", "Z", "Width", "Height", "Depth"];
const PLANE: &[&str] = &["Normal.x", "Normal.y", "Normal.z", "Distance"];
const COLUMNS_4D: &[&str] = &[
    "X.x", "X.y", "X.z", "X.w", "Y.x", "Y.y", "Y.z", "Y.w", "Z.x", "Z.y", "Z.z", "Z.w", "W.x",
    "W.y", "W.z", "W.w",
];
const RGBA: &[&str] = &["Red", "Green", "Blue", "Alpha"];

impl Builtin {
    pub const ALL: [Self; 20] = [
        Self::StringName,
        Self::NodePath,
        Self::Rid,
        Self::Vector2,
        Self::Vector2i,
        Self::Vector3,
        Self::Vector3i,
        Self::Vector4,
        Self::Vector4i,
        Self::Rect2,
        Self::Rect2i,
        Self::Transform2D,
        Self::Transform3D,
        Self::Basis,
        Self::Quaternion,
        Self::Aabb,
        Self::Plane,
        Self::Projection,
        Self::Color,
        Self::Callable,
    ];

    /// The name the engine gives the type.
    pub const fn label(self) -> &'static str {
        match self {
            Self::StringName => "StringName",
            Self::NodePath => "NodePath",
            Self::Rid => "RID",
            Self::Vector2 => "Vector2",
            Self::Vector2i => "Vector2i",
            Self::Vector3 => "Vector3",
            Self::Vector3i => "Vector3i",
            Self::Vector4 => "Vector4",
            Self::Vector4i => "Vector4i",
            Self::Rect2 => "Rect2",
            Self::Rect2i => "Rect2i",
            Self::Transform2D => "Transform2D",
            Self::Transform3D => "Transform3D",
            Self::Basis => "Basis",
            Self::Quaternion => "Quaternion",
            Self::Aabb => "AABB",
            Self::Plane => "Plane",
            Self::Projection => "Projection",
            Self::Color => "Color",
            Self::Callable => "Callable",
        }
    }

    /// The stable word of the type in documents.
    pub const fn word(self) -> &'static str {
        match self {
            Self::StringName => "name",
            Self::NodePath => "path",
            Self::Rid => "rid",
            Self::Vector2 => "vector2",
            Self::Vector2i => "vector2i",
            Self::Vector3 => "vector3",
            Self::Vector3i => "vector3i",
            Self::Vector4 => "vector4",
            Self::Vector4i => "vector4i",
            Self::Rect2 => "rect2",
            Self::Rect2i => "rect2i",
            Self::Transform2D => "transform2d",
            Self::Transform3D => "transform3d",
            Self::Basis => "basis",
            Self::Quaternion => "quaternion",
            Self::Aabb => "aabb",
            Self::Plane => "plane",
            Self::Projection => "projection",
            Self::Color => "color",
            Self::Callable => "callable",
        }
    }

    /// The type `word` names in a document.
    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ty| ty.word() == word)
    }

    /// The type the engine calls `label`.
    pub fn of_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ty| ty.label() == label)
    }

    pub const fn form(self) -> Form {
        match self {
            Self::StringName | Self::NodePath => Form::Text,
            Self::Rid | Self::Callable => Form::Handle,
            Self::Vector2 => Form::Reals(XY),
            Self::Vector2i => Form::Wholes(XY),
            Self::Vector3 => Form::Reals(XYZ),
            Self::Vector3i => Form::Wholes(XYZ),
            Self::Vector4 | Self::Quaternion => Form::Reals(XYZW),
            Self::Vector4i => Form::Wholes(XYZW),
            Self::Rect2 => Form::Reals(RECT),
            Self::Rect2i => Form::Wholes(RECT),
            Self::Transform2D => Form::Reals(COLUMNS_2D),
            Self::Transform3D => Form::Reals(COLUMNS_3D),
            Self::Basis => Form::Reals(BASIS),
            Self::Aabb => Form::Reals(BOX),
            Self::Plane => Form::Reals(PLANE),
            Self::Projection => Form::Reals(COLUMNS_4D),
            Self::Color => Form::Reals(RGBA),
        }
    }

    /// The names of the numbers a value is made of, in their stored order.
    pub const fn components(self) -> &'static [&'static str] {
        match self.form() {
            Form::Reals(names) | Form::Wholes(names) => names,
            Form::Text | Form::Handle => &[],
        }
    }

    /// Which components of the starting value are one; the others are zero. A
    /// transform starts as the identity and a color starts opaque, as in the
    /// engine.
    pub const fn starts_at_one(self) -> &'static [usize] {
        match self {
            Self::Transform2D => &[0, 3],
            Self::Transform3D | Self::Basis => &[0, 4, 8],
            Self::Projection => &[0, 5, 10, 15],
            Self::Quaternion | Self::Color => &[3],
            _ => &[],
        }
    }

    /// Whether values have the total equality and order that a key needs.
    pub const fn is_key(self) -> bool {
        matches!(
            self,
            Self::StringName | Self::Vector2i | Self::Vector3i | Self::Vector4i
        )
    }
}

/// What a value of an engine type holds, in the order of its components.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Parts {
    /// The handle that names nothing: the only one that can be written.
    Nothing,
    Text(Box<str>),
    Reals(Box<[Float]>),
    Wholes(Box<[i32]>),
}

impl Parts {
    /// The parts as they are typed: `(1, 2.5)`.
    pub fn text(&self) -> String {
        let each = |held: &dyn ToString| held.to_string();
        let held: Vec<String> = match self {
            Self::Nothing => return String::from("null"),
            Self::Text(text) => return String::from(&**text),
            Self::Reals(held) => held.iter().map(|held| each(&held.get())).collect(),
            Self::Wholes(held) => held.iter().map(|held| each(held)).collect(),
        };
        ["(", &held.join(", "), ")"].concat()
    }
}

impl Builtin {
    /// The value a new declaration of this type starts with.
    pub fn start(self) -> Parts {
        let one = |at: usize| self.starts_at_one().contains(&at);
        match self.form() {
            Form::Text => Parts::Text(Box::default()),
            Form::Handle => Parts::Nothing,
            Form::Wholes(names) => Parts::Wholes(names.iter().map(|_| 0).collect()),
            Form::Reals(names) => {
                let value = |at| Float::new(if one(at) { 1.0 } else { 0.0 });
                Parts::Reals((0..names.len()).filter_map(value).collect())
            }
        }
    }

    /// Whether `parts` can be a value of this type: the right number of them,
    /// each one a number the engine can hold.
    pub fn admits(self, parts: &Parts) -> bool {
        match (self.form(), parts) {
            (Form::Text, Parts::Text(text)) => text.chars().count() <= MAX_TEXT,
            (Form::Handle, Parts::Nothing) => true,
            (Form::Wholes(names), Parts::Wholes(held)) => held.len() == names.len(),
            (Form::Reals(names), Parts::Reals(held)) => {
                held.len() == names.len() && held.iter().all(|held| held.is_single())
            }
            _ => false,
        }
    }
}
