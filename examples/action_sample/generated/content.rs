// The content of the document, as written by the compiler. Do not edit.

use dialogue_core::run::Cx;
use dialogue_core::{Action, Choice, ChoiceSet, ChoiceState, DialogueError, DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step, Value, ValueError, VarId};

const _: () = assert!(64 == dialogue_core::run::MAX_ACTIONS);

pub const SMITH: DialogueId = DialogueId(0);
pub const SMITH_STATES: usize = 21;

static T0_0: [Segment; 1] = [Segment::Plain("Welcome to the forge.")];
static T0_1_0: [Segment; 1] = [Segment::Plain("I will gather herbs.")];
static T0_1_1: [Segment; 1] = [Segment::Plain("Trade two herbs for a potion.")];
static T0_1_1D: [Segment; 1] = [Segment::Plain("You need two herbs.")];
static T0_1_2: [Segment; 1] = [Segment::Plain("Tell me about the wolves.")];
static T0_1_3: [Segment; 1] = [Segment::Plain("Heal me.")];
static T0_1_3D: [Segment; 1] = [Segment::Plain("You are too tired.")];
static T0_1_4: [Segment; 1] = [Segment::Plain("Goodbye.")];
static M0_1: [Choice; 5] = [
    Choice {
        text: &T0_1_0,
        disabled_text: None,
    },
    Choice {
        text: &T0_1_1,
        disabled_text: Some(&T0_1_1D),
    },
    Choice {
        text: &T0_1_2,
        disabled_text: None,
    },
    Choice {
        text: &T0_1_3,
        disabled_text: Some(&T0_1_3D),
    },
    Choice {
        text: &T0_1_4,
        disabled_text: None,
    },
];
static T0_3: [Segment; 1] = [Segment::Plain("Bring me three herbs.")];
static T0_5: [Segment; 1] = [Segment::Plain("A fair trade.")];
static T0_7: [Segment; 1] = [Segment::Plain("Wolves hunt at night.")];
static T0_9: [Segment; 1] = [Segment::Plain("You feel better.")];
struct Smith;

impl Script for Smith {
    fn hash(&self) -> u64 {
        0xb6dede52b76e0517
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    cx.session.goto(StateId(2));
                    cx.presenting(StateId(0));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_0,
                        voice: None,
                    });
                }
                2 => {
                    let Some(mut set) = ChoiceSet::new(&M0_1) else {
                        return Step::End;
                    };
                    set.set(0, shown(cx.view.quest_state(0) == 1, true));
                    set.set(1, shown(true, cx.view.item_count(0) >= 2));
                    set.set(3, shown(true, cx.view.attribute(2) >= 15.0));
                    cx.session.goto(StateId(3));
                    cx.presenting(StateId(2));
                    return Step::Prompt(Prompt::Choices(set));
                }
                3 => match &input {
                    Input::Choose(0) => state = 4,
                    Input::Choose(1) => state = 8,
                    Input::Choose(2) => state = 12,
                    Input::Choose(3) => state = 16,
                    Input::Choose(4) => state = 20,
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                4 => {
                    if !cx.act(Action::StartQuest(0)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 6;
                }
                6 => {
                    cx.session.goto(StateId(2));
                    cx.presenting(StateId(6));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_3,
                        voice: None,
                    });
                }
                8 => {
                    if !cx.act(Action::Trade { key: 0, count: 2, give: 2, units: 1 }) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 10;
                }
                10 => {
                    cx.session.goto(StateId(20));
                    cx.presenting(StateId(10));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_5,
                        voice: None,
                    });
                }
                12 => {
                    if !cx.act(Action::QuestEvent(match LOCAL_EVENT_1 {
                        Some(key) => key.0,
                        None => return Step::Failed(DialogueError::UnmappedEvent),
                    })) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 14;
                }
                14 => {
                    cx.session.goto(StateId(20));
                    cx.presenting(StateId(14));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_7,
                        voice: None,
                    });
                }
                16 => {
                    if !cx.act(Action::ActivateAbility(0)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 18;
                }
                18 => {
                    cx.session.goto(StateId(20));
                    cx.presenting(StateId(18));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_9,
                        voice: None,
                    });
                }
                20 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 2) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_0,
                voice: None,
            }),
            (2, 3) => ChoiceSet::restored(&M0_1, masks.0, masks.1).map(Prompt::Choices),
            (6, 2) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_3,
                voice: None,
            }),
            (10, 20) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_5,
                voice: None,
            }),
            (14, 20) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_7,
                voice: None,
            }),
            (18, 20) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_9,
                voice: None,
            }),
            _ => None,
        }
    }
}

