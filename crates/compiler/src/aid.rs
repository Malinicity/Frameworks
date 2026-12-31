//! The functions of the support code that do a frequent job of a game.
//!
//! One node may take several of them: a spawned scene is created, changed by
//! what its author wrote and then added to the game.

use crate::ir::Ty;
use visual::graph::{AbilityNode, Audience, Builtin, Carried, Carrier, Moved, Severity, Space};
use visual::semantic::{Command, Holding, TrackSort};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Aid {
    Find,
    /// Create the scene without adding it to the game.
    Create,
    /// Add what was created to the game, or free it.
    Place,
    Load,
    /// Make an object of the class.
    Make,
    Slide(Space),
    Ray(Space),
    Overlap(Space),
    Line(Space),
    /// Note the time, and say how long it has been since.
    Begin,
    End,
    Warn,
    Complain,
    /// Remove what the node made of itself the last time, and begin again.
    Rebuild,
    /// It has made what it makes.
    Built,
    Animate,
    Sound,
    Change(Moved),
    Walk(Space),
    Head(Space),
    ShowValue,
    ShowText,
    Save,
    Restore,
    /// Delete the save of a file.
    Delete,
    /// The row of a table that has a name.
    Row,
    Rows,
    /// What a track is at where its timeline is.
    Sample(TrackSort, u8),
    /// Where the timeline is.
    Time,
    Steer(Command),
    Host(Carrier),
    Join(Carrier),
    Leave,
    Sender,
    Peer,
    Rules,
    Entrust,
    /// What is selected in the Godot editor.
    Selected,
    /// Plan another name for a file.
    Rename,
    /// Add a row to the report of a tool.
    Report(Severity),
    /// Ask others to run a function of an object, by its name. What the
    /// function takes comes after what is stated here.
    Send(Audience),
    /// What a node of an ability does to the world of the core, or reads of it.
    Ability(AbilityNode),
}

/// The type of a part of a node of an ability; those have no objects.
pub(crate) fn plain(carried: Carried) -> Option<Ty> {
    Some(match carried {
        Carried::Boolean => Ty::Bool,
        Carried::Integer => Ty::Int,
        Carried::Float => Ty::Float,
        Carried::Text => Ty::Text,
        Carried::Builtin(builtin) => Ty::Builtin(builtin),
        _ => return None,
    })
}

/// The data pins of the cue node that pass nothing when left alone. After what
/// the node takes, the job is told for each whether it was given.
pub(crate) const CUE_OPTIONAL: [u8; 3] = [2, 3, 5];

const fn vector(space: Space) -> Ty {
    Ty::Builtin(match space {
        Space::Plane => Builtin::Vector2,
        Space::Solid => Builtin::Vector3,
    })
}

