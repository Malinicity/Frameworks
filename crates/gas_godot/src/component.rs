//! The node that puts an entity of the world in the scene. What it can do is
//! what the world does with [`AbilitySystemComponent::entity`].

use crate::freeing::{GasFreeGuard, put_off};
use crate::host::{enter, name_row, retire};
use crate::relay::Relay;
use crate::report::report;
use crate::{GasGrant, GasNotice, actor, library, with_world};
use gas_core::attributes::Profile;
use gas_core::effects::EffectSpec;
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::world::{ActorInfo, Derived, EntitySetup, SpawnError, World};
use godot::classes::node::InternalMode;
use godot::classes::notify::NodeNotification;
use godot::classes::{Engine, INode, Node};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn refusal(error: SpawnError) -> &'static str {
    match error {
        SpawnError::Full => "the world holds as many entities as it declared",
        SpawnError::Capacity => "its sets or tags do not fit the limits",
        SpawnError::NotFinite(_) => "a base value is not a number",
        SpawnError::Unsettled(_) => "its attributes do not settle",
    }
}

#[derive(GodotConvert, Var, Export, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[godot(via = i64)]
pub enum CompatibilityProfile {
    #[default]
    Native,
    ChannelFolded,
}

/// In which frames of the engine the time of an entity passes, as the process
/// callback of a `Timer`.
#[derive(GodotConvert, Var, Export, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[godot(via = i64)]
pub enum ProcessCallback {
    #[default]
    Idle,
    Physics,
}

/// What tells the physics frames apart from the process frames, which the
/// engine counts from the same start: the world shares a budget among the
/// updates of one frame.
const PHYSICS_FRAMES: u64 = 1 << 63;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct AbilitySystemComponent {
    base: Base<Node>,
    /// Names of sets the game registered; the entity takes its own values.
    #[export]
    attribute_sets: Array<GString>,
    /// The row of the game's tables that stands for this actor, which an
    /// ability graph reads with *Owner Row Name*.
    #[export]
    #[var(set = set_row_name)]
    row_name: GString,
    /// Name of the registered rules of how abilities block and require.
    #[export]
    ability_tag_relationships: GString,
    #[export]
    suppress_ability_grants: bool,
    #[export]
    #[init(val = -1)]
    generic_confirm_input_id: i64,
    #[export]
    #[init(val = -1)]
    generic_cancel_input_id: i64,
    #[export]
    compatibility_profile: CompatibilityProfile,
    /// Effects, cooldowns, tasks and delayed commands advance on these frames.
    #[export]
    process_callback: ProcessCallback,
    entity: Option<EntityId>,
    /// Who puts things on the entity that it brings again by itself.
    brought: RefCell<Vec<Brought>>,
    /// The spec of the last application with caller values, kept for the room of its list.
    pub(crate) spare: Cell<Option<EffectSpec>>,
}

/// Names what one system has put on an entity and brings again after a load, so that a save
/// leaves it out. It answers `false` when it cannot tell now.
pub type Brought = Box<dyn Fn(&World, &mut Derived) -> bool>;

#[godot_api]
impl AbilitySystemComponent {
    #[func]
    fn set_row_name(&mut self, name: GString) {
        self.row_name = name;
        if let Some(entity) = self.entity {
            name_row(entity, self.row_name.to_string());
        }
    }