pub const GREETER: DialogueId = DialogueId(1);
pub const GREETER_STATES: usize = 13;

static T1_0: [Segment; 1] = [Segment::Plain("What is your name?")];
static T1_3: [Segment; 7] = [Segment::Plain("Well met, "), Segment::Variable(VarId::Session(0)), Segment::Plain(". "), Segment::Pause(0.5_f32), Segment::Plain("Visit "), Segment::Variable(VarId::Persistent(0)), Segment::Plain(".")];
struct Greeter;

impl Script for Greeter {
    fn hash(&self) -> u64 {
        0x9f4bc8f99c3bc4d4
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    cx.session.goto(StateId(2));
                    cx.presenting(StateId(0));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(2),
                        portrait: 0,
                        text: &T1_0,
                        voice: None,
                    });
                }
                2 => {
                    cx.session.goto(StateId(3));
                    cx.presenting(StateId(2));
                    return Step::Prompt(Prompt::Input(VarId::Session(0)));
                }
                3 => match &input {
                    Input::Text(typed) => {
                        if let Err(error) = cx.session.set_text(0, typed) {
                            return Step::Failed(DialogueError::Value(error));
                        }
                        state = 4;
                    }
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                4 => {
                    let seen = match cx.memory.declare(0, Value::Int(0)).and_then(|()| cx.memory.get(0)) {
                        Ok(Value::Int(seen)) => seen,
                        Ok(_) => {
                            return Step::Failed(DialogueError::Value(ValueError::Type));
                        }
                        Err(error) => return Step::Failed(DialogueError::Value(error)),
                    };
                    let Some(next) = seen.checked_add(1) else {
                        return Step::Failed(DialogueError::CounterOverflow);
                    };
                    if let Err(error) = cx.memory.set(0, Value::Int(next)) {
                        return Step::Failed(DialogueError::Value(error));
                    }
                    state = 8;
                }
                6 => {
                    cx.session.goto(StateId(10));
                    cx.presenting(StateId(6));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(2),
                        portrait: 0,
                        text: &T1_3,
                        voice: None,
                    });
                }
                8 => {
                    cx.session.goto(StateId(9));
                    cx.presenting(StateId(8));
                    return Step::Prompt(Prompt::Wait(0.05_f32));
                }
                9 => match &input {
                    Input::Continue => {
                        state = 6;
                    }
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                10 => {
                    cx.session.goto(StateId(12));
                    return Step::Call {
                        dialogue: DialogueId(2),
                        entry: StateId(0),
                    };
                }
                12 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 2) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(2),
                portrait: 0,
                text: &T1_0,
                voice: None,
            }),
            (2, 3) if masks == (0, 0) => Some(Prompt::Input(VarId::Session(0))),
            (6, 10) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(2),
                portrait: 0,
                text: &T1_3,
                voice: None,
            }),
            (8, 9) if masks == (0, 0) => Some(Prompt::Wait(0.05_f32)),
            _ => None,
        }
    }
}

pub const FAREWELL: DialogueId = DialogueId(2);
pub const FAREWELL_STATES: usize = 5;

static T2_0: [Segment; 1] = [Segment::Plain("Safe travels.")];
struct Farewell;

