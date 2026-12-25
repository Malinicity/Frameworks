//! A small combat told in order: a hero strikes a foe, pays for it, waits out
//! the cooldown, and runs dry. Every line it prints is a receipt of the world.

mod generated {
    // Written by the compiler from the sample's dialogue documents.
    include!("../generated/content.rs");
}
mod ask;
mod audit;
mod bag;
mod cues;
mod exclusion;
mod extra;
mod journal;
mod listen;
mod network;
mod nodes;
mod rules;
mod speech;

use cues::Impact;
use gas_core::cues::CueFlags;
use gas_core::identity::{AbilityHandle, AttributeId, EntityId};
use gas_core::signals::EventData;
use gas_core::world::{ActivationContext, ActivationError, GrantOptions};
use gas_godot::{
    AbilitySystemComponent, bind_handler, failure_tag, library, pooled_count, with_world,
};
use godot::classes::{DisplayServer, INode, Node};
use godot::prelude::*;
use network::Part;
use rules::{COOLDOWN_SECONDS, EVENT, FLASH, HEALTH, IMPACT, MANA};
use std::cell::Cell;
use std::rc::Rc;

struct Sample;

// The engine requires the registration of a library to be an `unsafe` trait
// implementation.
#[gdextension]
unsafe impl ExtensionLibrary for Sample {
    fn on_stage_init(stage: InitStage) {
        if stage == InitStage::Scene {
            rules::install();
        }
    }

    fn on_stage_deinit(stage: InitStage) {
        if stage == InitStage::Scene {
            rpg_godot::forget_game();
            states_godot::forget();
        }
    }
}

fn say(line: &str) {
    godot::global::print(&[GString::from(line).to_variant()]);
}

fn expect(name: &str, holds: bool) -> bool {
    say(&[if holds { "ok " } else { "FAIL " }, name].concat());
    holds
}

fn read(entity: EntityId, attribute: AttributeId) -> Option<f64> {
    let read = with_world(|world| world.attributes(entity)?.current(attribute));
    read.ok().flatten()
}

/// What one strike came to: the failure the game was told, or nothing.
type Struck = Result<(), ActivationError>;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct ActionSample {
    base: Base<Node>,
    clock: f64,
    since_hit: f64,
    step: u32,
    strike: Option<AbilityHandle>,
    failed: bool,
    part: Option<Part>,
    /// The last state this process said over the wire.
    said: String,
    /// Times the impact cue played, counted by its handler.
    impacts: Rc<Cell<u32>>,
    /// What the nodes of the cores and of the hero said, heard through their signals.
    ears: Option<listen::Ears>,
    timed: Option<cues::Timed>,
}

impl ActionSample {
    fn entity(&self, path: &str) -> Option<EntityId> {
        let found = self
            .base()
            .try_get_node_as::<AbilitySystemComponent>(path)?;
        found.bind().entity()
    }

    fn grant(&mut self, hero: EntityId) {
        let Some(definition) = library().and_then(|held| held.find_ability("Strike").cloned())
        else {
            return;
        };
        let granted = with_world(|world| world.grant(hero, &definition, GrantOptions::default()));
        self.strike = granted.ok().and_then(Result::ok);
    }

    fn strike(&self, foe: EntityId) -> Option<Struck> {
        let handle = self.strike?;
        let told = with_world(|world| {
            let tag = world.table().find(EVENT)?;
            let mut event = EventData::new(tag);
            event.target = Some(foe);
            let context = ActivationContext::from_event(event);
            Some(world.try_activate(handle, context).map(|_| ()))
        });
        told.ok().flatten()
    }

    /// The joining process only watches: it passes when the foe it sees
    /// lost the health the authority took.
    fn watch_authority(&mut self) {
        if self.step > 0 {
            return;
        }
        let foe = self.entity("Foe/AbilitySystemComponent");
        if foe.and_then(|foe| read(foe, HEALTH)) == Some(50.0) {
            say("ok client_converged_over_enet");
            self.step = 1;
        } else if self.clock > 20.0 {
            say("FAIL client_never_converged");
            self.step = 1;
        }
    }

    /// With `--soak` the authority goes on changing the foe, ten times a second,
    /// so a long run has something to replicate.
    fn keep_hitting(&mut self, delta: f64) {
        if !network::soaking() {
            return;
        }
        self.since_hit += delta;
        if self.since_hit < 0.1 {
            return;
        }
        self.since_hit = 0.0;
        let foe = self.entity("Foe/AbilitySystemComponent");
        let damage = library().and_then(|held| held.find_effect("Damage").cloned());
        if let (Some(foe), Some(damage)) = (foe, damage) {
            let _ = with_world(|world| world.apply(foe, None, &damage, 1.0));
        }
    }

    fn note(&mut self, name: &str, holds: bool) {
        self.failed |= !expect(name, holds);
    }

    fn ears(&self) -> Option<listen::Ears> {
        let node = |path: &str| self.base().try_get_node_as::<Node>(path);
        Some(listen::Ears::connect(
            &node("Hero/Bag")?,
            &node("Hero/Journal")?,
            &node("Hero/Talk")?,
            &node("Hero/AbilitySystemComponent")?,
        ))
    }

