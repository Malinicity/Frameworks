//! The fields of the panel and the edit each button asks for.

use super::{Msg, State, Tree};
use builder::SceneEdit;

const NO_NODE: &str = "Choose a scene and a node first";
const NO_CLASS: &str = "Write the class of the new node, such as Node2D or Button";
const SAME_NAME: &str = "The node is already called that";
const NO_VALUE: &str = "Write at least one value to change";
const NO_NEW_CLASS: &str = "Write the class the node is to be of, such as Sprite2D";
const SAME_CLASS: &str = "The node is already of that class";
const NO_SOURCE: &str = "Write the path of the player to copy the clips from";
const NO_NAMES: &str = "Write the clip and its new name";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Rename,
    /// The name of a new child.
    Child,
    /// The class of a new child.
    Class,
    Position,
    Rotation,
    Scale,
    Skew,
    /// The class the chosen node is to be of.
    Retype,
    /// The player clips are copied from.
    Source,
    Clip,
    /// The new name of a clip.
    Renamed,
    Length,
    /// The node a track moves.
    Track,
    Bone,
    Property,
    /// A method the track calls, instead of a property it moves.
    Method,
    Keys,
}

/// Which kind of node the transform fields are of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Space {
    Two,
    Three,
}

#[derive(Clone, Debug, Default)]
pub struct Typed {
    pub rename: String,
    pub child: String,
    pub class: String,
    pub position: String,
    /// In degrees, as the inspector of Godot shows it.
    pub rotation: String,
    pub scale: String,
    pub skew: String,
    pub retype: String,
    pub source: String,
    pub clip: String,
    pub renamed: String,
    pub length: String,
    pub track: String,
    pub bone: String,
    pub property: String,
    pub method: String,
    pub keys: String,
}

impl Typed {
    pub(super) fn set(&mut self, field: Field, text: String) {
        let held = match field {
            Field::Rename => &mut self.rename,
            Field::Child => &mut self.child,
            Field::Class => &mut self.class,
            Field::Position => &mut self.position,
            Field::Rotation => &mut self.rotation,
            Field::Scale => &mut self.scale,
            Field::Skew => &mut self.skew,
            Field::Retype => &mut self.retype,
            Field::Source => &mut self.source,
            Field::Clip => &mut self.clip,
            Field::Renamed => &mut self.renamed,
            Field::Length => &mut self.length,
            Field::Track => &mut self.track,
            Field::Bone => &mut self.bone,
            Field::Property => &mut self.property,
            Field::Method => &mut self.method,
            Field::Keys => &mut self.keys,
        };
        *held = text;
    }
}

/// The `N` numbers written in `text`, apart by commas; nothing when it is empty.
fn numbers<const N: usize>(text: &str, what: &str) -> Result<Option<[f64; N]>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let read = text.split(',').map(|part| part.trim().parse::<f64>());
    let read: Option<Vec<f64>> = read.map(Result::ok).collect();
    let finite = read.filter(|held| held.iter().all(|held| held.is_finite()));
    let held = finite.and_then(|held| <[f64; N]>::try_from(held).ok());
    held.map(Some).ok_or_else(|| {
        let count = match N {
            1 => "one number",
            2 => "two numbers apart by a comma",
            _ => "three numbers apart by commas",
        };
        ["Write ", what, " as ", count].concat()
    })
}

/// The name of the file of `scene`, which its instance is called unless another is written.
fn stem(scene: &str) -> &str {
    let name = scene.rsplit('/').next().map_or(scene, |name| name);
    name.split_once('.').map_or(name, |(stem, _)| stem)
}

/// The nodes `at` can be moved under: all that this scene writes but itself, what it holds, and
/// the one it is under already.
pub fn parents(tree: &Tree, at: usize) -> Vec<usize> {
    let Some(parent) = tree.node(at).and_then(|node| node.parent) else {
        return Vec::new();
    };
    let rows = tree.rows().into_iter().map(|(held, _)| held);
    rows.filter(|held| *held != parent && !tree.holds(at, *held))
        .filter(|held| {
            let node = tree.node(*held);
            node.is_some_and(|node| node.origin != super::Origin::Within)
        })
        .collect()
}

impl State {
    /// The space the transform fields are of: the chosen one, or what the class says.
    pub fn space(&self) -> Space {
        if let Some(chosen) = self.space {
            return chosen;
        }
        let node = self.chosen().and_then(|at| self.tree.node(at));
        if node.is_some_and(|node| node.class.ends_with("3D")) {
            Space::Three
        } else {
            Space::Two
        }
    }