impl Script for Farewell {
    fn hash(&self) -> u64 {
        0x41e6af5f992e9407
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    cx.session.goto(StateId(2));
                    cx.presenting(StateId(0));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T2_0,
                        voice: None,
                    });
                }
                2 => {
                    cx.session.goto(StateId(3));
                    cx.presenting(StateId(2));
                    return Step::Prompt(Prompt::WaitEvent(7));
                }
                3 => match &input {
                    Input::Continue => {
                        state = 4;
                    }
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                4 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 2) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T2_0,
                voice: None,
            }),
            (2, 3) if masks == (0, 0) => Some(Prompt::WaitEvent(7)),
            _ => None,
        }
    }
}

/// How an answer shows: hidden if it is not on offer, grayed if it cannot be taken.
fn shown(offered: bool, usable: bool) -> ChoiceState {
    match (offered, usable) {
        (false, _) => ChoiceState::Hidden,
        (true, false) => ChoiceState::Disabled,
        (true, true) => ChoiceState::Enabled,
    }
}

pub struct Dialogues;

impl Library for Dialogues {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        match id {
            SMITH => Some(&Smith as &dyn Script),
            GREETER => Some(&Greeter as &dyn Script),
            FAREWELL => Some(&Farewell as &dyn Script),
            _ => None,
        }
    }
}

pub const HEALTH: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(1);
pub const MANA: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(2);

pub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    declarations.add("Cooldown.Strike").ok()?;
    declarations.add("Event.Strike").ok()?;
    declarations.add("Cue.Strike.Impact").ok()?;
    declarations.add("Cue.Strike.Flash").ok()?;
    declarations.add("State.Poisoned").ok()?;
    declarations.add("State.Blessed").ok()?;
    declarations.add("Event.Kill.Wolf").ok()?;
    declarations.add("Gear.Shiny").ok()?;
    Some(())
}

fn change(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, amount: f64) -> gas_core::effects::Modifier {
    gas_core::effects::Modifier {
        attribute: gas_core::attributes::AttributeRef { set: None, attribute },
        operation,
        magnitude: gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::flat(amount)),
        channel: 0,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }
}
struct Applies {
    effect: std::rc::Rc<gas_core::effects::EffectDefinition>,
    cues: Vec<gas_core::tags::TagId>,
}

impl gas_core::world::Ability for Applies {
    fn is_stateless(&self) -> bool {
        true
    }

    fn activate(&self, cx: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        let Some(needs_target) = cx
            .world
            .ability(cx.handle())
            .map(|grant| grant.definition.requires_event_target)
        else {
            return gas_core::world::Flow::Returned;
        };
        let recipient = if needs_target {
            cx.event().and_then(|event| event.target)
        } else {
            Some(cx.entity())
        };
        let Some(who) = recipient.filter(|&id| cx.world.contains(id)) else {
            return gas_core::world::Flow::Returned;
        };
        // A listener of the activation can have removed the target: asked again before paying.
        if cx.is_current()
            && cx.commit().status == gas_core::world::CommitStatus::Success
            && cx.is_current()
            && cx.world.contains(who)
        {
            let (level, source) = (cx.level(), Some(cx.entity()));
            if cx.world.apply(who, source, &self.effect, level).is_ok() {
                for cue in &self.cues {
                    if !cx.is_current() {
                        break;
                    }
                    cx.execute_cue(*cue);
                }
            }
        }
        gas_core::world::Flow::Returned
    }
}

pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
    library.attribute("Health", HEALTH).ok()?;
    library.attribute("Mana", MANA).ok()?;
    #[derive(Debug)]
    struct Free;
    impl gas_core::attributes::AttributeRules for Free {}
    let set = gas_core::attributes::SetDefinition {
        name: gas_core::attributes::SetId::new(1),
        attributes: vec![
            gas_core::attributes::AttributeDeclaration { id: HEALTH, base: 100.0, meta: false },
            gas_core::attributes::AttributeDeclaration { id: MANA, base: 50.0, meta: false },
        ],
        rules: std::rc::Rc::new(Free),
    };
    library.set("combatant", set.into()).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Instant);
    effect.modifiers.push(change(HEALTH, gas_core::attributes::ModifierOp::Add, -25.0));
    library.effect("Damage", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Instant);
    effect.modifiers.push(change(HEALTH, gas_core::attributes::ModifierOp::Add, 30.0));
    library.effect("Heal", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Duration);
    effect.duration = 3.0;
    effect.period = 1.0;
    effect.modifiers.push(change(HEALTH, gas_core::attributes::ModifierOp::Add, -5.0));
    effect.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("State.Poisoned")?])];
    library.effect("Poison", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Infinite);
    effect.modifiers.push(change(MANA, gas_core::attributes::ModifierOp::Add, 10.0));
    effect.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("State.Blessed")?])];
    library.effect("Blessing", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Infinite);
    effect.modifiers.push(change(MANA, gas_core::attributes::ModifierOp::Add, 25.0));
    library.effect("Vigor", effect).ok()?;
    {
        let applied = std::rc::Rc::clone(library.find_effect("Heal")?);
        let cues = vec![];
        let factory = std::rc::Rc::new(move || {
            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)
        });
        let mut made = gas_core::world::AbilityDefinition::new(factory);
        made.name = "Mend".to_owned();
        made.requires_event_target = false;
        made.costs = vec![gas_core::world::Cost {
            mode: gas_core::world::CostMode::Absolute,
            target: MANA,
            reference: None,
            amount: gas_core::magnitudes::Scalable::flat(15.0),
        }];
        library.ability("Mend", made).ok()?;
    }
    {
        let applied = std::rc::Rc::clone(library.find_effect("Damage")?);
        let cues = vec![table.find("Cue.Strike.Impact")?, table.find("Cue.Strike.Flash")?];
        let factory = std::rc::Rc::new(move || {
            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)
        });
        let mut made = gas_core::world::AbilityDefinition::new(factory);
        made.name = "Strike".to_owned();
        made.requires_event_target = true;
        made.costs = vec![gas_core::world::Cost {
            mode: gas_core::world::CostMode::Absolute,
            target: MANA,
            reference: None,
            amount: gas_core::magnitudes::Scalable::flat(20.0),
        }];
        let mut cooldown = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Duration);
        cooldown.duration = 2.0;
        cooldown.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("Cooldown.Strike")?])];
        made.cooldown_effect = Some(std::rc::Rc::new(cooldown));
        library.ability("Strike", made).ok()?;
    }
    Some(())
}

pub const HERB: inventory_core::ItemProtoId = inventory_core::ItemProtoId(0);
pub const ORE: inventory_core::ItemProtoId = inventory_core::ItemProtoId(1);
pub const POTION: inventory_core::ItemProtoId = inventory_core::ItemProtoId(2);
pub const SWORD: inventory_core::ItemProtoId = inventory_core::ItemProtoId(3);
pub const STAFF: inventory_core::ItemProtoId = inventory_core::ItemProtoId(4);
pub const ITEMS: [(&str, inventory_core::ItemProtoId); 5] = [
    ("herb", HERB),
    ("ore", ORE),
    ("potion", POTION),
    ("sword", SWORD),
    ("staff", STAFF),
];

pub fn catalog() -> Option<inventory_core::Catalog> {
    let mut items = inventory_core::CatalogBuilder::new();
    items
        .add(inventory_core::ItemPrototype {
            size: (1, 1),
            mass: inventory_core::Mass(100),
            max_stack: 10,
            slots: inventory_core::SlotSet::from_bits(0),
            fills: 0,
            state: inventory_core::StateSchema::new(&[])?,
        })
        .ok()?;
    items
        .add(inventory_core::ItemPrototype {
            size: (1, 1),
            mass: inventory_core::Mass(500),
            max_stack: 10,
            slots: inventory_core::SlotSet::from_bits(0),
            fills: 0,
            state: inventory_core::StateSchema::new(&[])?,
        })
        .ok()?;
    items
        .add(inventory_core::ItemPrototype {
            size: (1, 1),
            mass: inventory_core::Mass(250),
            max_stack: 5,
            slots: inventory_core::SlotSet::from_bits(0),
            fills: 0,
            state: inventory_core::StateSchema::new(&[])?,
        })
        .ok()?;
    items
        .add(inventory_core::ItemPrototype {
            size: (1, 3),
            mass: inventory_core::Mass(3500),
            max_stack: 1,
            slots: inventory_core::SlotSet::from_bits(1),
            fills: 1,
            state: inventory_core::StateSchema::new(&[100])?,
        })
        .ok()?;
    items
        .add(inventory_core::ItemPrototype {
            size: (1, 2),
            mass: inventory_core::Mass(1500),
            max_stack: 1,
            slots: inventory_core::SlotSet::from_bits(1),
            fills: 1,
            state: inventory_core::StateSchema::new(&[])?,
        })
        .ok()?;
    Some(items.build())
}