    fn by_talk(&mut self) {
        let Some(runner) = self.base().try_get_node_as::<Node>("Hero/Talk") else {
            self.note("talk_node_found", false);
            return;
        };
        for (name, holds) in speech::smith(runner.clone())
            .into_iter()
            .chain(speech::greeter(runner))
        {
            self.note(name, holds);
        }
    }

    /// The members nothing else reaches: the component by name, the cue, reticle and
    /// overlay nodes, and the memory of the runner.
    fn by_nodes(&mut self) {
        let node = |path: &str| self.base().try_get_node_as::<Node>(path);
        let found = (
            node("Hero/AbilitySystemComponent"),
            node("Foe/AbilitySystemComponent"),
            node("Hero/Talk"),
            node("Hero/Bag"),
        );
        let (Some(hero), Some(foe), Some(talk), Some(bag)) = found else {
            self.note("node_receipts_found", false);
            return;
        };
        let Some(ears) = self.ears.take() else {
            self.note("ears_listening", false);
            return;
        };
        let hero_node = hero.clone();
        let mut receipts = nodes::component(hero.clone(), foe, &ears);
        receipts.extend(nodes::refusal(talk.clone(), hero, &ears));
        receipts.extend(nodes::presentation(&ears));
        receipts.extend(nodes::produced(hero_node.clone()));
        receipts.extend(audit::lost::events(hero_node.clone(), &ears));
        receipts.extend(nodes::memory(talk, bag));
        receipts.extend(extra::conditions(hero_node, &ears));
        ears.tell();
        self.ears = Some(ears);
        for (name, holds) in receipts {
            self.note(name, holds);
        }
    }

    /// A periodic effect on the hero, so that its executions are heard later.
    fn poison_hero(&mut self) {
        let Some(hero) = self
            .base()
            .try_get_node_as::<Node>("Hero/AbilitySystemComponent")
        else {
            return;
        };
        let mut asc = hero.clone().upcast::<Object>();
        let sent = asc.call(
            "apply_effect_to",
            &[
                hero.to_variant(),
                StringName::from("Poison").to_variant(),
                1.0.to_variant(),
            ],
        );
        self.note(
            "hero_is_poisoned_for_a_while",
            matches!(sent.try_to::<bool>(), Ok(true)),
        );
    }

    fn by_pack(&mut self) {
        let bag = self.base().try_get_node_as::<Node>("Hero/Bag");
        let journal = self.base().try_get_node_as::<Node>("Hero/Journal");
        let chest = self.base().try_get_node_as::<Node>("Foe/Chest");
        let hero = self
            .base()
            .try_get_node_as::<Node>("Hero/AbilitySystemComponent");
        let (Some(bag), Some(journal), Some(chest), Some(hero)) = (bag, journal, chest, hero)
        else {
            self.note("pack_nodes_found", false);
            return;
        };
        for (name, holds) in bag::bag(bag.clone()) {
            self.note(name, holds);
        }
        for (name, holds) in bag::layout(bag.clone(), chest.clone()) {
            self.note(name, holds);
        }
        for (name, holds) in journal::journal(journal, bag.clone(), hero.clone()) {
            self.note(name, holds);
        }
        let foe = self
            .base()
            .try_get_node_as::<Node>("Foe/AbilitySystemComponent");
        let owner = self.base().try_get_node_as::<Node>("Hero");
        let (Some(foe), Some(owner)) = (foe, owner) else {
            self.note("audit_nodes_found", false);
            return;
        };
        for (name, holds) in audit::all(bag, chest, foe, hero, owner) {
            self.note(name, holds);
        }
    }

    /// What a graph does: ask the component by the names the game declared,
    /// through the engine, with nothing typed.
    fn by_name(&mut self) {
        let hero = self
            .base()
            .try_get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
        let foe = self
            .base()
            .try_get_node_as::<AbilitySystemComponent>("Foe/AbilitySystemComponent");
        let (Some(hero), Some(foe)) = (hero, foe) else {
            self.note("facade_nodes_found", false);
            return;
        };
        let mut hero = hero.upcast::<Object>();
        let mut foe = foe.upcast::<Object>();
        let name = |text: &str| StringName::from(text).to_variant();
        let before = foe.call("get_attribute", &[name("Health")]);
        let hit = foe.call("apply_effect", &[name("Damage"), 1.0.to_variant()]);
        let after = foe.call("get_attribute", &[name("Health")]);
        self.note(
            "facade_effect_applied",
            matches!(hit.try_to::<bool>(), Ok(true)),
        );
        self.note(
            "facade_attribute_read",
            matches!((before.try_to::<f64>(), after.try_to::<f64>()), (Ok(was), Ok(now)) if was - now == 25.0),
        );
        let added = hero.call("add_loose_tag", &[name(EVENT)]);
        let held = hero.call("has_tag", &[name(EVENT)]);
        let dropped = hero.call("remove_loose_tag", &[name(EVENT)]);
        let gone = hero.call("has_tag", &[name(EVENT)]);
        let tagged = [added, held, dropped]
            .iter()
            .all(|answer| matches!(answer.try_to::<bool>(), Ok(true)));
        self.note(
            "facade_tag_round_trip",
            tagged && matches!(gone.try_to::<bool>(), Ok(false)),
        );
        let has = hero.call("has_ability", &[name("Strike")]);
        let missing = foe.call("has_ability", &[name("Strike")]);
        self.note(
            "facade_ability_lookup",
            matches!(
                (has.try_to::<bool>(), missing.try_to::<bool>()),
                (Ok(true), Ok(false))
            ),
        );
        let sent = hero.call("send_gameplay_event", &[name(EVENT), 1.0.to_variant()]);
        self.note(
            "facade_event_sent",
            matches!(sent.try_to::<bool>(), Ok(true)),
        );
    }

