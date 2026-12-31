//! A state that aims an ability waits until the cast ends: a normal end, a
//! cancel, a refusal, leaving the state and a restore in the middle of it.

use crate::drive::tick;
use crate::{active, check, trade};
use dialogue_core::bridge::Keys;
use gas_core::identity::{AbilityHandle, ActivationId};
use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, Flow, GrantOptions, Limits, World,
    WorldConfig,
};
use gas_godot::{AbilitySystemComponent, engine_stream, with_world};
use godot::classes::Node;
use godot::prelude::*;
use states_godot::StateTreeRunner;
use std::cell::RefCell;
use std::rc::Rc;

/// A cast that goes on until somebody ends it.
struct Holding;

impl Ability for Holding {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Waiting
    }
}

fn holding() -> Rc<AbilityDefinition> {
    Rc::new(AbilityDefinition::new(Rc::new(|| {
        Some(Box::new(Holding) as Box<dyn Ability>)
    })))
}

/// The world, the one ability an aim names and the written trees.
pub(crate) fn install(mut tags: TagDeclarations) -> Option<()> {
    tags.add("Talk.Aimed").ok()?;
    let table = TagTable::build(&tags).ok()?;
    let aimed = table.find("Talk.Aimed")?;
    let world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(engine_stream()),
    })
    .ok()?;
    let mut content = trade::content()?;
    content.keys = Keys {
        tags: vec![aimed],
        abilities: vec![holding()],
    };
    rpg_godot::install_game(world, Library::default(), content).ok()?;
    states_godot::install(crate::written::TREES, &[]);
    Some(())
}

/// The runs of the grant that are going.
fn runs(handle: AbilityHandle) -> Vec<ActivationId> {
    let runs = with_world(|world| {
        let rows = world.activation_scopes(handle);
        rows.map(|row| row.activation).collect::<Vec<_>>()
    });
    runs.into_iter().flatten().collect()
}

fn end(handle: AbilityHandle, succeeded: bool) {
    let ended = with_world(|world| world.end_ability(handle, succeeded));
    check("the_world_is_free", ended.is_ok());
}

struct Scene {
    runner: Gd<StateTreeRunner>,
    prey: Gd<Node>,
    handle: AbilityHandle,
    ended: Rc<RefCell<Vec<(String, bool)>>>,
}

impl Scene {
    /// Start the hunt and name the prey, so the next tick strikes.
    async fn strike(&mut self) -> bool {
        self.runner.bind_mut().stop();
        self.ended.borrow_mut().clear();
        let started = self.runner.bind_mut().start();
        let prey = Some(self.prey.clone());
        let named = self
            .runner
            .bind_mut()
            .set_actor_variable("prey".into(), prey);
        tick(&mut self.runner, 1).await;
        started && named
    }

    fn heard(&self) -> Vec<(String, bool)> {
        self.ended.borrow().clone()
    }

    fn waiting(&self) -> bool {
        active(&self.runner) == "Strike" && runs(self.handle).len() == 1 && self.heard().is_empty()
    }
}

fn told(ok: bool) -> Vec<(String, bool)> {
    vec![(String::from("Strike"), ok)]
}

pub(crate) async fn drive(root: &Gd<Node>) -> bool {
    let hero = root.get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
    let entity = hero.bind().entity();
    let granted = entity.and_then(|owner| {
        let granted = with_world(|world| {
            let definition = rpg_godot::ability_of(0)?;
            let options = GrantOptions::default();
            world.grant(owner, &definition, options).ok()
        });
        granted.ok().flatten()
    });
    let Some(handle) = granted else {
        return check("the_hero_has_the_ability", false);
    };
    let ended: Rc<RefCell<Vec<(String, bool)>>> = Rc::default();
    let heard = Rc::clone(&ended);
    let runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    runner
        .signals()
        .task_ended()
        .connect(move |state, ok| heard.borrow_mut().push((state.to_string(), ok)));
    let prey = root.get_node_as::<Node>("Prey");
    let mut scene = Scene {
        runner,
        prey,
        handle,
        ended,
    };

    let mut held = scene.strike().await;
    tick(&mut scene.runner, 3).await;
    held &= check("a_state_waits_for_the_cast", scene.waiting());
    end(handle, true);
    tick(&mut scene.runner, 1).await;
    held &= check("a_cast_that_ends_succeeds", scene.heard() == told(true));

    held &= scene.strike().await;
    end(handle, false);
    tick(&mut scene.runner, 1).await;
    held &= check("a_cancelled_cast_fails", scene.heard() == told(false));

    let taken = with_world(|world| {
        world
            .try_activate(handle, ActivationContext::default())
            .is_ok()
    });
    held &= scene.strike().await;
    held &= check(
        "a_refused_cast_fails_at_once",
        taken == Ok(true) && scene.heard() == told(false),
    );
    end(handle, true);

    held &= scene.strike().await;
    scene.runner.bind_mut().stop();
    held &= check(
        "leaving_the_state_cancels_its_cast",
        runs(handle).is_empty(),
    );

    held &= scene.strike().await;
    let going = runs(handle);
    let record = scene.runner.bind().save_state();
    let restored = scene.runner.bind_mut().restore_state(record.clone());
    tick(&mut scene.runner, 2).await;
    held &= check(
        "a_restore_waits_for_the_same_cast",
        restored && scene.waiting() && runs(handle) == going,
    );
    end(handle, true);
    tick(&mut scene.runner, 1).await;
    held &= check("and_hears_it_end", scene.heard() == told(true));

    held &= scene.strike().await;
    let record = scene.runner.bind().save_state();
    scene.runner.bind_mut().stop();
    scene.ended.borrow_mut().clear();
    let restored = scene.runner.bind_mut().restore_state(record);
    tick(&mut scene.runner, 1).await;
    held & check(
        "a_cast_that_did_not_come_back_fails",
        restored && scene.heard() == told(false) && runs(handle).is_empty(),
    )
}