pub const GATHER_HERBS: quest_core::QuestId = quest_core::QuestId(0);
pub const HUNT_WOLVES: quest_core::QuestId = quest_core::QuestId(1);
pub const TIMED_PATROL: quest_core::QuestId = quest_core::QuestId(2);
pub const BLESSED_TRIAL: quest_core::QuestId = quest_core::QuestId(3);
pub const QUESTS: [(&str, quest_core::QuestId); 4] = [
    ("gather_herbs", GATHER_HERBS),
    ("hunt_wolves", HUNT_WOLVES),
    ("timed_patrol", TIMED_PATROL),
    ("blessed_trial", BLESSED_TRIAL),
];

/// What the game calls its events, levels and rewards, so the quests can name them.
pub struct Names<'a> {
    pub events: &'a [(&'a str, quest_core::EventKey)],
    pub levels: &'a [(&'a str, quest_core::LevelKey)],
    pub rewards: &'a [(&'a str, quest_core::RewardId)],
}

pub fn find<T: Copy>(of: &[(&str, T)], name: &str) -> Option<T> {
    of.iter().find(|(known, _)| *known == name).map(|(_, found)| *found)
}

pub fn book(names: &Names<'_>) -> Option<quest_core::Book> {
    let mut book = quest_core::BookBuilder::new();
    book.add(quest_core::QuestDef {
        requires: vec![],
        objectives: vec![quest_core::ObjectiveDef { goal: quest_core::Goal::Level { key: find(names.levels, "herbs")?, latch: false }, target: 3, optional: false, hidden: false }],
        mode: quest_core::Mode::All,
        fail_when: vec![],
        time_limit: None,
        abandon: quest_core::Abandon::Reset,
        repeat_after: None,
        reward: Some(find(names.rewards, "herbs_paid")?),
    }).ok()?;
    book.add(quest_core::QuestDef {
        requires: vec![],
        objectives: vec![quest_core::ObjectiveDef { goal: quest_core::Goal::Event(find(names.events, "kill_wolf")?), target: 2, optional: false, hidden: false }, quest_core::ObjectiveDef { goal: quest_core::Goal::Event(find(names.events, "scout")?), target: 1, optional: true, hidden: false }],
        mode: quest_core::Mode::All,
        fail_when: vec![quest_core::Failure::Event(find(names.events, "flee")?)],
        time_limit: None,
        abandon: quest_core::Abandon::Reset,
        repeat_after: None,
        reward: Some(find(names.rewards, "wolves_paid")?),
    }).ok()?;
    book.add(quest_core::QuestDef {
        requires: vec![],
        objectives: vec![quest_core::ObjectiveDef { goal: quest_core::Goal::Event(find(names.events, "patrol")?), target: 1, optional: false, hidden: false }],
        mode: quest_core::Mode::All,
        fail_when: vec![],
        time_limit: Some(0.4),
        abandon: quest_core::Abandon::Forbidden,
        repeat_after: None,
        reward: None,
    }).ok()?;
    book.add(quest_core::QuestDef {
        requires: vec![quest_core::Condition::Quest(GATHER_HERBS), quest_core::Condition::Level { key: find(names.levels, "blessed")?, at_least: 1 }],
        objectives: vec![quest_core::ObjectiveDef { goal: quest_core::Goal::Level { key: find(names.levels, "mana")?, latch: true }, target: 60, optional: false, hidden: false }],
        mode: quest_core::Mode::All,
        fail_when: vec![],
        time_limit: None,
        abandon: quest_core::Abandon::Reset,
        repeat_after: None,
        reward: None,
    }).ok()?;
    book.build().ok()
}

