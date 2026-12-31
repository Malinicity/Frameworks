//! What crosses the boundary that Godot has no type for.

use crate::host::with_told;
use crate::kept::{Kept, Reused};
use gas_core::effects::EffectSpec;
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::values::RandomStream;
use gas_core::world::{CommitStatus, Notice, World};
use godot::prelude::*;

/// The stream a game's world rolls on: it starts from the engine's chance, different in every
/// run until the game seeds it or puts the state of a save back.
pub fn engine_stream() -> RandomStream {
    // `randi` gives 32 bits.
    let high = godot::global::randi().cast_unsigned() << 32;
    RandomStream::new(high ^ godot::global::randi().cast_unsigned())
}

/// What signals have been told in, and the names of the signals the network says.
#[derive(Default)]
pub(crate) struct Told {
    notices: Kept<GasNotice>,
    grants: Kept<GasGrant>,
    pub(crate) network: Vec<StringName>,
}

/// What a signal speaks of beyond names and numbers. Rust reads it with
/// `bind().notice()`. One that nobody kept is written again for a later signal.
#[derive(GodotClass)]
#[class(no_init, base=RefCounted)]
pub struct GasNotice {
    entity: EntityId,
    notice: Notice,
    /// The name of the ability the notice speaks of, taken when it was told: a handler may
    /// keep the notice past the grant.
    ability: StringName,
    /// The library name of the effect the notice speaks of, taken when it was told: the
    /// effect may be gone when a kept notice is asked.
    effect: StringName,
    /// Whether the list of kept values holds it.
    listed: bool,
}

impl Reused for GasNotice {
    fn listed(&self) -> bool {
        self.listed
    }

    fn list(&mut self) {
        self.listed = true;
    }

    fn forget(&mut self) {
        // A notice that owns nothing: what was told is shared with the world, which writes
        // it again only once it alone holds it.
        self.notice = Notice::TriggerCycle;
    }
}

impl GasNotice {
    /// The notice as a signal carries it, in a value nobody else holds.
    pub(crate) fn told(entity: EntityId, notice: &Notice) -> Gd<Self> {
        // Taken out to be asked how many hold each, which calls the engine.
        let mut kept = with_told(|told| std::mem::take(&mut told.notices));
        let mut value = kept.take(|| {
            Gd::from_object(Self {
                entity,
                notice: Notice::TriggerCycle,
                ability: StringName::default(),
                effect: StringName::default(),
                listed: false,
            })
        });
        with_told(|told| told.notices = kept);
        let mut written = value.bind_mut();
        written.entity = entity;
        written.notice = notice.clone();
        written.ability = StringName::default();
        written.effect = StringName::default();
        drop(written);
        value
    }

    /// Takes the names of what the notice speaks of while the world holds it.
    pub(crate) fn name_subjects(&mut self, world: &World) {
        let found = self.grant().and_then(|handle| world.ability(handle));
        self.ability = found.map_or_else(StringName::default, |found| {
            StringName::from(found.definition.name.as_str())
        });
        let library = crate::host::library();
        let definition = self.effect_spec(world).map(|spec| &spec.definition);
        let named = library
            .as_ref()
            .zip(definition)
            .and_then(|(library, definition)| library.effect_name(definition));
        self.effect = named.map_or_else(StringName::default, StringName::from);
    }

    /// The spec of the effect the notice speaks of, when it speaks of one that is still held.
    fn effect_spec<'a>(&'a self, world: &'a World) -> Option<&'a EffectSpec> {
        let handle = match &self.notice {
            Notice::AttributeChanged { spec, .. } => return spec.as_deref(),
            Notice::EffectRemoved { spec, .. }
            | Notice::EffectExecuted { spec, .. }
            | Notice::AppliedToTarget { spec, .. }
            | Notice::Received { spec, .. }
            | Notice::Cue { spec, .. } => return Some(spec),
            Notice::EffectAdded(handle)
            | Notice::EffectRefreshed(handle)
            | Notice::StackOverflowed(handle)
            | Notice::RequirementCycle(handle)
            | Notice::StackChanged { handle, .. }
            | Notice::InhibitionChanged { handle, .. }
            | Notice::TimeChanged { handle, .. } => *handle,
            _ => return None,
        };
        world.effect(handle).map(|active| active.spec())
    }

    /// The handle of the grant the notice speaks of, when it speaks of one.
    fn grant(&self) -> Option<AbilityHandle> {
        match &self.notice {
            Notice::AbilityGranted(handle)
            | Notice::AbilityActivated { handle, .. }
            | Notice::AbilityCommitted { handle, .. }
            | Notice::ActivationFailed { handle, .. }
            | Notice::AbilityEnded { handle, .. } => Some(*handle),
            _ => None,
        }
    }

    /// The entity the notice is about.
    pub fn entity(&self) -> EntityId {
        self.entity
    }

    pub fn notice(&self) -> &Notice {
        &self.notice
    }
}

