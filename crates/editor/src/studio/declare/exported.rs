//! What the Inspector changes of a member that Godot shows.

use crate::studio::Studio;
use visual::authoring::Refactor;
use visual::graph::{Float, SymbolId};
use visual::semantic::{Exported, Hint};

/// A part of an export that is typed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Name,
    Min,
    Max,
    Step,
    Suffix,
    /// The filter of a file or the names of flags.
    Detail,
    Group,
    Subgroup,
    Help,
}

#[derive(Clone, Debug)]
pub enum Change {
    Shown(bool),
    Hint(Hint),
    Below(bool),
    Above(bool),
    Getter(Option<SymbolId>),
    Setter(Option<SymbolId>),
    Typed(Part, String),
    Commit(Part),
}

const NOT_A_NUMBER: &str = "Write a number";

/// `part` of `export` as it is typed.
pub fn text_of(export: &Exported, part: Part) -> String {
    let optional = |held: &Option<Box<str>>| held.as_deref().map_or("", |text| text).to_owned();
    match (part, &export.hint) {
        (Part::Name, _) => export.name.to_string(),
        (Part::Group, _) => optional(&export.group),
        (Part::Subgroup, _) => optional(&export.subgroup),
        (Part::Help, _) => export.help.to_string(),
        (Part::Min, Hint::Range(range)) => range.min.get().to_string(),
        (Part::Max, Hint::Range(range)) => range.max.get().to_string(),
        (Part::Step, Hint::Range(range)) => range.step.get().to_string(),
        (Part::Suffix, Hint::Range(range)) => range.suffix.to_string(),
        (Part::Detail, Hint::File(text)) => text.to_string(),
        (Part::Detail, Hint::Flags(names)) => names.join(", "),
        _ => String::new(),
    }
}

fn set(export: &mut Exported, part: Part, typed: &str) -> Result<(), &'static str> {
    let typed = typed.trim();
    let some = || (!typed.is_empty()).then(|| Box::from(typed));
    let number = || {
        let held = typed.parse().ok().and_then(Float::new);
        held.ok_or(NOT_A_NUMBER)
    };
    match (part, &mut export.hint) {
        (Part::Name, _) => export.name = typed.into(),
        (Part::Group, _) => {
            export.group = some();
            if export.group.is_none() {
                export.subgroup = None;
            }
        }
        (Part::Subgroup, _) => export.subgroup = some(),
        (Part::Help, _) => export.help = typed.into(),
        (Part::Min, Hint::Range(range)) => range.min = number()?,
        (Part::Max, Hint::Range(range)) => range.max = number()?,
        (Part::Step, Hint::Range(range)) => range.step = number()?,
        (Part::Suffix, Hint::Range(range)) => range.suffix = typed.into(),
        (Part::Detail, Hint::File(text)) => *text = typed.into(),
        (Part::Detail, Hint::Flags(names)) => {
            let each = typed.split(',').map(str::trim);
            *names = each
                .filter(|name| !name.is_empty())
                .map(Box::from)
                .collect();
        }
        _ => {}
    }
    Ok(())
}

impl Studio {
    /// Change how Godot shows the inspected member.
    pub(super) fn export(&mut self, change: Change) {
        if let Change::Typed(part, text) = change {
            self.declarations.export = Some((part, text));
            return;
        }
        let Some((id, variable)) = self.declarations.selected().and_then(|id| {
            let authoring = self.workspace.document()?.authoring();
            Some((id, authoring.symbols().variable(id)?))
        }) else {
            return;
        };
        let mut export = variable.export.clone();
        match change {
            Change::Shown(true) => export = Some(Box::new(Exported::named(&variable.name))),
            Change::Shown(false) => export = None,
            change => {
                let Some(held) = &mut export else {
                    return;
                };
                match (change, &mut held.hint) {
                    (Change::Hint(hint), _) => held.hint = hint,
                    (Change::Below(open), Hint::Range(range)) => range.below = open,
                    (Change::Above(open), Hint::Range(range)) => range.above = open,
                    (Change::Getter(id), _) => held.accessors.get = id,
                    (Change::Setter(id), _) => held.accessors.set = id,
                    (Change::Commit(part), _) => {
                        let typed = self.declarations.export.take();
                        let typed = typed.filter(|(held, _)| *held == part);
                        let Some((_, text)) = typed else {
                            return;
                        };
                        if let Err(why) = set(held, part, &text) {
                            return self.refuse(why);
                        }
                    }
                    _ => return,
                }
            }
        }
        self.refactor(
            &Refactor::SetExport { id, export },
            "Godot property changed",
        );
    }
}