struct RememberedDialogues;

impl dialogue_core::Library for RememberedDialogues {
    fn script(&self, id: dialogue_core::DialogueId) -> Option<&dyn dialogue_core::Script> {
        dialogue_core::Library::script(&Dialogues, id)
    }

    fn points(&self, id: dialogue_core::DialogueId) -> &[(dialogue_core::StateId, u64)] {
        match id {
            SMITH => &[(dialogue_core::StateId(0), 0xa1af8698232f19e7), (dialogue_core::StateId(2), 0x300fa1925d19050a), (dialogue_core::StateId(6), 0x03cfce6761c06ee2), (dialogue_core::StateId(10), 0x8036750c1fee597b), (dialogue_core::StateId(14), 0x43a6bea06917a1d4), (dialogue_core::StateId(18), 0xb697b2b6e183e30a)],
            GREETER => &[(dialogue_core::StateId(0), 0xb425cbf05a789d13), (dialogue_core::StateId(2), 0xa1a5844a66a63dd0), (dialogue_core::StateId(6), 0xd36e95d51bec1f62), (dialogue_core::StateId(8), 0x202d81aaf6b71df0)],
            FAREWELL => &[(dialogue_core::StateId(0), 0xb9ccc6b85a96be10), (dialogue_core::StateId(2), 0x6563802f08ac8130)],
            _ => &[],
        }
    }

    fn calls(&self, id: dialogue_core::DialogueId) -> &[dialogue_core::DialogueId] {
        match id {
            GREETER => &[FAREWELL],
            _ => &[],
        }
    }
}

const LOCAL_EVENT_1: Option<quest_core::EventKey> = quest_core::gas::Bridge::local_event(1);
const LOCAL_EVENT_2: Option<quest_core::EventKey> = quest_core::gas::Bridge::local_event(2);
const LOCAL_EVENT_3: Option<quest_core::EventKey> = quest_core::gas::Bridge::local_event(3);