    fn transform(&self, node: String) -> Result<SceneEdit, String> {
        let typed = &self.typed;
        let radians = f64::to_radians;
        let (edit, empty) = match self.space() {
            Space::Two => {
                let position = numbers::<2>(&typed.position, "the position")?;
                let rotation = numbers::<1>(&typed.rotation, "the rotation")?;
                let rotation = rotation.map(|[held]| radians(held));
                let scale = numbers::<2>(&typed.scale, "the scale")?;
                let skew = numbers::<1>(&typed.skew, "the skew")?;
                let skew = skew.map(|[held]| radians(held));
                let empty =
                    position.is_none() && rotation.is_none() && scale.is_none() && skew.is_none();
                let edit = SceneEdit::Transform2D {
                    node,
                    position,
                    rotation,
                    scale,
                    skew,
                };
                (edit, empty)
            }
            Space::Three => {
                let position = numbers::<3>(&typed.position, "the position")?;
                let rotation = numbers::<3>(&typed.rotation, "the rotation")?;
                let rotation = rotation.map(|held| held.map(radians));
                let scale = numbers::<3>(&typed.scale, "the scale")?;
                let empty = position.is_none() && rotation.is_none() && scale.is_none();
                let edit = SceneEdit::Transform3D {
                    node,
                    position,
                    rotation,
                    scale,
                };
                (edit, empty)
            }
        };
        if empty {
            return Err(NO_VALUE.to_owned());
        }
        Ok(edit)
    }

    /// The edit a button stands for, with what is chosen and typed.
    pub(super) fn asked(&self, message: Msg) -> Result<Option<SceneEdit>, String> {
        let Some(at) = self.chosen() else {
            return Err(NO_NODE.to_owned());
        };
        let node = self.tree.path(at);
        let typed = self.typed.child.trim();
        let edit = match message {
            Msg::Add => {
                let class = self.typed.class.trim();
                if class.is_empty() {
                    return Err(NO_CLASS.to_owned());
                }
                let name = if typed.is_empty() { class } else { typed };
                SceneEdit::Add {
                    parent: node,
                    name: name.to_owned(),
                    class: class.to_owned(),
                }
            }
            Msg::Instance(scene) => {
                let name = if typed.is_empty() {
                    stem(&scene)
                } else {
                    typed
                };
                SceneEdit::Instance {
                    parent: node,
                    name: name.to_owned(),
                    scene,
                }
            }
            Msg::Remove => SceneEdit::Remove { node },
            Msg::Bake => SceneEdit::BakeNavigation {
                node,
                outline: None,
            },
            Msg::Rename => {
                let name = self.typed.rename.trim().to_owned();
                if self.tree.node(at).is_some_and(|held| held.name == name) {
                    return Err(SAME_NAME.to_owned());
                }
                SceneEdit::Rename { node, name }
            }
            Msg::Reparent(parent) => SceneEdit::Reparent { node, parent },
            Msg::Shift(up) => {
                let Some((index, count)) = self.tree.standing(at) else {
                    return Ok(None);
                };
                let index = if up {
                    index.checked_sub(1)
                } else {
                    index.checked_add(1).filter(|index| *index < count)
                };
                return Ok(index.map(|index| SceneEdit::Reorder { node, index }));
            }
            Msg::Transform => self.transform(node)?,
            Msg::Retype => {
                let class = self.typed.retype.trim();
                if class.is_empty() {
                    return Err(NO_NEW_CLASS.to_owned());
                }
                if self.tree.node(at).is_some_and(|held| held.class == class) {
                    return Err(SAME_CLASS.to_owned());
                }
                SceneEdit::ChangeClass {
                    node,
                    class: class.to_owned(),
                }
            }
            Msg::MakeLocal => SceneEdit::MakeLocal { node },
            Msg::ClearInheritance => SceneEdit::ClearInheritance,
            Msg::CopyClips => {
                let from = self.typed.source.trim();
                if from.is_empty() {
                    return Err(NO_SOURCE.to_owned());
                }
                SceneEdit::CopyAnimations {
                    from: from.to_owned(),
                    node,
                }
            }
            Msg::RenameClip => {
                let animation = self.typed.clip.trim();
                let name = self.typed.renamed.trim();
                if animation.is_empty() || name.is_empty() {
                    return Err(NO_NAMES.to_owned());
                }
                SceneEdit::RenameAnimation {
                    node,
                    animation: animation.to_owned(),
                    name: name.to_owned(),
                }
            }
            Msg::Key => self.keyed(node)?,
            _ => return Ok(None),
        };
        Ok(Some(edit))
    }
}
