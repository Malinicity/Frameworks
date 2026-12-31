//! The tables of the game the compiler reads for the cores: each comes with the
//! structure whose name and fields it expects, in one undoable step. This is the one
//! statement of those fields: a new table is made of them, and an older one is given
//! those it lacks.

use super::plan::Draft;
use super::{Authoring, PortDraft, StructureError};
use crate::graph::{Element, Float, Literal, SymbolId};
use crate::semantic::{Content, Held, Port, Source, Structure, Table};

/// What the cell of a new column holds.
#[derive(Clone, Copy)]
enum Start {
    Whole(i64),
    Number(f64),
    Flag(bool),
    Text(&'static str),
    /// A list of whole numbers, empty.
    Wholes,
    /// A list of numbers, empty.
    Numbers,
}

const EMPTY: Start = Start::Text("");
const ZERO: Start = Start::Whole(0);
const ONE: Start = Start::Whole(1);
const NONE: Start = Start::Number(0.0);

impl Start {
    fn value(self) -> Literal {
        match self {
            Self::Whole(value) => Literal::Integer(value),
            // Every number written here is finite.
            Self::Number(value) => Float::new(value).map_or(Literal::Integer(0), Literal::Float),
            Self::Flag(value) => Literal::Boolean(value),
            Self::Text(value) => Literal::Text(value.into()),
            Self::Wholes => Literal::List {
                of: Element::Integer,
                items: Box::new([]),
            },
            Self::Numbers => Literal::List {
                of: Element::Float,
                items: Box::new([]),
            },
        }
    }
}

/// A table of the game.
struct Shape {
    /// The name of its structure, by which the compiler reads it.
    structure: &'static str,
    table: &'static str,
    fields: &'static [(&'static str, Start)],
}

const fn shape(
    structure: &'static str,
    table: &'static str,
    fields: &'static [(&'static str, Start)],
) -> Shape {
    Shape {
        structure,
        table,
        fields,
    }
}

/// One row is one kind of item.
const ITEMS: [Shape; 1] = [shape(
    "Item",
    "Items",
    &[
        ("Width", ONE),
        ("Height", ONE),
        ("Mass", ZERO),
        ("MaxStack", ONE),
        ("Slots", ZERO),
        ("Fills", ZERO),
        ("State", Start::Wholes),
        ("Icon", EMPTY),
    ],
)];

const ASKED: &[(&str, Start)] = &[
    ("Quest", EMPTY),
    ("Kind", ZERO),
    ("Name", EMPTY),
    ("AtLeast", ONE),
];

/// The quests, and what each one asks and fails on.
const QUESTS: [Shape; 4] = [
    shape(
        "Quest",
        "Quests",
        &[
            ("Mode", ZERO),
            ("Abandon", ONE),
            ("TimeLimit", NONE),
            ("RepeatAfter", NONE),
            ("Reward", EMPTY),
            ("Title", EMPTY),
            ("Description", EMPTY),
        ],
    ),
    shape(
        "Objective",
        "Objectives",
        &[
            ("Quest", EMPTY),
            ("Goal", ZERO),
            ("Name", EMPTY),
            ("Target", ONE),
            ("Optional", Start::Flag(false)),
            ("Hidden", Start::Flag(false)),
            ("Text", EMPTY),
        ],
    ),
    shape("Requirement", "Requirements", ASKED),
    shape("Failure", "Failures", ASKED),
];

