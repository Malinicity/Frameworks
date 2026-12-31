//! What a running tree reaches beyond its own node: the game lent to it, what
//! the actor holds, and the actions and dialogues its states ask for.

use crate::probe::position_of;
use crate::runner::{ENDED, StateTreeRunner};
use crate::{fail, find};
use dialogue_core::Action;
use gas_core::world::AbilityDefinition;
use gas_godot::with_world;
use godot::prelude::*;
use rpg_godot::{DialogueRunner, ItemBag, QuestJournal};
use states_core::{
    Actor, CompiledTree, Derived, Duty, Holdings, MAX_TASKS, Reads, StateId, TreeCode,
};
use std::rc::Rc;

/// What the actor holds, asked of its nodes one question at a time: the tree
/// tells signals while it runs, and no node stays borrowed for whoever hears them.
struct Held {
    bag: Option<Gd<ItemBag>>,
    journal: Option<Gd<QuestJournal>>,
    /// Where its body stands, asked only for a tree that reads a distance.
    at: Option<[f64; 3]>,
}

/// Whether the tree reads how far its actor is from a place.
fn measures(code: &dyn TreeCode) -> bool {
    let mut read = code.derived().iter();
    read.any(|held| matches!(held.1, Derived::Distance(_)))
}

impl Holdings for Held {
    fn position(&self) -> Option<[f64; 3]> {
        self.at
    }
    fn item_count(&self, key: u32) -> i64 {
        let bag = self.bag.as_ref().filter(|bag| bag.is_instance_valid());
        bag.map_or(0, |bag| i64::from(bag.bind().units_of(key)))
    }
    fn counts_items(&self) -> bool {
        self.bag.is_some()
    }
    fn quest_state(&self, key: u32) -> u8 {
        let journal = self.journal.as_ref();
        let journal = journal.filter(|journal| journal.is_instance_valid());
        journal.map_or(0, |journal| journal.bind().state_of(key))
    }
    fn ability(&self, key: u32) -> Option<Rc<AbilityDefinition>> {
        rpg_godot::ability_of(key)
    }
}

impl StateTreeRunner {
    fn node<T: GodotClass + Inherits<Node>>(&self, path: &NodePath) -> Option<Gd<T>> {
        self.base().get_node_or_null(path)?.try_cast::<T>().ok()
    }

    /// Whether the node has what the tree of the run about to be put in place
    /// reads, or says which is missing.
    pub(crate) fn supplied(&self, live: Option<&CompiledTree>) -> bool {
        let lacking = self.lacking(live);
        if let Some(why) = lacking {
            fail(why);
        }
        lacking.is_none()
    }

    /// The same of the run about to tick, as a node can be freed under it. Said
    /// once each time, since the engine asks again every frame.
    pub(crate) fn still_supplied(&mut self) -> bool {
        let lacking = self.lacking(self.run.as_ref());
        if let Some(why) = lacking
            && !self.starved
        {
            fail(why);
        }
        self.starved = lacking.is_some();
        lacking.is_none()
    }

