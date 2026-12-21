//! The node that runs one entity's conversations.
//!
//! Every function is one call of `dialogue_core` on this node's session. The
//! dialogues are the game's generated state machines; the actions they ask for
//! go through the gates of the other systems (`dialogue_core::bridge`), except
//! the two that belong to the quest journal, which the journal itself runs so
//! that it hears what it should.

use crate::bag::ItemBag;
use crate::content::{Content, content, fail, whole};
use crate::journal::QuestJournal;
use dialogue_core::bridge::{Reads, Stage};
use dialogue_core::{Action, Flow, Input, Memory, Prompt, Segment, Session, Value, VarId};
use gas_core::world::ActivationContext;
use gas_godot::{AbilitySystemComponent, ability_handle, find_for_node, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::rc::Rc;

mod memory;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct DialogueRunner {
    base: Base<Node>,
    #[export]
    bag: NodePath,
    #[export]
    journal: NodePath,
    session: Option<Session>,
    memory: Option<Memory>,
    shown: Option<Prompt>,
    content: Option<Rc<Content>>,
    owner: Option<gas_core::identity::EntityId>,
}

#[godot_api]
impl DialogueRunner {
    /// A line is on screen: who says it and the text.
    #[signal]
    pub fn line_shown(speaker: i64, text: GString);
    /// Options are on screen; ask for them with `choice_text` and `choice_enabled`.
    #[signal]
    pub fn choices_shown(count: i64);
    #[signal]
    pub fn wait_started(seconds: f64);
    /// The dialogue stops until the game calls `hear_event` with this key.
    #[signal]
    pub fn event_awaited(key: i64);
    #[signal]
    pub fn input_requested();
    #[signal]
    pub fn dialogue_ended();
    /// An action the dialogue asked for was refused by the system it belongs to.
    #[signal]
    pub fn action_refused(index: i64);
}

impl DialogueRunner {
    /// The text of a line or an option, with the variables it names filled in.
    fn text_of(&self, segments: &[Segment]) -> GString {
        self.walk(segments, |_, _| {})
    }

    /// The text of the segments; `cue` hears each mark with the number of characters before it.
    fn walk(&self, segments: &[Segment], mut cue: impl FnMut(usize, &Segment)) -> GString {
        let mut out = String::new();
        let mut at = 0;
        for segment in segments {
            let text = match segment {
                Segment::Plain(text) => (*text).to_owned(),
                Segment::Variable(var) => self.variable_text(*var),
                mark => {
                    cue(at, mark);
                    continue;
                }
            };
            at += text.chars().count();
            out.push_str(&text);
        }
        GString::from(&out)
    }

    fn variable_text(&self, var: VarId) -> String {
        let (Some(session), Some(memory)) = (self.session.as_ref(), self.memory.as_ref()) else {
            return String::new();
        };
        match (var, session.get(memory, var)) {
            (VarId::Session(number), Ok(Value::Text(_))) => {
                session.text(number).map_or_else(String::new, str::to_owned)
            }
            (_, Ok(Value::Int(number))) => number.to_string(),
            (_, Ok(Value::Bool(flag))) => flag.to_string(),
            (_, Ok(Value::Float(number))) => number.to_string(),
            _ => String::new(),
        }
    }

    fn bag_node(&self) -> Option<Gd<ItemBag>> {
        self.base()
            .get_node_or_null(&self.bag)?
            .try_cast::<ItemBag>()
            .ok()
    }

    fn journal_node(&self) -> Option<Gd<QuestJournal>> {
        self.base()
            .get_node_or_null(&self.journal)?
            .try_cast::<QuestJournal>()
            .ok()
    }

    /// Gives the session an input, runs the actions it asked for and shows what comes next.
    fn feed(&mut self, input: Input) -> bool {
        let (Some(content), Some(owner)) = (self.content.clone(), self.owner) else {
            fail(&["RPG: the runner is not ready, or no content is installed."]);
            return false;
        };
        let (mut bag, journal) = (self.bag_node(), self.journal_node());
        let (Some(session), Some(memory)) = (self.session.as_mut(), self.memory.as_mut()) else {
            return false;
        };
        let log = journal.as_ref().and_then(|node| node.bind().log());
        let mut actions = Vec::new();
        let flow = {
            let at_bag = bag.as_ref().map(|node| node.bind());
            let held = log.as_ref().map(|log| log.borrow());
            let advanced = with_world(|world| {
                let reads = Reads {
                    world,
                    owner,
                    keys: &content.keys,
                    inventory: at_bag.as_ref().and_then(|bag| bag.inventory.as_ref()),
                    quests: held.as_deref(),
                };
                session.advance(
                    content.scripts.as_ref(),
                    memory,
                    &reads,
                    &mut actions,
                    input,
                )
            });
            advanced.ok().and_then(Result::ok)
        };
        let Some(flow) = flow else {
            fail(&["RPG: the dialogue was refused the input."]);
            return false;
        };
        self.run_actions(&actions, &mut bag, journal);
        self.show(flow);
        true
    }

    fn run_actions(
        &mut self,
        actions: &[Action],
        bag: &mut Option<Gd<ItemBag>>,
        journal: Option<Gd<QuestJournal>>,
    ) {
        let (Some(content), Some(owner)) = (self.content.clone(), self.owner) else {
            return;
        };
        let mut journal = journal;
        for (at, action) in actions.iter().enumerate() {
            let done = match (action, journal.as_mut()) {
                (Action::StartQuest(key), Some(journal)) => {
                    journal.bind_mut().accept_id(quest_core::QuestId(*key))
                }
                (Action::QuestEvent(key), Some(journal)) => {
                    journal.bind_mut().hear_id(quest_core::EventKey(*key));
                    true
                }
                (Action::ActivateAbility(key), _) => {
                    let name = usize::try_from(*key)
                        .ok()
                        .and_then(|key| content.abilities.get(key));
                    let ran = with_world(|world| {
                        let handle = name.and_then(|name| ability_handle(world, owner, name));
                        handle.is_some_and(|handle| {
                            world
                                .try_activate(handle, ActivationContext::default())
                                .is_ok()
                        })
                    });
                    ran.is_ok_and(|done| done)
                }
                _ => {
                    let mut at_bag = bag.as_mut().map(|node| node.bind_mut());
                    let performed = with_world(|world| {
                        let mut stage = Stage {
                            world,
                            owner,
                            keys: &content.keys,
                            inventory: at_bag.as_mut().and_then(|bag| bag.inventory.as_mut()),
                            quests: None,
                        };
                        stage.perform(*action).is_ok()
                    });
                    performed.is_ok_and(|done| done)
                }
            };
            if !done {
                let index = whole(at);
                self.signals().action_refused().emit(index);
            }
        }
        if let Some(bag) = bag.as_mut() {
            bag.signals().items_changed().emit();
        }
    }

    fn show(&mut self, flow: Flow) {
        match flow {
            Flow::Ended => {
                self.shown = None;
                self.signals().dialogue_ended().emit();
            }
            Flow::Suspended(prompt) => {
                self.shown = Some(prompt);
                match prompt {
                    Prompt::Line { speaker, text, .. } => {
                        let line = self.text_of(text);
                        self.signals()
                            .line_shown()
                            .emit(i64::from(speaker.0), &line);
                    }
                    Prompt::Choices(set) => {
                        let count = whole(set.visible().count());
                        self.signals().choices_shown().emit(count);
                    }
                    Prompt::Wait(seconds) => self.signals().wait_started().emit(f64::from(seconds)),
                    Prompt::WaitEvent(key) => self.signals().event_awaited().emit(i64::from(key)),
                    Prompt::Input(_) => self.signals().input_requested().emit(),
                }
            }
        }
    }

    fn visible(
        &self,
        n: i64,
    ) -> Option<(
        u8,
        &'static dialogue_core::Choice,
        dialogue_core::ChoiceState,
    )> {
        let Some(Prompt::Choices(set)) = self.shown else {
            return None;
        };
        set.visible().nth(usize::try_from(n).ok()?)
    }
}

#[godot_api(secondary)]
impl DialogueRunner {
    /// Starts a dialogue of the game by name; false if one is running or none has that name.
    #[func]
    pub fn start_dialogue(&mut self, name: StringName) -> bool {
        let Some(content) = self.content.clone() else {
            fail(&["RPG: the runner is not ready, or no content is installed."]);
            return false;
        };
        if self
            .session
            .as_ref()
            .is_some_and(|session| !session.is_over())
        {
            return false;
        }
        let text = name.to_string();
        let Some(talk) = content.talks.iter().find(|talk| talk.name == text) else {
            fail(&["RPG: no dialogue is named ", &text]);
            return false;
        };
        let mut session = Session::new(talk.id, talk.entry);
        // Role 0 is the entity of this runner.
        session.set_actor(0, dialogue_core::ActorId(0));
        self.session = Some(session);
        self.feed(Input::Continue)
    }

    /// Tells a dialogue that waits for this event that it happened; false when none does.
    #[func]
    pub fn hear_event(&mut self, key: i64) -> bool {
        match self.shown {
            Some(Prompt::WaitEvent(waited)) if i64::from(waited) == key => {
                self.feed(Input::Continue)
            }
            _ => false,
        }
    }

    /// Goes on after a line was read or a wait is over.
    #[func]
    pub fn continue_dialogue(&mut self) -> bool {
        if matches!(self.shown, Some(Prompt::WaitEvent(_))) {
            return false;
        }
        self.feed(Input::Continue)
    }

    /// Takes option `n` of those on screen (counted as `choice_text` counts them).
    #[func]
    pub fn choose(&mut self, n: i64) -> bool {
        let Some((index, _, state)) = self.visible(n) else {
            return false;
        };
        // A grayed answer is shown, so choosing it is a refusal the screen already knows about.
        if state != dialogue_core::ChoiceState::Enabled {
            return false;
        }
        self.feed(Input::Choose(index))
    }

    #[func]
    pub fn submit_text(&mut self, text: GString) -> bool {
        self.feed(Input::Text(text.to_string()))
    }

    #[func]
    pub fn cancel_dialogue(&mut self) -> bool {
        self.feed(Input::Cancel)
    }

    #[func]
    pub fn is_running(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| !session.is_over())
    }

    #[func]
    pub fn current_speaker(&self) -> i64 {
        match self.shown {
            Some(Prompt::Line { speaker, .. }) => i64::from(speaker.0),
            _ => -1,
        }
    }

    #[func]
    pub fn current_line(&self) -> GString {
        match self.shown {
            Some(Prompt::Line { text, .. }) => self.text_of(text),
            _ => GString::new(),
        }
    }

    /// What the line on screen asks of its presentation, in order: each pause, speed, effect or
    /// glossary mark as `{at, kind, value}`, where `at` counts the characters of `current_line`
    /// before it. Empty when the line has none or no line is shown.
    #[func]
    pub fn line_cues(&self) -> Array<VarDictionary> {
        let mut found = Array::new();
        let Some(Prompt::Line { text, .. }) = self.shown else {
            return found;
        };
        self.walk(text, |at, mark| {
            let (kind, value) = match mark {
                Segment::Pause(seconds) => ("pause", f64::from(*seconds)),
                Segment::Speed(rate) => ("speed", f64::from(*rate)),
                Segment::Effect(number) => ("effect", f64::from(*number)),
                Segment::Glossary(number) => ("glossary", f64::from(*number)),
                _ => return,
            };
            let mut mark = VarDictionary::new();
            mark.set("at", whole(at));
            mark.set("kind", kind);
            mark.set("value", value);
            found.push(&mark);
        });
        found
    }

    /// How many options a player sees now.
    #[func]
    pub fn choice_count(&self) -> i64 {
        match self.shown {
            Some(Prompt::Choices(set)) => whole(set.visible().count()),
            _ => 0,
        }
    }

    #[func]
    pub fn choice_text(&self, n: i64) -> GString {
        match self.visible(n) {
            Some((_, choice, dialogue_core::ChoiceState::Disabled)) => {
                self.text_of(choice.disabled_text.map_or(choice.text, |held| held))
            }
            Some((_, choice, _)) => self.text_of(choice.text),
            None => GString::new(),
        }
    }

    #[func]
    pub fn choice_enabled(&self, n: i64) -> bool {
        self.visible(n)
            .is_some_and(|(_, _, state)| state == dialogue_core::ChoiceState::Enabled)
    }
}

#[godot_api]
impl INode for DialogueRunner {
    fn ready(&mut self) {
        let Some(content) = content() else {
            fail(&["RPG: install the content before a runner is ready."]);
            return;
        };
        let node = self.base().clone().upcast::<Node>();
        let component: Option<Gd<AbilitySystemComponent>> = find_for_node(&node);
        self.owner = component.and_then(|node| node.bind().entity());
        self.memory = Some(Memory::new(content.memory_vars, &content.memory_shape));
        self.content = Some(content);
    }
}