/// What a game declares to the GAS library.
const RULES: [Shape; 8] = [
    shape(
        "Attribute",
        "Attributes",
        &[
            ("Base", NONE),
            ("Meta", Start::Flag(false)),
            ("Clamp", Start::Flag(false)),
            ("Min", NONE),
            ("Max", NONE),
            ("MaxAttribute", EMPTY),
        ],
    ),
    shape("Tag", "Tags", &[("Note", EMPTY)]),
    shape(
        "Effect",
        "Effects",
        &[
            ("Policy", ZERO),
            ("Duration", NONE),
            ("DurationCaller", EMPTY),
            ("Turns", ZERO),
            ("Period", NONE),
            ("Grants", EMPTY),
            ("Stacking", ZERO),
            ("StackLimit", ZERO),
            ("StackMagnitude", Start::Flag(true)),
            ("RefreshDuration", Start::Flag(false)),
            ("ResetPeriod", Start::Flag(false)),
            ("Expiration", ZERO),
            ("DenyOverflow", Start::Flag(false)),
            ("ClearOnOverflow", Start::Flag(false)),
            ("Overflow", EMPTY),
            ("Chance", Start::Number(1.0)),
            ("Execution", EMPTY),
        ],
    ),
    shape(
        "EffectTag",
        "EffectTags",
        &[("Effect", EMPTY), ("Role", EMPTY), ("Tag", EMPTY)],
    ),
    shape(
        "EffectGrant",
        "EffectGrants",
        &[("Effect", EMPTY), ("Ability", EMPTY)],
    ),
    shape(
        "EffectCue",
        "EffectCues",
        &[("Effect", EMPTY), ("Tag", EMPTY)],
    ),
    shape("Cue", "Cues", &[("Tag", EMPTY), ("Scene", EMPTY)]),
    // Last, so that creating the tables of the rules leaves this one open.
    shape(
        "Change",
        "Changes",
        &[
            ("Effect", EMPTY),
            ("Attribute", EMPTY),
            ("Operation", ZERO),
            ("Amount", NONE),
            ("SourceAttribute", EMPTY),
            ("Coefficient", Start::Number(1.0)),
            ("Caller", EMPTY),
            ("Calculation", EMPTY),
        ],
    ),
];

/// What the game decides for the cores: the bag, the slots, what items grant, what
/// quests pay, and the events and levels they use.
const HOST: [Shape; 9] = [
    shape(
        "Bag",
        "Bags",
        &[
            ("Width", Start::Whole(8)),
            ("Height", Start::Whole(6)),
            ("MayTurn", Start::Flag(true)),
            ("Capacity", ZERO),
            ("MaxItems", Start::Whole(32)),
        ],
    ),
    shape("Slot", "Slots", &[("Note", EMPTY)]),
    shape(
        "Ability",
        "Abilities",
        &[
            ("Effect", EMPTY),
            ("Target", ZERO),
            ("Cost", EMPTY),
            ("CostAmount", NONE),
            ("CostByLevel", Start::Numbers),
            ("Cooldown", NONE),
            ("CooldownByLevel", Start::Numbers),
            ("CooldownTurns", ZERO),
            ("CooldownTag", EMPTY),
            ("Cue", EMPTY),
            ("Tags", EMPTY),
            ("ActivationRequired", EMPTY),
            ("ActivationBlocked", EMPTY),
            ("Graph", EMPTY),
            ("Triggers", EMPTY),
            ("Activation", ZERO),
            ("NetExecution", ZERO),
        ],
    ),
    shape(
        "Kit",
        "Kits",
        &[
            ("Item", EMPTY),
            ("Source", EMPTY),
            ("Requires", EMPTY),
            ("Tag", EMPTY),
            ("Ability", EMPTY),
            ("Effect", EMPTY),
            ("Consume", EMPTY),
            ("ConsumeAbility", EMPTY),
            ("StateTags", EMPTY),
        ],
    ),
    shape(
        "Reward",
        "Rewards",
        &[
            ("Take", EMPTY),
            ("TakeCount", ONE),
            ("Give", EMPTY),
            ("GiveCount", ONE),
            ("Effect", EMPTY),
            ("Ability", EMPTY),
            ("Event", EMPTY),
            ("Source", EMPTY),
        ],
    ),
    shape(
        "RewardItem",
        "RewardItems",
        &[
            ("Reward", EMPTY),
            ("Side", Start::Text("Give")),
            ("Item", EMPTY),
            ("Count", ONE),
        ],
    ),
    shape("Event", "Events", &[("Tag", EMPTY)]),
    shape("Level", "Levels", &[("Source", ZERO), ("Name", EMPTY)]),
    shape(
        "Moved",
        "Moves",
        &[
            ("Class", Start::Text("Item")),
            ("Old", EMPTY),
            ("New", EMPTY),
        ],
    ),
];