    /// What is missing of what the tree reads: without it a count or a quest
    /// would be read as zero, and a rule could pass by accident. The tree is
    /// that of `live`, else of a kept run, else the named one.
    fn lacking(&self, live: Option<&CompiledTree>) -> Option<&'static str> {
        let code = |run: &CompiledTree| run.tree().code();
        let kept = || self.kept.borrow().as_ref().map(|held| code(&held.run));
        let named = || find(&self.tree_name.to_string());
        let Some(tree) = live.map(code).or_else(kept).or_else(named) else {
            // Binding says that there is no tree.
            return None;
        };
        let reads = Reads::of(tree);
        if reads.items && self.node::<ItemBag>(&self.bag).is_none() {
            return Some(
                "STATES: the tree reads items and there is no ItemBag at the runner's bag path.",
            );
        }
        if reads.quests && self.node::<QuestJournal>(&self.journal).is_none() {
            return Some(
                "STATES: the tree reads quests and there is no QuestJournal at the runner's journal path.",
            );
        }
        if measures(tree) && self.body_at(tree).is_none() {
            return Some(
                "STATES: the tree reads how far a place is and no node with a place is the runner or above it.",
            );
        }
        None
    }

    fn body_at(&self, tree: &dyn TreeCode) -> Option<[f64; 3]> {
        let node = || self.base().clone().upcast::<Node>();
        measures(tree).then(|| position_of(node())).flatten()
    }

    /// Hear the end of the dialogues this node may start.
    pub(crate) fn listen(&mut self) {
        let Some(mut dialogue) = self.node::<DialogueRunner>(&self.dialogue) else {
            return;
        };
        let heard = self.to_gd().callable("hear_dialogue_ended");
        if dialogue.connect("dialogue_ended", &heard) != godot::global::Error::OK {
            fail("STATES: the dialogue runner could not be listened to.");
        }
    }

    /// Run `work` on the tree with the game lent to it. Nothing when the world
    /// is busy.
    pub(crate) fn lend<R>(
        &mut self,
        run: &mut CompiledTree,
        work: impl FnOnce(&mut CompiledTree, &mut Actor<'_>) -> R,
    ) -> Option<R> {
        let held = Held {
            bag: self.node::<ItemBag>(&self.bag),
            journal: self.node::<QuestJournal>(&self.journal),
            at: self.body_at(run.tree().code()),
        };
        let owner = self.owner;
        self.lent = true;
        let done = {
            let _guard = self.base_mut();
            with_world(|world| {
                let holdings: &dyn Holdings = &held;
                let mut actor = Actor {
                    gas: world,
                    owner,
                    holdings: Some(holdings),
                    observed: Default::default(),
                };
                work(run, &mut actor)
            })
        };
        self.lent = false;
        done.ok()
    }

    /// What the game says now of the variable at `at`; not a number when there
    /// is nothing to read it from or the tree does not run.
    pub(crate) fn ask_game(&self, at: usize) -> f64 {
        let Some(run) = self.run.as_ref() else {
            return f64::NAN;
        };
        let held = Held {
            bag: self.node::<ItemBag>(&self.bag),
            journal: None,
            at: self.body_at(run.tree().code()),
        };
        let owner = self.owner;
        let mut number = f64::NAN;
        let asked = with_world(|world| {
            let holdings: &dyn Holdings = &held;
            let mut actor = Actor {
                gas: world,
                owner,
                holdings: Some(holdings),
                observed: Default::default(),
            };
            number = run.tree().number(at, &mut actor, run.memory());
        });
        if asked.is_err() {
            fail("STATES: the game is busy and cannot be read.");
        }
        number
    }

    /// Do what the state at `state` asks of another system for its task.
    pub(crate) fn duty(&mut self, state: StateId, task: u8) {
        match self.code.and_then(|code| code.duty(state, task)) {
            Some(Duty::Act(action)) => {
                let done = self.act(action);
                self.answer(state, task, done);
            }
            Some(Duty::Talk(name)) => self.talk(state, task, name),
            Some(Duty::Query(name, into)) => self.seek(state, task, name, into),
            Some(Duty::Watch(name, sight)) => self.watch(state, task, name, sight),
            Some(Duty::Aim {
                ability,
                event,
                target,
            }) => self.aim(state, task, ability, event, usize::from(target)),
            None => self.answer(state, task, false),
        }
    }

    pub(crate) fn answer(&mut self, state: StateId, task: u8, ok: bool) {
        let run = self.run.as_mut();
        let waited = run.is_some_and(|run| run.memory_mut().complete_duty(state, task, ok));
        if waited && self.ended.len() < ENDED {
            self.ended.push((state, ok));
        }
    }

    fn act(&mut self, action: Action) -> bool {
        let mut bag = self.node::<ItemBag>(&self.bag);
        let mut journal = self.node::<QuestJournal>(&self.journal);
        let Some(owner) = self.owner else {
            return false;
        };
        let _guard = self.base_mut();
        rpg_godot::perform(owner, bag.as_mut(), journal.as_mut(), action)
    }

    fn talk(&mut self, state: StateId, task: u8, name: &str) {
        let Some(mut dialogue) = self.node::<DialogueRunner>(&self.dialogue) else {
            fail("STATES: a state runs a dialogue and the node has no dialogue runner.");
            self.answer(state, task, false);
            return;
        };
        if self.talking.is_empty() {
            self.dialogue_over = false;
        }
        self.talking.push((state, task));
        let started = {
            let _guard = self.base_mut();
            dialogue.bind_mut().start_dialogue(StringName::from(name))
        };
        if !started {
            self.talking.retain(|held| *held != (state, task));
            self.answer(state, task, false);
        }
    }

    /// The dialogue the task at this place of a state talks through.
    fn talk_of(&self, state: StateId, task: u8) -> Option<&'static str> {
        match self.code?.duty(state, task)? {
            Duty::Talk(name) => Some(name),
            _ => None,
        }
    }

    /// The tasks of the dialogues that ended since the last tick succeed. One
    /// whose own dialogue is gone without having ended, such as one a restore
    /// did not bring back, fails: another conversation is not waited for.
    pub(crate) fn finish_talks(&mut self) {
        if self.talking.is_empty() {
            return;
        }
        let ended = std::mem::take(&mut self.dialogue_over);
        if !ended && let Some(dialogue) = self.node::<DialogueRunner>(&self.dialogue) {
            let dialogue = dialogue.bind();
            let mut owed = self.talking.iter();
            let under_way = owed.any(|(state, task)| {
                let name = self.talk_of(*state, *task);
                name.is_some_and(|name| dialogue.runs_dialogue(name))
            });
            if under_way {
                return;
            }
        }
        let mut talking = std::mem::take(&mut self.talking);
        for (state, task) in talking.drain(..) {
            self.answer(state, task, ended);
        }
        // Keep the room for the next ones.
        self.talking = talking;
    }

    /// A state that was left takes its own dialogue with it, and no other.
    pub(crate) fn cancel_left(&mut self) {
        let run = self.run.as_ref();
        let waits = |held: &(StateId, u8)| {
            run.is_some_and(|run| {
                let mut owed = run.memory().pending();
                owed.any(|(state, task, name)| name.is_none() && (state, task) == *held)
            })
        };
        let dialogue = self.node::<DialogueRunner>(&self.dialogue);
        let mine = dialogue.as_ref().is_some_and(|dialogue| {
            let dialogue = dialogue.bind();
            let mut left = self.talking.iter().filter(|held| !waits(held));
            left.any(|(state, task)| {
                let name = self.talk_of(*state, *task);
                name.is_some_and(|name| dialogue.runs_dialogue(name))
            })
        });
        self.talking.retain(waits);
        if let Some(mut dialogue) = dialogue.filter(|_| mine) {
            let _guard = self.base_mut();
            dialogue.bind_mut().cancel_dialogue();
        }
    }

    /// After a restore: the dialogues still owed are waited for, not restarted,
    /// and one that a replaced task talked through and nothing waits for now is
    /// cancelled.
    pub(crate) fn wait_for_restored(&mut self, name: &str) {
        let replaced = std::mem::replace(&mut self.talking, Vec::with_capacity(MAX_TASKS));
        self.dialogue_over = false;
        if let (Some(run), Some(code)) = (self.run.as_ref(), find(name)) {
            for (state, task, game) in run.memory().pending() {
                let talk = matches!(code.duty(state, task), Some(Duty::Talk(_)));
                if game.is_none() && talk {
                    self.talking.push((state, task));
                }
            }
        }
        let dialogue = self.node::<DialogueRunner>(&self.dialogue);
        let left = dialogue.as_ref().is_some_and(|dialogue| {
            let dialogue = dialogue.bind();
            let mut names = replaced
                .iter()
                .filter_map(|(state, task)| self.talk_of(*state, *task));
            names.any(|name| {
                let mut owed = self.talking.iter();
                dialogue.runs_dialogue(name)
                    && !owed.any(|(state, task)| self.talk_of(*state, *task) == Some(name))
            })
        });
        if let Some(mut dialogue) = dialogue.filter(|_| left) {
            let _guard = self.base_mut();
            dialogue.bind_mut().cancel_dialogue();
        }
    }
}

#[godot_api(secondary)]
impl StateTreeRunner {
    /// Told by the dialogue runner this node listens to.
    #[func]
    fn hear_dialogue_ended(&mut self) {
        let Some(dialogue) = self.node::<DialogueRunner>(&self.dialogue) else {
            return;
        };
        let dialogue = dialogue.bind();
        let mine = self.talking.iter().any(|(state, task)| {
            let name = self.talk_of(*state, *task);
            name.is_some_and(|name| dialogue.ended_dialogue(name))
        });
        self.dialogue_over |= mine;
    }
}
