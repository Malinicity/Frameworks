//! The node that runs one entity's conversations.
//!
//! Every function is one call of `dialogue_core` on this node's session. The
//! dialogues are the game's generated state machines; the actions they ask for
//! go through the gates of the other systems (`dialogue_core::bridge`), except
//! the two that belong to the quest journal, which the journal itself runs so
//! that it hears what it should.

use crate::act::perform_with;
use crate::bag::ItemBag;
use crate::content::{Content, content, current, fail, whole};
use crate::journal::QuestJournal;
use dialogue_core::bridge::Reads;
use dialogue_core::{Action, DialogueId, Flow, Input, Memory, Prompt, Segment, Session};
use gas_godot::{AbilitySystemComponent, find_for_node, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::rc::Rc;

mod actions;
mod memory;
mod text;

/// What an input came to once the actions it asked for had run.
enum Fed {
    /// The dialogue did not take the input; true when that ended it.
    Refused(bool),
    /// An action it asked for was refused and the dialogue stopped.
    Stopped,
    Went(Flow),
}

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
    content: Option<Rc<Content>>,
    owner: Option<gas_core::identity::EntityId>,
    /// The room for the actions of a call, lent while they run.
    actions: actions::Actions,
    /// The conversation whose end was told last.
    told: Option<DialogueId>,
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
    /// A call that comes back in from a notification of those actions is refused: the session
    /// waits for them. What is announced after them may call the runner again.
    fn feed(&mut self, input: Input) -> bool {
        if current(&self.content).is_none() || self.owner.is_none() {
            fail(&["RPG: the runner is not ready, or no content is installed."]);
            return false;
        }
        // A conversation that ended takes nothing more, and its end was already told.
        if self.memory.is_none() || self.session.as_ref().is_none_or(Session::is_over) {
            return false;
        }
        let Some(mut actions) = self.actions.lend() else {
            return false;
        };
        let fed = self.advance(input, &mut actions);
        self.actions.give_back(actions);
        match fed {
            Fed::Refused(over) => {
                fail(&["RPG: the dialogue was refused the input."]);
                if over {
                    self.tell_end();
                }
                false
            }
            Fed::Stopped => {
                self.tell_end();
                false
            }
            Fed::Went(flow) => {
                self.show(flow);
                true
            }
        }
    }

    fn advance(&mut self, input: Input, actions: &mut Vec<Action>) -> Fed {
        let (Some(content), Some(owner)) = (current(&self.content), self.owner) else {
            return Fed::Refused(false);
        };
        let (mut bag, journal) = (self.bag_node(), self.journal_node());
        let (Some(session), Some(memory)) = (self.session.as_mut(), self.memory.as_mut()) else {
            return Fed::Refused(false);
        };
        let log = journal.as_ref().and_then(|node| node.bind().log());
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
                session.advance(content.scripts.as_ref(), memory, &reads, actions, input)
            });
            advanced.ok().and_then(Result::ok)
        };
        let session_over = session.is_over();
        let Some(flow) = flow else {
            return Fed::Refused(session_over);
        };
        let done = self.run_actions(actions, &mut bag, journal);
        // A trade is all or nothing, and the line that shows its result waits for it.
        if let (Some(session), Some(memory)) = (self.session.as_mut(), self.memory.as_mut()) {
            if done {
                session.settle(memory);
            } else {
                session.refuse();
                return Fed::Stopped;
            }
        }
        Fed::Went(flow)
    }

    fn run_actions(
        &mut self,
        actions: &[Action],
        bag: &mut Option<Gd<ItemBag>>,
        journal: Option<Gd<QuestJournal>>,
    ) -> bool {
        let (Some(content), Some(owner)) = (current(&self.content), self.owner) else {
            return false;
        };
        let trades = actions
            .iter()
            .any(|action| matches!(action, Action::Trade { .. }));
        let mut all = true;
        let mut journal = journal;
        for (at, action) in actions.iter().enumerate() {
            let done = perform_with(
                &content,
                owner,
                &mut bag.as_mut(),
                &mut journal.as_mut(),
                *action,
            );
            if !done {
                all = false;
                let index = whole(at);
                self.signals().action_refused().emit(index);
            }
        }
        // A refused trade changed nothing: the bag has nothing new to tell.
        if (all || !trades)
            && let Some(bag) = bag.as_mut()
        {
            bag.signals().items_changed().emit();
        }
        all || !trades
    }

    fn show(&mut self, flow: Flow) {
        match flow {
            Flow::Ended => {
                self.tell_end();
            }
            Flow::Suspended(prompt) => match prompt {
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
            },
        }
    }

    /// Says a conversation is over, keeping which one for whoever hears it.
    fn tell_end(&mut self) {
        self.told = self.session.as_ref().map(Session::root);
        self.signals().dialogue_ended().emit();
    }

    fn is_named(&self, name: &str, dialogue: Option<DialogueId>) -> bool {
        current(&self.content).is_some_and(|content| {
            let mut talks = content.talks.iter();
            talks.any(|talk| talk.name == name && Some(talk.id) == dialogue)
        })
    }

    /// Whether the conversation under way is the one that began as `name`.
    pub fn runs_dialogue(&self, name: &str) -> bool {
        let under_way = self.session.as_ref().filter(|session| !session.is_over());
        self.is_named(name, under_way.map(Session::root))
    }

    /// Whether the conversation `dialogue_ended` last told of began as `name`.
    pub fn ended_dialogue(&self, name: &str) -> bool {
        self.is_named(name, self.told)
    }

    /// What the player is being asked: the session knows, the runner keeps no second copy.
    fn current_prompt(&self) -> Option<Prompt> {
        self.session.as_ref().and_then(Session::prompt)
    }

    fn visible(
        &self,
        n: i64,
    ) -> Option<(
        u8,
        &'static dialogue_core::Choice,
        dialogue_core::ChoiceState,
    )> {
        let Some(Prompt::Choices(set)) = self.current_prompt() else {
            return None;
        };
        set.visible().nth(usize::try_from(n).ok()?)
    }
}