    fn script(&mut self, hero: EntityId, foe: EntityId) {
        let struck = self.strike(foe);
        match self.step {
            0 => {
                self.poison_hero();
                self.timed = Some(cues::Timed::play(self.base().clone().upcast()));
                self.note("first_strike_lands", struck == Some(Ok(())));
                self.note("foe_lost_health", read(foe, HEALTH) == Some(75.0));
                self.note("hero_paid_mana", read(hero, MANA) == Some(30.0));
                self.note("impact_cue_played", self.impacts.get() == 1);
            }
            1 => {
                let refused = Some(Err(ActivationError::OnCooldown));
                self.note("second_strike_waits", struck == refused);
                self.note(
                    "refusal_has_a_tag",
                    !failure_tag(ActivationError::OnCooldown).is_empty(),
                );
                self.note("nothing_was_taken", read(foe, HEALTH) == Some(75.0));
            }
            2 => {
                self.note("strike_after_cooldown", struck == Some(Ok(())));
                self.note("foe_health_again", read(foe, HEALTH) == Some(50.0));
            }
            _ => {
                let dry = Some(Err(ActivationError::InsufficientResources));
                self.note("no_mana_no_strike", struck == dry);
                self.note("mana_left", read(hero, MANA) == Some(10.0));
                self.note("impact_cue_twice", self.impacts.get() == 2);
                self.note("flash_scene_returned_to_pool", pooled_count(FLASH) > 0);
                let ended = self.timed.take().is_some_and(cues::Timed::ended_once);
                self.note("cue_timer_ends_only_its_own_playback", ended);
                self.by_name();
                self.by_talk();
                self.by_pack();
                let heard = self
                    .ears
                    .as_ref()
                    .map_or_else(Vec::new, listen::Ears::report);
                for (name, holds) in heard {
                    self.note(name, holds);
                }
                self.by_nodes();
                for (name, holds) in exclusion::receipts() {
                    self.note(name, holds);
                }
                say(if self.failed {
                    "FAIL action_sample"
                } else {
                    "ok action_sample_passed"
                });
                if self.part == Some(Part::Alone)
                    && DisplayServer::singleton().get_name() == "headless"
                {
                    self.base().get_tree().quit();
                }
            }
        }
        self.step += 1;
    }
}

#[godot_api]
impl INode for ActionSample {
    fn ready(&mut self) {
        self.ears = self.ears();
        if let Some(hero) = self.entity("Hero/AbilitySystemComponent") {
            self.grant(hero);
        }
        let heard = Rc::clone(&self.impacts);
        let flags = CueFlags::default();
        self.note(
            "impact_cue_bound",
            bind_handler(IMPACT, flags, Rc::new(Impact(heard))),
        );
        self.note("flash_scene_bound", cues::bind_flash());
        let part = network::part();
        self.part = Some(part);
        if part != Part::Alone {
            let node = self.base().clone().upcast::<Node>();
            self.note("wire_opened", network::open(&node, part));
            self.note("entities_shared", network::share(&node));
        }
    }

    fn process(&mut self, delta: f64) {
        // The story starts once there is someone to tell it to.
        if self.part == Some(Part::Host) && network::alone(&self.base()) {
            return;
        }
        self.clock += delta;
        if self.part != Some(Part::Alone) {
            let hero = self.entity("Hero/AbilitySystemComponent");
            network::tell(
                hero.zip(self.entity("Foe/AbilitySystemComponent")),
                &mut self.said,
            );
        }
        if self.part == Some(Part::Join) {
            self.watch_authority();
            return;
        }
        let strike_again = 1.0 + COOLDOWN_SECONDS + 0.5;
        let due = [
            0.5,
            1.0,
            strike_again,
            strike_again + COOLDOWN_SECONDS + 0.5,
        ];
        let Some(at) = due.get(self.step as usize) else {
            self.keep_hitting(delta);
            return;
        };
        if self.clock < *at {
            return;
        }
        let hero = self.entity("Hero/AbilitySystemComponent");
        let foe = self.entity("Foe/AbilitySystemComponent");
        if let (Some(hero), Some(foe)) = (hero, foe) {
            self.script(hero, foe);
        }
    }
}
