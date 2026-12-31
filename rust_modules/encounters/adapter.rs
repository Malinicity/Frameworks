//! `EnemyAdapter`, the node `Adapter` of the enemy scene: hands the state tree
//! what only the engine knows of this enemy and does what its tasks ask. The
//! tree decides.

use godot::classes::{CharacterBody3D, INode, Object};
use godot::global::godot_error;
use godot::prelude::*;

use super::director::{EncounterDirector, GROUP, PLAYER_GROUP};
use super::rules;
use super::tasks::Task;
use crate::data::{self, AiRole, ArchetypeRow, EncounterRuleRow};
use crate::modules::combat::actor::CombatActor;
use crate::modules::combat::asc::Asc;
use crate::modules::combat::world::Other;

/// `Object.CONNECT_DEFERRED`: a signal is heard after the tree has finished its tick.
const DEFERRED: i64 = 1;

#[derive(Clone)]
pub struct Me {
    pub body: Gd<CharacterBody3D>,
    pub asc: Asc,
    pub actor: Gd<CombatActor>,
    pub brain: Gd<Node>,
    pub row: ArchetypeRow,
    pub rule: EncounterRuleRow,
}

impl Me {
    pub fn call_brain(&self, method: &str, args: &[Variant]) -> Variant {
        let mut brain = self.brain.clone();
        match brain.try_call(method, args) {
            Ok(answer) => answer,
            Err(error) => {
                godot_error!("encounters: the tree refused {method}: {error}");
                Variant::nil()
            }
        }
    }

    fn number(&self, name: &str, value: f64) {
        let args = [GString::from(name).to_variant(), value.to_variant()];
        self.call_brain("set_number_variable", &args);
    }

    pub fn place(&self, name: &str) -> Option<Vector3> {
        let args = [GString::from(name).to_variant()];
        self.call_brain("place_variable", &args).try_to().ok()
    }

    fn connect(node: &Gd<Node>, signal: &str, heard: Callable) {
        let mut node = node.clone();
        let args = [
            StringName::from(signal).to_variant(),
            heard.to_variant(),
            DEFERRED.to_variant(),
        ];
        node.call("connect", &args);
    }

    /// Whether the grant of this number is one of the ability `action`.
    fn granted(&self, action: &str, number: i64) -> bool {
        let mut asc = self.asc.0.clone();
        let grants = asc.call("ability_grants", &[StringName::from(action).to_variant()]);
        let Ok(size) = grants.call("size", &[]).try_to::<i64>() else {
            return false;
        };
        (0..size).any(|at| {
            let grant = grants.call("get", &[at.to_variant()]);
            grant.try_to::<Gd<Object>>().is_ok_and(|mut grant| {
                let held = grant.call("number", &[]).try_to::<i64>();
                held.is_ok_and(|held| held == number)
            })
        })
    }
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct EnemyAdapter {
    me: Option<Me>,
    pub(super) task: Option<Task>,
    started: bool,
    base: Base<Node>,
}

#[godot_api]
impl INode for EnemyAdapter {
    fn physics_process(&mut self, _delta: f64) {
        if self.me.is_none() {
            self.me = self.set_up();
        }
        let Some(me) = self.me.clone() else {
            return;
        };
        if me.asc.has_tag("State.Dead") {
            self.task = None;
            return;
        }
        if !self.started {
            self.start(&me);
        }
        self.feed(&me);
        self.work(&me);
    }
}

#[godot_api]
impl EnemyAdapter {
    #[func]
    fn task_started(&mut self, name: GString) {
        self.task = Some(Task::new(name.to_string()));
    }

