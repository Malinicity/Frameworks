//! What the definitions of a library get wrong that nothing else would say
//! before they run. Types already forbid a missing magnitude, a missing target
//! or an empty slot, so only what a type cannot hold is found here.

use super::Library;
use crate::attributes::{AttributeRef, ModifierOp, Profile};
use crate::effects::{Component, EffectDefinition, StackingType};
use crate::identity::AttributeId;
use crate::tags::{TagQuery, TagTable};
use crate::world::{AbilityDefinition, CostMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// The attribute is in no catalog, so no one can name it over the network.
    UndeclaredAttribute,
    /// A product or a quotient has no channel of its own once folded.
    LegacyOperationUnderChannelFolded,
    /// Stacking that does not say whether the count scales the magnitude.
    StackingWithoutStackCountAnswer,
    /// A query names a tag the grammar refuses.
    InvalidTagInQuery,
    /// A percentage of an attribute that is not named.
    MissingCostReference,
}

/// Which query of an ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    ActivationRequired,
    ActivationBlocked,
    CancelAbilities,
    BlockAbilities,
    SourceRequired,
    SourceBlocked,
    TargetRequired,
    TargetBlocked,
}

/// Where in a definition the finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    ModifierAttribute(usize),
    ModifierOperation(usize),
    ModifierRequirements(usize),
    Stacking,
    Component(usize),
    Query(Query),
    CostTarget(usize),
    CostReference(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub code: Code,
    /// The name the definition was registered under.
    pub definition: String,
    pub place: Place,
}

struct Audit<'a> {
    library: &'a Library,
    table: &'a TagTable,
    profile: Profile,
    name: &'a str,
    found: Vec<Finding>,
}

impl Audit<'_> {
    fn report(&mut self, severity: Severity, code: Code, place: Place) {
        self.found.push(Finding {
            severity,
            code,
            definition: self.name.into(),
            place,
        });
    }

    fn declared(&mut self, attribute: AttributeId, place: Place) {
        let known = self
            .library
            .catalog()
            .attributes()
            .any(|(_, id)| id == attribute);
        if !known {
            self.report(Severity::Warning, Code::UndeclaredAttribute, place);
        }
    }

    fn query(&mut self, query: &TagQuery, place: Place) {
        if query.validate(self.table).is_err() {
            self.report(Severity::Error, Code::InvalidTagInQuery, place);
        }
    }

    fn folded(&self) -> bool {
        self.profile == Profile::ChannelFolded
    }

    fn effect(&mut self, effect: &EffectDefinition) {
        for (index, modifier) in effect.modifiers.iter().enumerate() {
            self.declared(
                modifier.attribute.attribute,
                Place::ModifierAttribute(index),
            );
            let legacy = matches!(
                modifier.operation,
                ModifierOp::Multiply | ModifierOp::Divide
            );
            if self.folded() && legacy {
                let place = Place::ModifierOperation(index);
                self.report(
                    Severity::Warning,
                    Code::LegacyOperationUnderChannelFolded,
                    place,
                );
            }
            self.query(
                &modifier.source_requirements,
                Place::ModifierRequirements(index),
            );
            self.query(
                &modifier.target_requirements,
                Place::ModifierRequirements(index),
            );
        }
        let stacking = &effect.stacking;
        if self.folded() && stacking.kind != StackingType::None && !stacking.factor_in_stack_count {
            let code = Code::StackingWithoutStackCountAnswer;
            self.report(Severity::Warning, code, Place::Stacking);
        }
        for (index, component) in effect.components.iter().enumerate() {
            for query in queries_of(component) {
                self.query(query, Place::Component(index));
            }
        }
    }

    fn ability(&mut self, ability: &AbilityDefinition) {
        let queries = [
            (Query::ActivationRequired, &ability.activation_required),
            (Query::ActivationBlocked, &ability.activation_blocked),
            (Query::CancelAbilities, &ability.cancel_abilities),
            (Query::BlockAbilities, &ability.block_abilities),
            (Query::SourceRequired, &ability.source_required),
            (Query::SourceBlocked, &ability.source_blocked),
            (Query::TargetRequired, &ability.target_required),
            (Query::TargetBlocked, &ability.target_blocked),
        ];
        for (which, query) in queries {
            self.query(query, Place::Query(which));
        }
        for (index, cost) in ability.costs.iter().enumerate() {
            self.declared(cost.target, Place::CostTarget(index));
            let percent = cost.mode != CostMode::Absolute;
            match cost.reference {
                Some(AttributeRef { attribute, .. }) => {
                    self.declared(attribute, Place::CostReference(index));
                }
                None if percent => {
                    let place = Place::CostReference(index);
                    self.report(Severity::Error, Code::MissingCostReference, place);
                }
                None => {}
            }
        }
    }
}

/// The queries a component asks, whatever its kind.
fn queries_of(component: &Component) -> Vec<&TagQuery> {
    match component {
        Component::Requirements {
            application,
            ongoing,
            removal,
        } => vec![application, ongoing, removal],
        Component::BlockAbilities(query) | Component::CancelAbilities(query) => vec![query],
        Component::Immunity(query) | Component::RemoveOther(query) => vec![
            &query.asset_tags,
            &query.granted_tags,
            &query.source_tags,
            &query.target_tags,
        ],
        _ => Vec::new(),
    }
}

impl Library {
    /// Every finding in the definitions, effects first, each in name order.
    /// A warning does not stop a game; an error is a definition that cannot
    /// work as written.
    pub fn validate(&self, table: &TagTable, profile: Profile) -> Vec<Finding> {
        let mut found = Vec::new();
        let audit = |name| Audit {
            library: self,
            table,
            profile,
            name,
            found: Vec::new(),
        };
        for (name, effect) in &self.effects {
            let mut audit = audit(name);
            audit.effect(effect);
            found.append(&mut audit.found);
        }
        for (name, ability) in &self.abilities {
            let mut audit = audit(name);
            audit.ability(ability);
            found.append(&mut audit.found);
        }
        found
    }
}