/// The columns the table of `structure` is made with and does not have.
fn lacking(structure: &Structure) -> impl Iterator<Item = (&'static str, Start)> {
    let shapes = ITEMS.iter().chain(&QUESTS).chain(&RULES).chain(&HOST);
    let found = { shapes }.find(|shape| *structure.name == *shape.structure);
    let fields = found.map_or(&[][..], |shape| shape.fields);
    let held = |name: &str| structure.fields.iter().any(|port| *port.name == *name);
    { fields.iter().copied() }.filter(move |(name, _)| !held(name))
}

impl Authoring {
    /// The table of items.
    pub(super) fn create_items(&self) -> Result<Draft, StructureError> {
        self.create_tables(&ITEMS)
    }

    /// The tables of quests.
    pub(super) fn create_quests(&self) -> Result<Draft, StructureError> {
        self.create_tables(&QUESTS)
    }

    /// The tables of the rules.
    pub(super) fn create_rules(&self) -> Result<Draft, StructureError> {
        self.create_tables(&RULES)
    }

    /// The tables of what the game decides for the cores.
    pub(super) fn create_host(&self) -> Result<Draft, StructureError> {
        self.create_tables(&HOST)
    }

    /// Whether the structure `id`, declared here, is that of a table of the game
    /// made before some of its columns.
    pub fn lacks_fields(&self, id: SymbolId) -> bool {
        let structure = self.symbols.structure(id);
        let own = structure.filter(|_| !self.symbols.is_foreign(id));
        own.is_some_and(|structure| lacking(structure).next().is_some())
    }

    /// Give the structure `id` the columns it lacks, each with the value a new
    /// table gives it.
    pub(super) fn complete_fields(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let structure = self.symbols.structure(id);
        let structure = structure.ok_or(StructureError::MissingSymbol)?;
        let kept = structure.fields.iter().map(|port| PortDraft {
            id: Some(port.id),
            name: port.name.to_string(),
            default: port.default.clone(),
        });
        let added = lacking(structure).map(|(name, start)| PortDraft {
            id: None,
            name: String::from(name),
            default: start.value(),
        });
        let fields: Vec<PortDraft> = kept.chain(added).collect();
        self.set_fields(id, &fields)
    }

    /// Each table with its structure; one whose name is taken is left as it is.
    fn create_tables(&self, shapes: &[Shape]) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        for shape in shapes {
            self.declare_rows(&mut draft, shape)?;
        }
        if draft.outcome.symbol.is_none() {
            return Err(StructureError::NameTaken);
        }
        Ok(draft)
    }

    /// A structure of this name and a table of it, unless the name is taken.
    fn declare_rows(&self, draft: &mut Draft, shape: &Shape) -> Result<(), StructureError> {
        if draft
            .symbols
            .structures
            .iter()
            .any(|held| *held.name == *shape.structure)
        {
            return Ok(());
        }
        let of = draft.allocate()?;
        let mut ports = Vec::new();
        for (name, start) in shape.fields {
            ports.push(Port {
                id: draft.allocate()?,
                name: (*name).into(),
                default: start.value(),
            });
        }
        draft.symbols.structures.push(Structure {
            id: of,
            name: shape.structure.into(),
            version: 1,
            fields: ports,
            row_links: Vec::new(),
            source: Source::Here,
        });
        let id = draft.allocate()?;
        let name = self.free_symbol_name(shape.table);
        let what = Held::Table(Table {
            of,
            rows: Vec::new(),
            source: Source::Here,
        });
        draft.symbols.contents.push(Content { id, name, what });
        draft.outcome.symbol = Some(id);
        Ok(())
    }
}
