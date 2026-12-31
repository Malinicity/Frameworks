//! The relations of the tables of a game, column by column.

use super::{CalculationRole, Choice, Link, Names, Relation, Target};

const fn link(to: Target, lacks: &'static str) -> Link {
    Link {
        to,
        lacks,
        by_hand: false,
        needed: false,
    }
}

const fn row(table: &'static str, lacks: &'static str) -> Link {
    link(Target::Row(table), lacks)
}

const fn one(of: &'static str, field: &'static str, names: Link) -> Relation {
    let names = Names::One(names);
    Relation { of, field, names }
}

const fn several(of: &'static str, field: &'static str, names: Link) -> Relation {
    let names = Names::Several(names);
    Relation { of, field, names }
}

const fn chosen(
    of: &'static str,
    field: &'static str,
    by: &'static str,
    choices: &'static [(Choice, Link)],
) -> Relation {
    let names = Names::Chosen(by, choices);
    Relation { of, field, names }
}

const QUEST: Link = row(
    "Quest",
    "A row names a quest that is not in the table of quests.",
);
const EVENT: Link = row(
    "Event",
    "A quest names an event that is not in the table of events.",
)
.by_hand();
const LEVEL: Link = row(
    "Level",
    "A quest names a level that is not in the table of levels.",
)
.by_hand();
const KIT_TAG: Link = row("Tag", "A kit names a tag that is not in the table of tags.").by_hand();
const KIT_EFFECT: Link = row(
    "Effect",
    "A kit names an effect that is not in the table of effects.",
)
.by_hand();
const REWARD_ITEM: Link = row(
    "Item",
    "A reward names an item that is not in the table of items.",
);
const ROW_EFFECT: Link = row(
    "Effect",
    "An effect row names an effect that is not in the table of effects.",
)
.needed();
const MOVED: &str = "A moved row leads to a name that the content does not have.";

