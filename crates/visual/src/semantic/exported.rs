//! Members that Godot shows in its Inspector and keeps in scenes.

use super::{Purity, Scope, SymbolError, Symbols, Variable, valid_identifier};
use crate::document::same_name;
use crate::graph::{Builtin, DataType, Float, SymbolId};

/// How many names a set of flags may have: one for each bit a number has
/// without its sign.
pub const MAX_FLAGS: usize = 63;

/// The longest text an export may carry in any of its parts.
const MAX_TEXT: usize = 1024;

/// The numbers a member admits in the Inspector.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Range {
    pub min: Float,
    pub max: Float,
    pub step: Float,
    /// Shown after the number, such as `px`.
    pub suffix: Box<str>,
    /// Whether numbers under `min` can still be typed.
    pub below: bool,
    /// Whether numbers over `max` can still be typed.
    pub above: bool,
}

/// The layers of the project a set of bits stands for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layers {
    Render2d,
    Physics2d,
    Navigation2d,
    Render3d,
    Physics3d,
    Navigation3d,
}

impl Layers {
    pub const ALL: [Self; 6] = [
        Self::Render2d,
        Self::Physics2d,
        Self::Navigation2d,
        Self::Render3d,
        Self::Physics3d,
        Self::Navigation3d,
    ];

    /// How a document writes it.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Render2d => "render-2d",
            Self::Physics2d => "physics-2d",
            Self::Navigation2d => "navigation-2d",
            Self::Render3d => "render-3d",
            Self::Physics3d => "physics-3d",
            Self::Navigation3d => "navigation-3d",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Render2d => "2D render layers",
            Self::Physics2d => "2D physics layers",
            Self::Navigation2d => "2D navigation layers",
            Self::Render3d => "3D render layers",
            Self::Physics3d => "3D physics layers",
            Self::Navigation3d => "3D navigation layers",
        }
    }
}

/// How the Inspector edits a member, beyond what its type says.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Hint {
    #[default]
    None,
    Range(Range),
    /// Text of several lines.
    Multiline,
    /// A file of the project, of the kinds the filter admits: `*.png,*.jpg`.
    File(Box<str>),
    Folder,
    Layers(Layers),
    /// Bits with a name each, the lowest first.
    Flags(Vec<Box<str>>),
    Easing,
}

impl Hint {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::None => "Plain",
            Self::Range(_) => "Range",
            Self::Multiline => "Several lines",
            Self::File(_) => "Project file",
            Self::Folder => "Project folder",
            Self::Layers(held) => held.label(),
            Self::Flags(_) => "Flags",
            Self::Easing => "Easing curve",
        }
    }

    /// Whether a member of type `ty` can be edited this way.
    pub fn fits(&self, ty: DataType) -> bool {
        // What holds for a value holds for a list of them.
        let held = match ty {
            DataType::List(of) => of.ty(),
            other => other,
        };
        match self {
            Self::None => true,
            Self::Range(_) => matches!(held, DataType::Integer | DataType::Float),
            Self::Multiline | Self::File(_) | Self::Folder => ty == DataType::Text,
            Self::Layers(_) | Self::Flags(_) => ty == DataType::Integer,
            Self::Easing => ty == DataType::Float,
        }
    }

    /// The ways a member of type `ty` can be edited, each as it starts.
    pub fn offered(ty: DataType) -> Vec<Self> {
        let range = |max: f64, step: f64| {
            Some(Self::Range(Range {
                min: Float::new(0.0)?,
                max: Float::new(max)?,
                step: Float::new(step)?,
                suffix: Box::default(),
                below: false,
                above: false,
            }))
        };
        let whole = ty == DataType::Integer;
        let mut all = Vec::from([Self::None]);
        all.extend(range(100.0, if whole { 1.0 } else { 0.01 }));
        all.extend([
            Self::Multiline,
            Self::File(Box::default()),
            Self::Folder,
            Self::Flags(Vec::from(["First".into()])),
            Self::Easing,
        ]);
        all.extend(Layers::ALL.map(Self::Layers));
        all.retain(|hint| hint.fits(ty));
        all
    }

    fn is_sound(&self) -> bool {
        let short =
            |text: &str| text.chars().count() <= MAX_TEXT && !text.chars().any(char::is_control);
        match self {
            Self::Range(range) => {
                let (min, max) = (range.min.get(), range.max.get());
                min < max && range.step.get() > 0.0 && short(&range.suffix)
            }
            Self::File(text) => short(text),
            Self::Flags(names) => {
                let sound = names.iter().enumerate().all(|(at, name)| {
                    let earlier = names.iter().take(at);
                    valid_identifier(name) && !earlier.into_iter().any(|held| held == name)
                });
                sound && !names.is_empty() && names.len() <= MAX_FLAGS
            }
            _ => true,
        }
    }
}