#[godot_api]
impl GasNotice {
    /// Which notice this is, so that a question that does not apply is told from a false one.
    #[func]
    #[must_use]
    pub fn notice_kind(&self) -> GString {
        let kind = match &self.notice {
            Notice::AbilityGranted(_) => "ability_granted",
            Notice::AbilityActivated { .. } => "ability_activated",
            Notice::AbilityCommitted { .. } => "ability_committed",
            Notice::ActivationFailed { .. } => "activation_failed",
            Notice::AbilityEnded { .. } => "ability_ended",
            Notice::ApplicationFinished(_) => "application_finished",
            Notice::GameplayEvent(_) => "gameplay_event",
            _ => "other",
        };
        GString::from(kind)
    }

    /// The library name of the ability the notice speaks of; empty when it speaks of none.
    #[func]
    #[must_use]
    pub fn ability_name(&self) -> StringName {
        self.ability.clone()
    }

    /// The library name of the effect the notice speaks of: the one that changed the
    /// attribute, executed, or was added or removed. Empty when no effect of the library did.
    #[func]
    #[must_use]
    pub fn effect_name(&self) -> StringName {
        self.effect.clone()
    }

    /// The tag of the gameplay event the notice speaks of; empty when it speaks of none.
    #[func]
    pub fn event_tag(&self) -> StringName {
        let Notice::GameplayEvent(event) = &self.notice else {
            return StringName::default();
        };
        let tag = event.tag;
        let mut said = StringName::default();
        // The name stays empty when the world cannot be asked.
        let _ = crate::host::with_world(|world| {
            said = StringName::from(world.table().name(tag).map_or("", |name| name));
        });
        said
    }

    /// The grant a notice speaks of, when it speaks of one.
    #[func]
    pub fn grant_ref(&self) -> Option<Gd<GasGrant>> {
        self.grant().map(GasGrant::wrap)
    }

    /// The number of the run the notice speaks of; -1 when it speaks of none.
    #[func]
    pub fn activation_number(&self) -> i64 {
        match &self.notice {
            Notice::AbilityActivated { activation, .. }
            | Notice::AbilityEnded { activation, .. } => number(activation.value()),
            Notice::AbilityCommitted {
                activation: Some(activation),
                ..
            } => number(activation.value()),
            _ => -1,
        }
    }

    /// 1 when a commit went through, 0 when it did not, -1 when the notice is not a commit.
    #[func]
    pub fn commit_succeeded(&self) -> i64 {
        match &self.notice {
            Notice::AbilityCommitted { result, .. } => {
                i64::from(result.status == CommitStatus::Success)
            }
            _ => -1,
        }
    }

    /// 1 when the run was cancelled, 0 when it ended, -1 when the notice is not an end.
    #[func]
    pub fn was_cancelled(&self) -> i64 {
        match &self.notice {
            Notice::AbilityEnded { cancelled, .. } => i64::from(*cancelled),
            _ => -1,
        }
    }

    /// 1 when an effect was applied, 0 when it was refused, -1 when the notice is not about one.
    #[func]
    pub fn application_succeeded(&self) -> i64 {
        match &self.notice {
            Notice::ApplicationFinished(result) => i64::from(result.is_ok()),
            _ => -1,
        }
    }
}

/// One grant of an ability, as a graph holds it: the handle, and nothing else. What it says of
/// the ability is asked of the world each time; it is neither copied nor saved.
#[derive(GodotClass)]
#[class(no_init, base=RefCounted)]
pub struct GasGrant {
    handle: AbilityHandle,
    /// Whether the list of kept values holds it.
    listed: bool,
}

impl Reused for GasGrant {
    fn listed(&self) -> bool {
        self.listed
    }

    fn list(&mut self) {
        self.listed = true;
    }

    /// A handle keeps nothing alive.
    fn forget(&mut self) {}
}

impl GasGrant {
    pub(crate) fn wrap(handle: AbilityHandle) -> Gd<Self> {
        Gd::from_object(Self {
            handle,
            listed: false,
        })
    }

    /// The grant as a signal carries it, in a value nobody else holds.
    pub(crate) fn told(handle: AbilityHandle) -> Gd<Self> {
        let mut kept = with_told(|told| std::mem::take(&mut told.grants));
        let mut value = kept.take(|| Self::wrap(handle));
        with_told(|told| told.grants = kept);
        value.bind_mut().handle = handle;
        value
    }

    pub fn handle(&self) -> AbilityHandle {
        self.handle
    }
}

#[godot_api]
impl GasGrant {
    /// The number the grant was made under, for a person to read.
    #[func]
    pub fn number(&self) -> i64 {
        number(self.handle.number())
    }

    /// The level the grant is held at now; 0 once it is gone.
    #[func]
    pub fn level(&self) -> f64 {
        let mut level = 0.0;
        // The level stays 0 when the world cannot be asked.
        let _ = crate::host::with_world(|world| {
            let held = world.ability(self.handle);
            level = held
                .filter(|held| !held.pending_remove)
                .map_or(0.0, |held| held.level);
        });
        level
    }
}

/// A number the engine can hold, or -1.
fn number(value: u64) -> i64 {
    i64::try_from(value).map_or(-1, i64::from)
}