    #[signal]
    pub fn tag_added(tag: StringName);
    #[signal]
    pub fn tag_count_changed(tag: StringName, new_count: i64);
    #[signal]
    pub fn tag_removed(tag: StringName);
    #[signal]
    pub fn tag_or_child_count_changed(tag: StringName, new_count: i64);
    #[signal]
    pub fn tag_or_child_presence_changed(tag: StringName, present: bool);
    #[signal]
    pub fn attribute_changed(name: StringName, old: f64, new: f64, notice: Gd<GasNotice>);
    #[signal]
    pub fn effect_applied_to_target(
        target: Option<Gd<AbilitySystemComponent>>,
        notice: Gd<GasNotice>,
    );
    #[signal]
    pub fn effect_received(source: Option<Gd<AbilitySystemComponent>>, notice: Gd<GasNotice>);
    #[signal]
    pub fn effect_application_refused(status: i64, attribute_name: StringName);
    #[signal]
    pub fn gameplay_effect_application_finished(notice: Gd<GasNotice>);
    #[signal]
    pub fn gameplay_effect_executed(notice: Gd<GasNotice>);
    #[signal]
    pub fn gameplay_event_received(notice: Gd<GasNotice>);
    #[signal]
    pub fn active_effect_added(notice: Gd<GasNotice>);
    #[signal]
    pub fn active_effect_removed(notice: Gd<GasNotice>);
    #[signal]
    pub fn active_effect_refreshed(notice: Gd<GasNotice>);
    #[signal]
    pub fn ability_activation_failed(notice: Gd<GasNotice>);
    #[signal]
    pub fn ability_activation_failed_with_tag(notice: Gd<GasNotice>, failure_tag: StringName);
    #[signal]
    pub fn ability_granted(notice: Gd<GasNotice>);
    #[signal]
    pub fn ability_committed(notice: Gd<GasNotice>);
    #[signal]
    pub fn cue_executed(cue_tag: StringName);
    #[signal]
    pub fn generic_confirmed();
    #[signal]
    pub fn generic_cancelled();
    #[signal]
    pub fn ability_activated(notice: Gd<GasNotice>);
    #[signal]
    pub fn ability_actor_info_changed(old_avatar: Option<Gd<Node>>, new_avatar: Option<Gd<Node>>);
    #[signal]
    pub fn ability_runtime_ended(notice: Gd<GasNotice>);
    #[signal]
    pub fn live_magnitude_cycle_aborted(attribute_name: StringName);
    #[signal]
    pub fn active_effect_inhibition_changed(notice: Gd<GasNotice>, inhibited: bool);
    #[signal]
    pub fn effect_requirement_cycle_aborted(notice: Gd<GasNotice>);
    #[signal]
    pub fn active_effect_time_changed(notice: Gd<GasNotice>, remaining: f64);
    #[signal]
    pub fn ability_spec_changed(notice: Gd<GasNotice>);
    #[signal]
    pub fn active_effect_stack_changed(notice: Gd<GasNotice>, old_count: i64, new_count: i64);
    #[signal]
    pub fn active_effect_stack_overflowed(notice: Gd<GasNotice>);
    #[signal]
    pub fn gameplay_effect_removal_finished(notice: Gd<GasNotice>);
    /// What the authority decided of an activation this end asked for.
    #[signal]
    pub fn activation_answered(accepted: bool);
    /// A replica asked for this grant and the authority agreed: run it here.
    #[signal]
    pub fn activation_requested(grant: Gd<GasGrant>);
    /// The network this node opened has a peer that can be spoken to.
    #[signal]
    pub fn network_peer_joined(peer: i64);
}

impl AbilitySystemComponent {
    /// The entity this node stands for, once it is ready.
    pub fn entity(&self) -> Option<EntityId> {
        self.entity
    }

    /// Leave out of this entity's saves what `source` names.
    pub fn brought_by(&self, source: Brought) {
        self.brought.borrow_mut().push(source);
    }

    /// Everything on the entity that somebody else brings again, or `None` when one of them
    /// cannot tell now.
    pub(crate) fn derived(&self, world: &World) -> Option<Derived> {
        let mut derived = Derived::default();
        let told = self
            .brought
            .borrow()
            .iter()
            .all(|source| source(world, &mut derived));
        told.then_some(derived)
    }

