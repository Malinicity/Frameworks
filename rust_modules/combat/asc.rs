//! Calls on an `AbilitySystemComponent` node, through the engine.

use godot::global::godot_error;
use godot::prelude::*;

#[derive(Clone)]
pub struct Asc(pub Gd<Node>);

impl Asc {
    fn call(&self, method: &str, args: &[Variant]) -> Variant {
        let mut node = self.0.clone();
        match node.try_call(method, args) {
            Ok(value) => value,
            Err(error) => {
                godot_error!("combat: {method} failed: {error}");
                Variant::nil()
            }
        }
    }

    fn yes(&self, method: &str, args: &[Variant]) -> bool {
        self.call(method, args).try_to().is_ok_and(|yes: bool| yes)
    }

    fn number(&self, method: &str, args: &[Variant]) -> f64 {
        match self.call(method, args).try_to::<f64>() {
            Ok(value) => value,
            Err(error) => {
                godot_error!("combat: {method} gave no number: {error}");
                0.0
            }
        }
    }

    pub fn attribute(&self, name: &str) -> f64 {
        self.number("get_attribute", &[StringName::from(name).to_variant()])
    }

    /// Plays the scene of a cue tag once under this actor. A tag without a row
    /// in `Cues` plays nothing.
    pub fn cue(&self, tag: &str) {
        self.call("execute_gameplay_cue", &[StringName::from(tag).to_variant()]);
    }

    /// Applies an effect whose numbers the caller gives, each under its tag.
    pub fn apply_with_values(&self, effect: &str, values: &Dictionary<StringName, f64>) -> bool {
        let args = [
            StringName::from(effect).to_variant(),
            1.0.to_variant(),
            values.to_variant(),
        ];
        self.yes("apply_effect_with_values", &args)
    }

    /// Applies an effect at a level: abilities it grants take that level.
    pub fn apply_at(&self, effect: &str, level: f64) -> bool {
        let args = [StringName::from(effect).to_variant(), level.to_variant()];
        self.yes("apply_effect", &args)
    }

    /// The level an ability is granted at; 0 when it is not held.
    pub fn ability_level(&self, ability: &str) -> u8 {
        // GAS holds the whole number a grant was given.
        self.number("get_ability_level", &[StringName::from(ability).to_variant()]) as u8
    }

    /// An effect as this entity is now, to apply later to another; `None`
    /// when GAS could not make it, which GAS tells.
    pub fn make_spec(
        &self,
        effect: &str,
        values: &Dictionary<StringName, f64>,
    ) -> Option<Gd<RefCounted>> {
        let args = [
            StringName::from(effect).to_variant(),
            1.0.to_variant(),
            values.to_variant(),
        ];
        self.call("make_effect_spec_with_values", &args)
            .try_to()
            .ok()
    }

    /// Applies a spec another entity made of an effect.
    pub fn apply_spec(&self, spec: &Gd<RefCounted>) -> bool {
        self.yes("apply_effect_spec", &[spec.to_variant()])
    }

    pub fn base_attribute(&self, name: &str) -> f64 {
        self.number(
            "get_base_attribute",
            &[StringName::from(name).to_variant()],
        )
    }

    /// Seconds; `-1` when the cooldown has no end.
    pub fn cooldown_remaining(&self, ability: &str) -> f64 {
        self.number("cooldown_remaining", &[StringName::from(ability).to_variant()])
    }

    pub fn reset_cooldown(&self, ability: &str) {
        self.call("reset_cooldown", &[StringName::from(ability).to_variant()]);
    }

    pub fn cancel_all(&self) {
        self.call("cancel_all_abilities", &[]);
    }

    /// The whole entity as GAS writes it; empty when it could not be saved.
    pub fn save_state(&self) -> Vec<u8> {
        self.call("save_state", &[])
            .try_to::<PackedByteArray>()
            .map_or_else(|_| Vec::new(), |bytes| bytes.to_vec())
    }

    pub fn load_state(&self, record: &[u8]) -> bool {
        self.yes("load_state", &[PackedByteArray::from(record).to_variant()])
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.yes("has_tag", &[StringName::from(tag).to_variant()])
    }

    pub fn apply(&self, effect: &str) -> bool {
        self.apply_at(effect, 1.0)
    }

    /// Removes every active instance of an effect.
    pub fn remove(&self, effect: &str) {
        self.call("remove_effect", &[StringName::from(effect).to_variant()]);
    }

    /// Applies an effect to `target` with this one as its source and numbers
    /// under their tags.
    pub fn apply_to_with_values(
        &self,
        target: &Asc,
        effect: &str,
        values: &Dictionary<StringName, f64>,
    ) -> bool {
        let args = [
            target.0.to_variant(),
            StringName::from(effect).to_variant(),
            1.0.to_variant(),
            values.to_variant(),
        ];
        self.yes("apply_effect_to_with_values", &args)
    }

    /// Applies an effect to `target` with this one as its source.
    pub fn apply_to(&self, target: &Asc, effect: &str, caller: Option<(&str, f64)>) -> bool {
        let tag = caller.map_or("", |(tag, _)| tag);
        let value = caller.map_or(0.0, |(_, value)| value);
        let args = [
            target.0.to_variant(),
            StringName::from(effect).to_variant(),
            1.0.to_variant(),
            StringName::from(tag).to_variant(),
            value.to_variant(),
        ];
        self.yes("apply_effect_to_with", &args)
    }

    pub fn grant(&self, ability: &str) -> bool {
        self.yes("grant_ability", &[StringName::from(ability).to_variant()])
    }

    pub fn can_activate(&self, ability: &str) -> bool {
        self.yes(
            "can_activate_ability",
            &[StringName::from(ability).to_variant()],
        )
    }

    pub fn try_activate(&self, ability: &str) -> bool {
        self.yes(
            "try_activate_ability",
            &[StringName::from(ability).to_variant()],
        )
    }

    /// Cancels what runs of this ability and no other. False when nothing did.
    pub fn cancel(&self, ability: &str) -> bool {
        self.yes("cancel_ability", &[StringName::from(ability).to_variant()])
    }

    pub fn send_event(&self, tag: &str) -> bool {
        let args = [StringName::from(tag).to_variant(), 0.0.to_variant()];
        self.yes("send_gameplay_event", &args)
    }
}