#[godot_api(secondary)]
impl DialogueRunner {
    /// Starts a dialogue of the game by name; false if one is running or none has that name,
    /// or while the actions of a call are running.
    #[func]
    pub fn start_dialogue(&mut self, name: StringName) -> bool {
        let Some(content) = current(&self.content) else {
            fail(&["RPG: the runner is not ready, or no content is installed."]);
            return false;
        };
        if self.actions.is_lent() || self.is_running() {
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
        match self.current_prompt() {
            Some(Prompt::WaitEvent(waited)) if i64::from(waited) == key => {
                self.feed(Input::Event(waited))
            }
            _ => false,
        }
    }

    /// Goes on after a line was read or a wait is over; false, with nothing changed, while the
    /// dialogue asks for something else.
    #[func]
    pub fn continue_dialogue(&mut self) -> bool {
        if matches!(
            self.current_prompt(),
            Some(Prompt::WaitEvent(_) | Prompt::Choices(_) | Prompt::Input(_))
        ) {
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

    /// Answers the question on screen; false while none is.
    #[func]
    pub fn submit_text(&mut self, text: GString) -> bool {
        if !matches!(self.current_prompt(), Some(Prompt::Input(_))) {
            return false;
        }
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
        match self.current_prompt() {
            Some(Prompt::Line { speaker, .. }) => i64::from(speaker.0),
            _ => -1,
        }
    }

    #[func]
    pub fn current_line(&self) -> GString {
        match self.current_prompt() {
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
        let Some(Prompt::Line { text, .. }) = self.current_prompt() else {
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
        match self.current_prompt() {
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
        let memory = Memory::new(content.memory_vars, &content.memory_shape);
        self.memory = Some(memory.with_schema(content.memory_schema));
        self.content = Some(content);
    }
}
