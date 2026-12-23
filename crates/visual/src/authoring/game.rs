//! The tables of the game the compiler reads for the cores: each comes with the
//! structure whose name and fields it expects, in one undoable step.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::graph::{Element, Float, Literal};
use crate::semantic::{Content, Held, Port, Source, Structure, Table};

type Fields = [(&'static str, Literal)];

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

fn text() -> Literal {
    Literal::Text("".into())
}

fn seconds() -> Literal {
    number(0.0)
}

fn number(value: f64) -> Literal {
    Float::new(value).map_or_else(|| whole(0), Literal::Float)
}

/// A table that is there already is left as it is.
fn also(made: Result<(), StructureError>) -> Result<(), StructureError> {
    match made {
        Err(StructureError::NameTaken) => Ok(()),
        other => other,
    }
}

/// What was made, unless there was nothing to make.
fn settled(draft: Draft) -> Result<Draft, StructureError> {
    if draft.outcome.symbol.is_none() {
        return Err(StructureError::NameTaken);
    }
    Ok(draft)
}

impl Authoring {
    /// The table of items: one row is one kind of item.
    pub(super) fn create_items(&self) -> Result<Draft, StructureError> {
        let state = Literal::List {
            of: Element::Integer,
            items: Box::new([]),
        };
        let fields = [
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(0)),
            ("MaxStack", whole(1)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            ("State", state),
        ];
        let mut draft = self.draft();
        self.declare_rows(&mut draft, "Item", "Items", &fields)?;
        Ok(draft)
    }

    /// The tables of quests: the quests, and what each one asks and fails on.
    pub(super) fn create_quests(&self) -> Result<Draft, StructureError> {
        let quest = [
            ("Mode", whole(0)),
            ("Abandon", whole(1)),
            ("TimeLimit", seconds()),
            ("RepeatAfter", seconds()),
            ("Reward", text()),
        ];
        let objective = [
            ("Quest", text()),
            ("Goal", whole(0)),
            ("Name", text()),
            ("Target", whole(1)),
            ("Optional", Literal::Boolean(false)),
            ("Hidden", Literal::Boolean(false)),
        ];
        let asked = [
            ("Quest", text()),
            ("Kind", whole(0)),
            ("Name", text()),
            ("AtLeast", whole(1)),
        ];
        let mut draft = self.draft();
        also(self.declare_rows(&mut draft, "Quest", "Quests", &quest))?;
        also(self.declare_rows(&mut draft, "Objective", "Objectives", &objective))?;
        also(self.declare_rows(&mut draft, "Requirement", "Requirements", &asked))?;
        also(self.declare_rows(&mut draft, "Failure", "Failures", &asked))?;
        settled(draft)
    }

    /// The tables of the rules: what a game declares to the GAS library.
    pub(super) fn create_rules(&self) -> Result<Draft, StructureError> {
        let attribute = [
            ("Base", seconds()),
            ("Meta", Literal::Boolean(false)),
            ("Clamp", Literal::Boolean(false)),
            ("Min", seconds()),
            ("Max", seconds()),
            ("MaxAttribute", text()),
        ];
        let tag = [("Note", text())];
        let effect = [
            ("Policy", whole(0)),
            ("Duration", seconds()),
            ("Turns", whole(0)),
            ("Period", seconds()),
            ("Grants", text()),
        ];
        let change = [
            ("Effect", text()),
            ("Attribute", text()),
            ("Operation", whole(0)),
            ("Amount", seconds()),
            ("SourceAttribute", text()),
            ("Coefficient", number(1.0)),
        ];
        let mut draft = self.draft();
        also(self.declare_rows(&mut draft, "Attribute", "Attributes", &attribute))?;
        also(self.declare_rows(&mut draft, "Tag", "Tags", &tag))?;
        also(self.declare_rows(&mut draft, "Effect", "Effects", &effect))?;
        also(self.declare_rows(&mut draft, "Change", "Changes", &change))?;
        settled(draft)
    }

    /// The tables of what the game decides for the cores: the bag, the slots,
    /// what items grant, what quests pay, and the events and levels they use.
    pub(super) fn create_host(&self) -> Result<Draft, StructureError> {
        let bag = [
            ("Width", whole(8)),
            ("Height", whole(6)),
            ("MayTurn", Literal::Boolean(true)),
            ("Capacity", whole(0)),
            ("MaxItems", whole(32)),
        ];
        let kit = [
            ("Item", text()),
            ("Source", text()),
            ("Requires", text()),
            ("Tag", text()),
            ("Ability", text()),
            ("Effect", text()),
            ("Consume", text()),
        ];
        let ability = [
            ("Effect", text()),
            ("Target", whole(0)),
            ("Cost", text()),
            ("CostAmount", seconds()),
            ("Cooldown", seconds()),
            ("CooldownTurns", whole(0)),
            ("CooldownTag", text()),
            ("Cue", text()),
        ];
        let reward = [
            ("Take", text()),
            ("TakeCount", whole(1)),
            ("Give", text()),
            ("GiveCount", whole(1)),
            ("Effect", text()),
            ("Ability", text()),
            ("Event", text()),
            ("Source", text()),
        ];
        let mut draft = self.draft();
        also(self.declare_rows(&mut draft, "Bag", "Bags", &bag))?;
        also(self.declare_rows(&mut draft, "Slot", "Slots", &[("Note", text())]))?;
        also(self.declare_rows(&mut draft, "Ability", "Abilities", &ability))?;
        also(self.declare_rows(&mut draft, "Kit", "Kits", &kit))?;
        also(self.declare_rows(&mut draft, "Reward", "Rewards", &reward))?;
        also(self.declare_rows(&mut draft, "Event", "Events", &[("Tag", text())]))?;
        let level = [("Source", whole(0)), ("Name", text())];
        also(self.declare_rows(&mut draft, "Level", "Levels", &level))?;
        settled(draft)
    }

    /// A structure of this name and a table of it, unless the name is taken.
    fn declare_rows(
        &self,
        draft: &mut Draft,
        structure: &str,
        table: &str,
        fields: &Fields,
    ) -> Result<(), StructureError> {
        if draft
            .symbols
            .structures
            .iter()
            .any(|held| *held.name == *structure)
        {
            return Err(StructureError::NameTaken);
        }
        let of = draft.allocate()?;
        let mut ports = Vec::new();
        for (name, default) in fields {
            ports.push(Port {
                id: draft.allocate()?,
                name: (*name).into(),
                default: default.clone(),
            });
        }
        draft.symbols.structures.push(Structure {
            id: of,
            name: structure.into(),
            version: 1,
            fields: ports,
            source: Source::Here,
        });
        let id = draft.allocate()?;
        let name = self.free_symbol_name(table);
        let what = Held::Table(Table {
            of,
            rows: Vec::new(),
        });
        draft.symbols.contents.push(Content { id, name, what });
        draft.outcome.symbol = Some(id);
        Ok(())
    }
}