/// The functions of the class that read and write a member for Godot, where
/// it is not read and written as it is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Accessors {
    pub get: Option<SymbolId>,
    pub set: Option<SymbolId>,
}

/// How a member of a class is shown by Godot.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Exported {
    /// What Godot calls it and scenes store it by. It stays when the member
    /// is renamed, so that they keep working.
    pub name: Box<str>,
    pub hint: Hint,
    pub group: Option<Box<str>>,
    pub subgroup: Option<Box<str>>,
    pub help: Box<str>,
    pub accessors: Accessors,
}

impl Exported {
    /// The export of a member as it starts.
    pub fn named(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}

impl Symbols {
    /// Whether Godot can show and keep a value of type `ty`.
    pub fn is_exportable(&self, ty: DataType) -> bool {
        match ty {
            DataType::List(of) => self.is_exportable_part(of.ty()),
            DataType::Map(by, of) => {
                self.is_exportable_part(by.ty()) && self.is_exportable_part(of.ty())
            }
            other => self.is_exportable_value(other),
        }
    }

    fn is_exportable_part(&self, ty: DataType) -> bool {
        !matches!(ty, DataType::List(_) | DataType::Map(..)) && self.is_exportable_value(ty)
    }

    fn is_exportable_value(&self, ty: DataType) -> bool {
        match ty {
            DataType::Integer | DataType::Float | DataType::Boolean | DataType::Text => true,
            DataType::Stored(_) => true,
            DataType::Enum(id) => self.enumeration(id).is_some(),
            DataType::Builtin(of) => !matches!(of, Builtin::Rid | Builtin::Callable),
            // Godot keeps in a scene its nodes and the resources they use.
            DataType::Object(id) => {
                let lineage = self.engine_lineage(id);
                lineage
                    .iter()
                    .any(|name| matches!(*name, "Node" | "Resource"))
            }
            _ => false,
        }
    }

    /// The members of `class` that Godot shows, in the order they are
    /// declared.
    pub fn exports(&self, class: SymbolId) -> impl Iterator<Item = (&Variable, &Exported)> {
        let own = self.variables.iter();
        let own = own.filter(move |held| held.scope == Scope::Class(class));
        own.filter_map(|held| Some((held, held.export.as_deref()?)))
    }

    /// Whether `accessors` read and write a member of type `ty` of `class`.
    pub fn serves(&self, class: SymbolId, accessors: Accessors, ty: DataType) -> bool {
        let types = |ports: &[super::Port]| ports.iter().map(super::Port::ty).collect::<Vec<_>>();
        let owned = |id: SymbolId| self.function(id).filter(|held| held.owner == Some(class));
        let reads = accessors.get.is_none_or(|id| {
            owned(id).is_some_and(|held| {
                held.inputs.is_empty()
                    && types(&held.outputs) == [ty]
                    && held.purity == Purity::Pure
            })
        });
        let writes = accessors.set.is_none_or(|id| {
            owned(id).is_some_and(|held| {
                held.outputs.is_empty()
                    && types(&held.inputs) == [ty]
                    && held.purity == Purity::Impure
            })
        });
        reads && writes
    }

    pub(super) fn admit_exports(&self) -> Result<(), SymbolError> {
        for variable in &self.variables {
            let Some(export) = variable.export.as_deref() else {
                continue;
            };
            let Scope::Class(class) = variable.scope else {
                return Err(SymbolError::InvalidExport);
            };
            let short = |text: &str| text.chars().count() <= MAX_TEXT && !text.contains('\0');
            let titles = export.group.iter().chain(&export.subgroup);
            let titled = { titles }.all(|text| !text.trim().is_empty() && short(text));
            let orphan = export.subgroup.is_some() && export.group.is_none();
            let sound = valid_identifier(&export.name)
                && export.hint.is_sound()
                && short(&export.help)
                && titled
                && !orphan;
            if !sound || !export.hint.fits(variable.ty()) {
                return Err(SymbolError::InvalidExport);
            }
            let lineage: Vec<SymbolId> = self.lineage(class).collect();
            let held = lineage.iter().flat_map(|step| self.exports(*step));
            let same = |other: &&(&Variable, &Exported)| {
                other.0.id != variable.id && same_name(&other.1.name, &export.name)
            };
            if held.into_iter().any(|other| same(&&other)) {
                return Err(SymbolError::NameTaken);
            }
        }
        Ok(())
    }
}