    /// The minion of a call comes when the call is paid, not when it starts.
    #[func]
    fn committed(&mut self, notice: Gd<Object>) {
        let Some(me) = self.me.clone() else {
            return;
        };
        let mut notice = notice;
        let done = notice.call("commit_succeeded", &[]).try_to::<i64>();
        if !done.is_ok_and(|done| done == 1) {
            return;
        }
        let grant = notice.call("grant_ref", &[]).try_to::<Gd<Object>>();
        let Ok(number) = grant.and_then(|mut grant| grant.call("number", &[]).try_to::<i64>())
        else {
            godot_error!("encounters: a commit names no grant");
            return;
        };
        let calls = me.row.actions.iter().any(|action| {
            data::action_motion::row(action).is_some_and(|row| row.calls_summons)
                && me.granted(action, number)
        });
        if !calls {
            return;
        }
        let Some(mut director) = self.director() else {
            return;
        };
        let archetype = me.actor.get("archetype").try_to::<GString>();
        match archetype {
            Ok(archetype) => director
                .bind_mut()
                .summon(&me.body, &archetype.to_string()),
            Err(error) => godot_error!("encounters: a caller has no archetype: {error}"),
        }
    }
}

impl EnemyAdapter {
    pub(super) fn player(&self) -> Option<Other> {
        self.base()
            .get_tree()
            .get_first_node_in_group(PLAYER_GROUP)
            .and_then(|node| node.try_cast::<CharacterBody3D>().ok())
            .and_then(Other::of)
            .filter(Other::alive)
    }

    pub(super) fn director(&self) -> Option<Gd<EncounterDirector>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(GROUP)
            .and_then(|node| node.try_cast::<EncounterDirector>().ok())
    }

    /// `None` until the combat actor has set itself up.
    fn set_up(&mut self) -> Option<Me> {
        let node = self.to_gd().upcast::<Node>();
        let body = node.get_parent()?.try_cast::<CharacterBody3D>().ok()?;
        let actor = body.try_get_node_as::<CombatActor>("Combat")?;
        if !actor.bind().alive() {
            return None;
        }
        let asc = Asc(body.get_node_or_null("ASC")?);
        let brain = body.get_node_or_null("Brain")?;
        let archetype = actor.get("archetype").try_to::<GString>().ok()?;
        Some(Me {
            row: rules::archetype(&archetype.to_string())?,
            rule: rules::encounter_rule()?,
            body,
            asc,
            actor,
            brain,
        })
    }

    fn start(&mut self, me: &Me) {
        self.started = true;
        let this = self.to_gd();
        Me::connect(&me.brain, "task_started", this.callable("task_started"));
        Me::connect(&me.asc.0, "ability_committed", this.callable("committed"));
        let started = me.call_brain("start", &[]).try_to::<bool>();
        if !started.is_ok_and(|started| started) {
            godot_error!("encounters: the tree of {} did not start", me.body.get_name());
        }
        // Where it was staged: the tree measures `Away` to it.
        let home = me.body.get_global_position().to_variant();
        me.call_brain(
            "set_place_variable",
            &[GString::from("Home").to_variant(), home],
        );
        tune(me);
    }

    /// What the tree cannot read for itself.
    fn feed(&self, me: &Me) {
        if me.row.role == AiRole::Summoner {
            let room = self
                .director()
                .map_or(0, |director| director.bind().call_room(&me.body));
            me.number("CallRoom", room as f64);
        }
    }
}

/// The numbers of this enemy's rows, once: one tree serves every archetype.
fn tune(me: &Me) {
    let row = &me.row;
    let first = row.actions.first();
    let Some(motion) = first.and_then(|action| data::action_motion::row(action)) else {
        godot_error!("encounters: {} has no first action", me.body.get_name());
        return;
    };
    let ranged = matches!(row.role, AiRole::Ranged | AiRole::Caster | AiRole::Summoner);
    for (name, value) in [
        ("Ranged", f64::from(u8::from(ranged))),
        ("Reach", motion.range),
        ("Trigger", row.trigger_range),
        ("Leash", row.leash_range),
        ("LoseSight", row.lose_sight_seconds),
    ] {
        me.number(name, value);
    }
}