impl Aid {
    /// What the support code calls it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Find => "find",
            Self::Create => "create",
            Self::Place => "place",
            Self::Load => "load",
            Self::Make => "make",
            Self::Slide(Space::Plane) => "slide_plane",
            Self::Slide(Space::Solid) => "stepped_solid",
            Self::Ray(Space::Plane) => "ray_plane",
            Self::Ray(Space::Solid) => "ray_solid",
            Self::Overlap(Space::Plane) => "overlap_plane",
            Self::Overlap(Space::Solid) => "overlap_solid",
            Self::Line(Space::Plane) => "line_plane",
            Self::Line(Space::Solid) => "line_solid",
            Self::Begin => "begin",
            Self::End => "end",
            Self::Warn => "warn",
            Self::Complain => "complain",
            Self::Rebuild => "rebuild",
            Self::Built => "built",
            Self::Animate => "animate",
            Self::Sound => "sound",
            Self::Change(_) => "change",
            Self::Walk(Space::Plane) => "walk_plane",
            Self::Walk(Space::Solid) => "walk_solid",
            Self::Head(Space::Plane) => "head_plane",
            Self::Head(Space::Solid) => "head_solid",
            Self::ShowValue => "show_value",
            Self::ShowText => "show_text",
            Self::Save => "save",
            Self::Restore => "restore",
            Self::Delete => "delete_save",
            Self::Row => "row",
            Self::Rows => "rows",
            Self::Sample(..) => "sample",
            Self::Time => "time",
            Self::Steer(_) => "steer",
            Self::Host(Carrier::Direct) => "host",
            Self::Host(Carrier::Web) => "host_web",
            Self::Join(Carrier::Direct) => "join",
            Self::Join(Carrier::Web) => "join_web",
            Self::Leave => "leave",
            Self::Sender => "sender",
            Self::Peer => "own_peer",
            Self::Rules => "rules",
            Self::Entrust => "entrust",
            Self::Selected => "selected",
            Self::Rename => "plan_rename",
            Self::Report(Severity::Info) => "report_info",
            Self::Report(Severity::Warning) => "report_warning",
            Self::Report(Severity::Error) => "report_error",
            Self::Send(Audience::Everyone) => "send_all",
            Self::Send(Audience::One) => "send_one",
            Self::Ability(_) => "ability",
        }
    }

    /// Whether it is told how to know the class of what it finds.
    pub const fn knows(self) -> bool {
        matches!(
            self,
            Self::Find
                | Self::Create
                | Self::Load
                | Self::Ray(_)
                | Self::Overlap(_)
                | Self::Selected
        )
    }

    /// Whether it starts something that ends by itself later.
    pub const fn starts(self) -> bool {
        matches!(
            self,
            Self::Animate | Self::Sound | Self::Change(_) | Self::Walk(_)
        )
    }

    /// Whether it is about a table or a timeline, and not about a class.
    pub const fn holds(self) -> bool {
        matches!(
            self,
            Self::Row | Self::Rows | Self::Sample(..) | Self::Time | Self::Steer(_)
        )
    }

    /// Whether it is about a structure, and not about a class.
    pub const fn writes(self) -> bool {
        matches!(self, Self::Save | Self::Restore)
    }

    /// Whether it works in the Godot editor and nowhere else.
    pub const fn is_tool(self) -> bool {
        matches!(self, Self::Selected | Self::Rename | Self::Report(_))
    }

    /// Whether it can run other code, which may free who asked for it.
    pub const fn yields(self) -> bool {
        matches!(
            self,
            Self::Create
                | Self::Place
                | Self::Load
                | Self::Slide(_)
                | Self::Rebuild
                | Self::Animate
                | Self::Sound
                | Self::Walk(_)
                | Self::Head(_)
                | Self::ShowValue
                | Self::ShowText
                | Self::Host(_)
                | Self::Join(_)
                | Self::Leave
                | Self::Send(_)
                | Self::Ability(
                    AbilityNode::Commit
                        | AbilityNode::End
                        | AbilityNode::Apply
                        | AbilityNode::Cue
                        | AbilityNode::AddCue
                        | AbilityNode::RemoveCue
                        | AbilityNode::Send
                )
        )
    }

    /// What it takes after the object that runs it, where `None` stands for
    /// that object or for one of the class it is about.
    pub fn takes(self) -> Vec<Option<Ty>> {
        let path = || Some(Ty::Builtin(Builtin::NodePath));
        let query = |space: Space| {
            let rest = [Ty::Int, Ty::Bool, Ty::Bool];
            (Some(vector(space)), rest.into_iter().map(Some))
        };
        match self {
            Self::Find => vec![None, path()],
            Self::Create | Self::Load | Self::Rebuild | Self::Built => vec![None],
            Self::Place => vec![None, None, path(), Some(Ty::Bool)],
            Self::Slide(Space::Plane) => vec![None, Some(vector(Space::Plane))],
            Self::Slide(Space::Solid) => vec![None, Some(vector(Space::Solid)), Some(Ty::Float)],
            Self::Ray(space) => {
                let (point, rest) = query(space);
                let mut all = vec![None, point.clone(), point];
                all.extend(rest);
                all
            }
            Self::Overlap(space) => {
                let (point, rest) = query(space);
                let mut all = vec![None, point, Some(Ty::Float)];
                all.extend(rest);
                all
            }
            Self::Line(space) => {
                let point = Some(vector(space));
                let color = Some(Ty::Builtin(Builtin::Color));
                let mut all = vec![None, point.clone(), point, color, Some(Ty::Float)];
                if space == Space::Plane {
                    all.push(Some(Ty::Float));
                }
                all
            }
            Self::Begin | Self::Make | Self::Rows => Vec::new(),
            Self::Row => vec![Some(Ty::Text)],
            Self::Sample(..) | Self::Time => vec![None],
            Self::Steer(command) => {
                let takes = command.takes().map(|_| Some(Ty::Float));
                [None].into_iter().chain(takes).collect()
            }
            Self::End => vec![Some(Ty::Text), Some(Ty::Int)],
            Self::Warn | Self::Complain | Self::Delete => vec![Some(Ty::Text)],
            Self::Restore => vec![Some(Ty::Text), Some(Ty::Bool)],
            Self::Animate => vec![None, Some(Ty::Text), Some(Ty::Float), Some(Ty::Bool)],
            Self::Sound | Self::Head(_) | Self::ShowValue => vec![None, Some(Ty::Float)],
            Self::Change(moved) => {
                let to = match moved {
                    Moved::Number => Ty::Float,
                    Moved::Plane => vector(Space::Plane),
                    Moved::Solid => vector(Space::Solid),
                    Moved::Color => Ty::Builtin(Builtin::Color),
                };
                vec![None, path(), Some(to), Some(Ty::Float), Some(Ty::Bool)]
            }
            Self::Walk(space) => vec![None, Some(vector(space))],
            Self::ShowText | Self::Save => vec![None, Some(Ty::Text)],
            Self::Host(Carrier::Direct) => vec![None, Some(Ty::Int), Some(Ty::Int)],
            Self::Host(Carrier::Web) => vec![None, Some(Ty::Int)],
            Self::Join(Carrier::Direct) => vec![None, Some(Ty::Text), Some(Ty::Int)],
            Self::Join(Carrier::Web) => vec![None, Some(Ty::Text)],
            Self::Send(Audience::Everyone) => vec![None, Some(Ty::Text), Some(Ty::Bool)],
            Self::Send(Audience::One) => {
                vec![None, Some(Ty::Text), Some(Ty::Bool), Some(Ty::Int)]
            }
            Self::Leave | Self::Sender | Self::Peer | Self::Rules => vec![None],
            Self::Entrust => vec![None, Some(Ty::Int), Some(Ty::Bool)],
            Self::Selected => Vec::new(),
            Self::Rename | Self::Report(_) => vec![Some(Ty::Text), Some(Ty::Text)],
            Self::Ability(node) => {
                let told = match node {
                    AbilityNode::Cue => CUE_OPTIONAL.len(),
                    _ => 0,
                };
                let takes = node.takes().iter().map(|part| plain(part.1));
                takes
                    .chain(std::iter::repeat_n(Some(Ty::Bool), told))
                    .collect()
            }
        }
    }

    /// What it gives, where `None` stands for an object of the class it is
    /// about, or a list of them.
    pub fn gives(self) -> Vec<Option<Ty>> {
        match self {
            Self::Find | Self::Create | Self::Place | Self::Load => vec![Some(Ty::Bool), None],
            Self::Slide(space) => vec![Some(vector(space)), Some(Ty::Bool), Some(Ty::Int)],
            Self::Ray(space) => {
                let point = Some(vector(space));
                vec![Some(Ty::Bool), point.clone(), point, None]
            }
            Self::Overlap(_) => vec![Some(Ty::Bool), Some(Ty::Int), None],
            Self::Begin => vec![Some(Ty::Int)],
            Self::Make | Self::Selected => vec![None],
            Self::Animate | Self::Sound | Self::Change(_) | Self::Walk(_) | Self::Save => {
                vec![Some(Ty::Bool)]
            }
            Self::Head(space) => vec![Some(vector(space)), Some(Ty::Bool)],
            Self::Delete => vec![Some(Ty::Bool), Some(Ty::Bool)],
            Self::Restore => {
                let way = Some(Ty::Bool);
                vec![way.clone(), way.clone(), way, None, Some(Ty::Int)]
            }
            Self::Row => vec![Some(Ty::Bool), None],
            Self::Rows => vec![Some(Ty::List(Box::new(Ty::Text)))],
            Self::Time => vec![Some(Ty::Float)],
            Self::Host(_) | Self::Join(_) | Self::Rules | Self::Send(_) => vec![Some(Ty::Bool)],
            Self::Sender | Self::Peer => vec![Some(Ty::Int)],
            Self::Sample(sort, _) => match sort {
                TrackSort::Event => Vec::new(),
                TrackSort::Float => vec![Some(Ty::Float)],
                TrackSort::Plane => vec![Some(vector(Space::Plane))],
                TrackSort::Solid => vec![Some(vector(Space::Solid))],
                TrackSort::Color => vec![Some(Ty::Builtin(Builtin::Color))],
            },
            Self::Ability(AbilityNode::Commit | AbilityNode::Apply) => vec![Some(Ty::Bool)],
            Self::Ability(node) => node.gives().iter().map(|part| plain(part.1)).collect(),
            Self::Steer(_)
            | Self::Line(_)
            | Self::ShowValue
            | Self::ShowText
            | Self::Leave
            | Self::Entrust
            | Self::Rename
            | Self::Report(_)
            | Self::End
            | Self::Warn
            | Self::Complain
            | Self::Rebuild
            | Self::Built => Vec::new(),
        }
    }

    /// Whether `ty` is what stands for an object in what it takes or gives.
    pub fn refers(self, ty: &Ty) -> bool {
        match self {
            Self::Create => matches!(ty, Ty::Stored(_) | Ty::Object(..)),
            Self::Load => matches!(ty, Ty::Stored(_) | Ty::Object(_, Holding::Counted)),
            Self::Overlap(_) | Self::Selected => match ty {
                Ty::List(of) => matches!(**of, Ty::Object(_, Holding::Identity)),
                _ => matches!(ty, Ty::Object(..)),
            },
            Self::Save | Self::Restore | Self::Row => matches!(ty, Ty::Struct(_)),
            _ => matches!(ty, Ty::Object(..)),
        }
    }
}