    /// What the exports ask of a new entity. A name nobody registered is
    /// reported and left out.
    fn setup(&self, library: &Library) -> EntitySetup {
        let mut setup = EntitySetup {
            profile: match self.compatibility_profile {
                CompatibilityProfile::Native => Profile::Native,
                CompatibilityProfile::ChannelFolded => Profile::ChannelFolded,
            },
            suppress_ability_grants: self.suppress_ability_grants,
            confirm_input: u32::try_from(self.generic_confirm_input_id).ok(),
            cancel_input: u32::try_from(self.generic_cancel_input_id).ok(),
            ..EntitySetup::default()
        };
        for name in self.attribute_sets.iter_shared() {
            let name = name.to_string();
            match library.find_set(&name) {
                Some(set) => setup.sets.push(set.clone()),
                None => report(&["GAS_Core: no attribute set is named ", &name]),
            }
        }
        let name = self.ability_tag_relationships.to_string();
        if !name.is_empty() {
            match library.find_relationships(&name) {
                Some(rules) => setup.relationships = Rc::clone(rules),
                None => report(&["GAS_Core: no tag relationships are named ", &name]),
            }
        }
        setup
    }

    fn start(&mut self) {
        let Some(library) = library() else {
            report(&["GAS_Core: install the world before a component is ready."]);
            return;
        };
        let setup = self.setup(&library);
        let entity = match with_world(|world| world.spawn(&setup)) {
            Ok(Ok(entity)) => entity,
            Ok(Err(error)) => {
                report(&["GAS_Core: the entity was refused: ", refusal(error)]);
                return;
            }
            Err(error) => {
                report(&["GAS_Core: ", error.reason()]);
                return;
            }
        };
        self.entity = Some(entity);
        crate::freeing::watch();
        let id = self.base().instance_id();
        // The holder of the scene abilities is the component's guard too.
        let mut holder = GasFreeGuard::new_alloc();
        holder.set_name(crate::scene::HOLDER);
        self.base_mut()
            .add_child_ex(&holder)
            .internal(InternalMode::BACK)
            .done();
        enter(entity, id);
        name_row(entity, self.row_name.to_string());
        let body = self.base().get_parent().map(|parent| actor(&parent));
        // Handlers reached from here may ask this node for its entity.
        let _guard = self.base_mut();
        let bound = with_world(|world| {
            world.listen(entity, Rc::new(Relay::new(id)));
            world.bind_actor(entity, ActorInfo::new(body, body, None))
        });
        if !matches!(bound, Ok(Ok(()))) {
            report(&["GAS_Core: the entity was gone before its body was bound."]);
        }
    }

    fn step(&mut self, delta: f64) {
        let Some(entity) = self.entity else {
            return;
        };
        let engine = Engine::singleton();
        // What is only shown follows the frames drawn, whatever advances it.
        let shown = engine.get_process_frames();
        let frame = match self.process_callback {
            ProcessCallback::Idle => shown,
            ProcessCallback::Physics => engine.get_physics_frames() | PHYSICS_FRAMES,
        };
        // Handlers reached from here may call this node back.
        let _guard = self.base_mut();
        crate::cues::tick(shown);
        // A refused step is an update from inside another one.
        if let Err(error) = with_world(|world| world.advance(entity, delta, Some(frame))) {
            report(&["GAS_Core: ", error.reason()]);
        }
        // The world is at no work here: what the inspector asks can be read.
        #[cfg(debug_assertions)]
        crate::inspect::look(shown);
    }

    fn finish(&mut self) {
        let Some(entity) = self.entity else {
            return;
        };
        let guard = self.base_mut();
        retire(entity);
        drop(guard);
        self.entity = None;
    }
}

#[godot_api]
impl INode for AbilitySystemComponent {
    fn ready(&mut self) {
        self.start();
    }

    fn process(&mut self, delta: f64) {
        if self.process_callback == ProcessCallback::Idle {
            self.step(delta);
        }
    }

    fn physics_process(&mut self, delta: f64) {
        if self.process_callback == ProcessCallback::Physics {
            self.step(delta);
        }
    }

    fn on_notification(&mut self, what: NodeNotification) {
        if what == NodeNotification::PREDELETE {
            self.finish();
            // A second `free()` while code of the game runs waits too, as
            // Unreal ignores a second `DestroyComponent`.
            put_off(self.to_gd().upcast());
        }
    }
}