pub fn content(
    library: &gas_core::library::Library,
    table: &gas_core::tags::TagTable,
) -> Option<rpg_godot::Content> {
    let rules = inventory_core::Rules {
        grid: Some(inventory_core::Grid { width: 6, height: 4, may_turn: true }),
        capacity: Some(inventory_core::Mass(6000)),
        max_items: 12,
    };
    let catalog = std::rc::Rc::new(catalog()?.with_schema(0x363f385e6dfd0bcb).with_bags(&[("bag", rules)]).ok()?);
    let mut kits = inventory_core::equipment::Kits::new();
    kits.set(
        SWORD,
        inventory_core::equipment::Kit {
            source: std::rc::Rc::from("sword"),
            requirement: gas_core::tags::TagQuery::default(),
            tags: vec![table.find("Gear.Shiny")?],
            abilities: Vec::new(),
            effects: vec![std::rc::Rc::clone(library.find_effect("Vigor")?)],
            state_tags: Vec::new(),
            consume: None,
        },
    );
    kits.set(
        STAFF,
        inventory_core::equipment::Kit {
            source: std::rc::Rc::from("staff"),
            requirement: gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression {
                operator: gas_core::tags::Operator::AllOf,
                tags: vec![table.find("State.Blessed")?],
                expressions: Vec::new(),
            }),
            tags: Vec::new(),
            abilities: vec![std::rc::Rc::clone(library.find_ability("Strike")?)],
            effects: Vec::new(),
            state_tags: Vec::new(),
            consume: None,
        },
    );
    kits.set(
        POTION,
        inventory_core::equipment::Kit {
            source: std::rc::Rc::from("potion"),
            requirement: gas_core::tags::TagQuery::default(),
            tags: Vec::new(),
            abilities: Vec::new(),
            effects: Vec::new(),
            state_tags: Vec::new(),
            consume: Some(inventory_core::equipment::Consume::Effect(std::rc::Rc::clone(library.find_effect("Heal")?))),
        },
    );
    let mut rewards = quest_core::reward::Rewards::new();
    let stock = inventory_core::Inventory::new(std::rc::Rc::clone(&catalog), rules)?;
    let herbs_paid = rewards.add(quest_core::reward::Reward {
        take: vec![inventory_core::Need { proto: HERB, count: 3 }],
        give: vec![stock.offer(POTION, 2)?],
        effects: Vec::new(),
        tags: Vec::new(),
        abilities: Vec::new(),
        source: std::rc::Rc::from("herbalist"),
        events: Vec::new(),
    })?;
    let wolves_paid = rewards.add(quest_core::reward::Reward {
        take: Vec::new(),
        give: vec![stock.offer(SWORD, 1)?],
        effects: vec![std::rc::Rc::clone(library.find_effect("Blessing")?)],
        tags: Vec::new(),
        abilities: vec![std::rc::Rc::clone(library.find_ability("Mend")?)],
        source: std::rc::Rc::from("wolf_hunt"),
        events: vec![gas_core::signals::EventData::new(table.find("Event.Kill.Wolf")?)],
    })?;
    let events: Vec<(&'static str, quest_core::EventKey)> = vec![("kill_wolf", quest_core::gas::Bridge::event_key(table.find("Event.Kill.Wolf")?)), ("scout", LOCAL_EVENT_1?), ("flee", LOCAL_EVENT_2?), ("patrol", LOCAL_EVENT_3?)];
    let keys = dialogue_core::bridge::Keys {
        tags: vec![table.find("Cooldown.Strike")?, table.find("Event.Strike")?, table.find("Cue.Strike.Impact")?, table.find("Cue.Strike.Flash")?, table.find("State.Poisoned")?, table.find("State.Blessed")?, table.find("Event.Kill.Wolf")?, table.find("Gear.Shiny")?],
        abilities: vec![std::rc::Rc::clone(library.find_ability("Mend")?), std::rc::Rc::clone(library.find_ability("Strike")?)],
    };
    let levels: Vec<(&'static str, quest_core::LevelKey)> = vec![("herbs", quest_core::LevelKey(0)), ("blessed", quest_core::LevelKey(1)), ("mana", quest_core::LevelKey(2)), ("fame", quest_core::LevelKey(3))];
    let item_levels = vec![(HERB, quest_core::LevelKey(0))];
    let attribute_levels = vec![(MANA, quest_core::LevelKey(2))];
    let tag_levels: Vec<(&'static str, quest_core::LevelKey)> = vec![("State.Blessed", quest_core::LevelKey(1))];
    let book = book(&Names {
        events: &events,
        levels: &levels,
        rewards: &[("herbs_paid", herbs_paid), ("wolves_paid", wolves_paid)],
    })?
    .with_schema(0xcf0af76e0e108c9d)
    .with_objective_names(&[(GATHER_HERBS, &["herbs"]), (HUNT_WOLVES, &["wolves", "scout"]), (TIMED_PATROL, &["patrol"]), (BLESSED_TRIAL, &["mana"])])
    .ok()?;
    Some(rpg_godot::Content {
        catalog,
        rules,
        items: ITEMS.to_vec(),
        slots: vec![("hand", inventory_core::SlotId::new(0)?)],
        kits,
        book: std::rc::Rc::new(book),
        quests: QUESTS.to_vec(),
        events,
        levels,
        rewards,
        item_levels,
        attribute_levels,
        tag_levels,
        scripts: Box::new(RememberedDialogues),
        talks: vec![rpg_godot::Talk { name: "Smith", id: SMITH, entry: dialogue_core::StateId(0) }, rpg_godot::Talk { name: "Greeter", id: GREETER, entry: dialogue_core::StateId(0) }, rpg_godot::Talk { name: "Farewell", id: FAREWELL, entry: dialogue_core::StateId(0) }],
        memory_vars: 1,
        memory_shape: vec![(SMITH, SMITH_STATES), (GREETER, GREETER_STATES), (FAREWELL, FAREWELL_STATES)],
        memory_schema: 0x56a7c2e73cfb8ae1,
        keys,
    })
}
