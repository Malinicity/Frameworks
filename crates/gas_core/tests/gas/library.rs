//! What a game declares in code is found again by the name it gave it.

use crate::abilities::{Script, ability};
use crate::attributes::fixture::HEALTH;
use crate::world::fixture::{Fail, Outcome};
use gas_core::effects::{DurationPolicy, EffectDefinition};
use gas_core::identity::DefinitionId;
use gas_core::library::Library;
use gas_core::net::CatalogError;
use std::rc::Rc;

#[test]
fn registered_names_are_unique() -> Outcome {
    let mut library = Library::default();
    let script = Script::waiting();
    let damage = library
        .effect("Damage", EffectDefinition::new(DurationPolicy::Instant))
        .map_err(|_| Fail::Missing)?;
    let dash = library
        .ability("Dash", ability(&Rc::clone(&script)))
        .map_err(|_| Fail::Missing)?;
    assert_eq!(library.attribute("Health", HEALTH), Ok(()));
    // Effects and abilities share the names the network speaks.
    let taken = library.ability("Damage", ability(&script));
    assert_eq!(taken, Err(CatalogError::Duplicate));
    let unnamed = library.effect("", EffectDefinition::new(DurationPolicy::Instant));
    assert_eq!(unnamed, Err(CatalogError::Empty));
    // What is found carries the identity of its name.
    let found = library.find_effect("Damage").ok_or(Fail::Missing)?;
    assert_eq!(found.id, Some(damage));
    assert_eq!(DefinitionId::from_path("Damage"), Some(damage));
    let found = library.find_ability("Dash").ok_or(Fail::Missing)?;
    assert_eq!((found.id, found.name.as_str()), (Some(dash), "Dash"));
    assert_eq!(library.attribute_id("Health"), Some(HEALTH));
    assert!(library.catalog().knows(dash));
    Ok(())
}

mod validation {
    use super::*;
    use crate::world::fixture::{add, any_of, instant, modifier, stacked};
    use gas_core::attributes::{AttributeRef, ModifierOp, Profile};
    use gas_core::effects::Component;
    use gas_core::library::{Code, Finding, Place, Query, Severity};
    use gas_core::magnitudes::Scalable;
    use gas_core::tags::{TagDeclarations, TagTable};
    use gas_core::world::{Cost, CostMode};

    const UNKNOWN: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(9);

    fn found(library: &Library, profile: Profile) -> Result<Vec<(Severity, Code, Place)>, Fail> {
        let table = TagTable::build(&TagDeclarations::default()).map_err(|_| Fail::Tags)?;
        let all = library.validate(&table, profile);
        Ok(all
            .into_iter()
            .map(
                |Finding {
                     severity,
                     code,
                     place,
                     ..
                 }| (severity, code, place),
            )
            .collect())
    }

    fn with_effect(effect: EffectDefinition) -> Result<Library, Fail> {
        let mut library = Library::default();
        assert_eq!(library.attribute("Health", HEALTH), Ok(()));
        library.effect("Made", effect).map_err(|_| Fail::Missing)?;
        Ok(library)
    }

    fn with_cost(cost: Cost) -> Result<Library, Fail> {
        let mut library = Library::default();
        assert_eq!(library.attribute("Health", HEALTH), Ok(()));
        let mut made = ability(&Script::waiting());
        made.costs = vec![cost];
        library.ability("Made", made).map_err(|_| Fail::Missing)?;
        Ok(library)
    }

    fn cost(mode: CostMode, reference: Option<AttributeRef>) -> Cost {
        Cost {
            mode,
            target: HEALTH,
            reference,
            amount: Scalable::flat(1.0),
        }
    }

    #[test]
    fn a_clean_library_has_no_findings() -> Outcome {
        let library = with_effect(instant(vec![add(HEALTH, -5.0)]))?;
        assert_eq!(found(&library, Profile::Native)?, []);
        assert_eq!(found(&library, Profile::ChannelFolded)?, []);
        Ok(())
    }

    #[test]
    fn effect_findings_follow_the_profile() -> Outcome {
        let product = instant(vec![modifier(HEALTH, ModifierOp::Multiply, 2.0)]);
        let unknown = instant(vec![add(UNKNOWN, 1.0)]);
        let mut open = stacked(instant(vec![add(HEALTH, 1.0)]), 3);
        open.stacking.factor_in_stack_count = false;
        let mut answered = open.clone();
        answered.stacking.factor_in_stack_count = true;
        let cases = [
            (product.clone(), Profile::Native, vec![]),
            (
                product,
                Profile::ChannelFolded,
                vec![(
                    Severity::Warning,
                    Code::LegacyOperationUnderChannelFolded,
                    Place::ModifierOperation(0),
                )],
            ),
            (
                unknown,
                Profile::Native,
                vec![(
                    Severity::Warning,
                    Code::UndeclaredAttribute,
                    Place::ModifierAttribute(0),
                )],
            ),
            (open.clone(), Profile::Native, vec![]),
            (
                open,
                Profile::ChannelFolded,
                vec![(
                    Severity::Warning,
                    Code::StackingWithoutStackCountAnswer,
                    Place::Stacking,
                )],
            ),
            (answered, Profile::ChannelFolded, vec![]),
        ];
        for (effect, profile, expected) in cases {
            let library = with_effect(effect)?;
            assert_eq!(found(&library, profile)?, expected);
        }
        Ok(())
    }

    #[test]
    fn cost_findings_name_the_missing_reference() -> Outcome {
        let reference = Some(AttributeRef {
            set: None,
            attribute: HEALTH,
        });
        let cases = [
            (cost(CostMode::Absolute, None), vec![]),
            (cost(CostMode::PercentOfBase, reference), vec![]),
            (
                cost(CostMode::PercentOfCurrent, None),
                vec![(
                    Severity::Error,
                    Code::MissingCostReference,
                    Place::CostReference(0),
                )],
            ),
            (
                cost(
                    CostMode::PercentOfBase,
                    Some(AttributeRef {
                        set: None,
                        attribute: UNKNOWN,
                    }),
                ),
                vec![(
                    Severity::Warning,
                    Code::UndeclaredAttribute,
                    Place::CostReference(0),
                )],
            ),
        ];
        for (cost, expected) in cases {
            let library = with_cost(cost)?;
            assert_eq!(found(&library, Profile::Native)?, expected);
        }
        Ok(())
    }

    #[test]
    fn a_tag_the_table_does_not_hold_is_an_error() -> Outcome {
        let mut other = TagTable::build(&TagDeclarations::default()).map_err(|_| Fail::Tags)?;
        let stranger = other.intern("State.Stunned").map_err(|_| Fail::Tags)?;
        let mut library = with_effect(instant(vec![add(HEALTH, 1.0)]))?;
        let mut made = ability(&Script::waiting());
        made.activation_blocked = any_of(stranger);
        library
            .ability("Blocked", made)
            .map_err(|_| Fail::Missing)?;
        let mut guarded = instant(vec![add(HEALTH, 1.0)]);
        guarded
            .components
            .push(Component::BlockAbilities(any_of(stranger)));
        library
            .effect("Guard", guarded)
            .map_err(|_| Fail::Missing)?;
        assert_eq!(
            found(&library, Profile::Native)?,
            [
                (
                    Severity::Error,
                    Code::InvalidTagInQuery,
                    Place::Component(0)
                ),
                (
                    Severity::Error,
                    Code::InvalidTagInQuery,
                    Place::Query(Query::ActivationBlocked)
                ),
            ]
        );
        Ok(())
    }
}