pub const RELATIONS: [Relation; 52] = [
    one(
        "Quest",
        "Reward",
        row(
            "Reward",
            "A quest names a reward that is not in the table of rewards.",
        )
        .by_hand(),
    ),
    one("Objective", "Quest", QUEST.needed()),
    chosen(
        "Objective",
        "Name",
        "Goal",
        &[
            (Choice::Whole(0), EVENT),
            (Choice::Whole(1), LEVEL),
            (Choice::Whole(2), LEVEL),
        ],
    ),
    one("Requirement", "Quest", QUEST.needed()),
    chosen(
        "Requirement",
        "Name",
        "Kind",
        &[(Choice::Whole(0), QUEST), (Choice::Whole(1), LEVEL)],
    ),
    one("Failure", "Quest", QUEST.needed()),
    chosen(
        "Failure",
        "Name",
        "Kind",
        &[(Choice::Whole(0), EVENT), (Choice::Whole(1), LEVEL)],
    ),
    one(
        "Kit",
        "Item",
        row(
            "Item",
            "A kit names an item that is not in the table of items.",
        ),
    ),
    one("Kit", "Requires", KIT_TAG),
    one("Kit", "Tag", KIT_TAG),
    one(
        "Kit",
        "Ability",
        row(
            "Ability",
            "A kit names an ability that is not in the table of abilities.",
        )
        .by_hand(),
    ),
    one("Kit", "Effect", KIT_EFFECT),
    one("Kit", "Consume", KIT_EFFECT),
    one(
        "Kit",
        "ConsumeAbility",
        row(
            "Ability",
            "A kit consumes an ability that is not in the table of abilities.",
        )
        .by_hand(),
    ),
    several(
        "Kit",
        "StateTags",
        row(
            "Tag",
            "A kit names a state tag that is not in the table of tags.",
        )
        .by_hand(),
    ),
    one(
        "Change",
        "Caller",
        row(
            "Tag",
            "A change names a caller tag that is not in the table of tags.",
        ),
    ),
    one(
        "Effect",
        "DurationCaller",
        row(
            "Tag",
            "An effect takes its duration from a tag that is not in the table of tags.",
        ),
    ),
    one(
        "Effect",
        "PeriodCaller",
        row(
            "Tag",
            "An effect takes its period from a tag that is not in the table of tags.",
        ),
    ),
    one("Reward", "Take", REWARD_ITEM),
    one("Reward", "Give", REWARD_ITEM),
    one(
        "Reward",
        "Effect",
        row(
            "Effect",
            "A reward names an effect that is not in the table of effects.",
        )
        .by_hand(),
    ),
    one(
        "Reward",
        "Ability",
        row(
            "Ability",
            "A reward names an ability that is not in the table of abilities.",
        )
        .by_hand(),
    ),
    one(
        "Reward",
        "Event",
        row(
            "Tag",
            "A reward names an event tag that is not in the table of tags.",
        )
        .by_hand(),
    ),
    one(
        "Event",
        "Tag",
        row(
            "Tag",
            "An event names a tag that is not in the table of tags.",
        )
        .by_hand(),
    ),
    chosen(
        "Level",
        "Name",
        "Source",
        &[
            (
                Choice::Whole(1),
                row(
                    "Item",
                    "A level follows an item that is not in the table of items.",
                ),
            ),
            (
                Choice::Whole(2),
                row(
                    "Attribute",
                    "A level follows an attribute that is not in the table of attributes.",
                )
                .by_hand(),
            ),
            (
                Choice::Whole(3),
                row(
                    "Tag",
                    "A level follows a tag that is not in the table of tags.",
                )
                .by_hand(),
            ),
        ],
    ),
    one(
        "Ability",
        "Effect",
        row(
            "Effect",
            "An ability applies an effect that is not in the table of effects.",
        ),
    ),
    one(
        "Ability",
        "Cost",
        row(
            "Attribute",
            "An ability costs an attribute that is not in the table of attributes.",
        ),
    ),
    one(
        "Ability",
        "CooldownTag",
        row(
            "Tag",
            "The cooldown of an ability needs a tag that is in the table of tags.",
        ),
    ),
    several(
        "Ability",
        "Cue",
        row(
            "Tag",
            "An ability plays a cue that is not in the table of tags.",
        ),
    ),
    one(
        "Effect",
        "Grants",
        row(
            "Tag",
            "An effect grants a tag that is not in the table of tags.",
        ),
    ),
    one(
        "Change",
        "Effect",
        row(
            "Effect",
            "A change names an effect that is not in the table of effects.",
        )
        .needed(),
    ),
    one(
        "Change",
        "Attribute",
        row(
            "Attribute",
            "A change names an attribute that is not in the table of attributes.",
        )
        .needed(),
    ),
    one(
        "Change",
        "SourceAttribute",
        row(
            "Attribute",
            "A change reads a source attribute that is not in the table of attributes.",
        ),
    ),
    one(
        "Attribute",
        "MaxAttribute",
        row(
            "Attribute",
            "MaxAttribute names an attribute that is not in the table of attributes.",
        ),
    ),
    one(
        "Cue",
        "Tag",
        row("Tag", "A cue names a tag that is not in the table of tags.").needed(),
    ),
    one(
        "RewardItem",
        "Reward",
        row(
            "Reward",
            "A reward item names a reward that is not in the table of rewards.",
        ),
    ),
    one(
        "RewardItem",
        "Item",
        row(
            "Item",
            "A reward item names an item that is not in the table of items.",
        ),
    ),
    several(
        "Effect",
        "Overflow",
        row(
            "Effect",
            "Overflow names an effect that is not in the table of effects.",
        ),
    ),
    one("EffectTag", "Effect", ROW_EFFECT),
    one(
        "EffectTag",
        "Tag",
        row(
            "Tag",
            "An effect row names a tag that is not in the table of tags.",
        )
        .needed(),
    ),
    one("EffectGrant", "Effect", ROW_EFFECT),
    one(
        "EffectGrant",
        "Ability",
        row(
            "Ability",
            "An effect grants an ability that is not in the table of abilities.",
        )
        .needed(),
    ),
    one("EffectCue", "Effect", ROW_EFFECT),
    one(
        "EffectCue",
        "Tag",
        row(
            "Tag",
            "An effect plays a cue that is not in the table of tags.",
        )
        .needed(),
    ),
    several(
        "Ability",
        "Tags",
        row(
            "Tag",
            "An ability has a tag that is not in the table of tags.",
        ),
    ),
    several(
        "Ability",
        "ActivationRequired",
        row(
            "Tag",
            "An ability requires a tag that is not in the table of tags.",
        ),
    ),
    several(
        "Ability",
        "ActivationBlocked",
        row(
            "Tag",
            "An ability is blocked by a tag that is not in the table of tags.",
        ),
    ),
    several(
        "Ability",
        "Triggers",
        row(
            "Tag",
            "An ability starts on a gameplay event that is not in the table of tags.",
        ),
    ),
    one(
        "Ability",
        "Graph",
        link(
            Target::Class,
            "The Graph of an ability names the one ability graph class it runs.",
        ),
    ),
    one(
        "Change",
        "Calculation",
        link(
            Target::Function(CalculationRole::Magnitude),
            "A Calculation or an Execution names one pure function of the project: \
             a function of a document, of no class, that only one document has.",
        ),
    ),
    one(
        "Effect",
        "Execution",
        link(
            Target::Function(CalculationRole::Execution),
            "A Calculation or an Execution names one pure function of the project: \
             a function of a document, of no class, that only one document has.",
        ),
    ),
    // A name that is gone may lead to another moved row, so who builds the moved rows
    // follows that chain.
    chosen(
        "Moved",
        "New",
        "Class",
        &[
            (Choice::Word("Item"), row("Item", MOVED)),
            (Choice::Word("Slot"), row("Slot", MOVED)),
            (Choice::Word("Quest"), row("Quest", MOVED)),
            (Choice::Word("Objective"), row("Objective", MOVED)),
            (Choice::Word("Level"), row("Level", MOVED)),
            (Choice::Word("Dialogue"), link(Target::Dialogue, MOVED)),
            (Choice::Word("Bag"), row("Bag", MOVED)),
        ],
    ),
];
