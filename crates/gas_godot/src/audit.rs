//! What is wrong with the definitions of a library, said to the author when it
//! is installed: errors as errors, the rest as warnings.

use crate::report::{refused, report};
use gas_core::attributes::Profile;
use gas_core::library::{Code, Finding, Library, Place, Query, Severity};
use gas_core::tags::TagTable;

const fn reason(code: Code) -> &'static str {
    match code {
        Code::UndeclaredAttribute => "names an attribute that no catalog declares",
        Code::LegacyOperationUnderChannelFolded => "has a product or quotient with no channel",
        Code::StackingWithoutStackCountAnswer => "stacks without saying if the count scales it",
        Code::InvalidTagInQuery => "has a query with a tag the table does not hold",
        Code::MissingCostReference => "takes a percentage of an attribute it does not name",
    }
}

/// Where in the definition, counted from zero as its lists are.
fn place(place: Place) -> String {
    let at = |what: &str, at: usize| [what, " ", &at.to_string()].concat();
    match place {
        Place::ModifierAttribute(index) => at("attribute of modifier", index),
        Place::ModifierOperation(index) => at("operation of modifier", index),
        Place::ModifierRequirements(index) => at("requirements of modifier", index),
        Place::Stacking => String::from("stacking"),
        Place::Component(index) => at("component", index),
        Place::Query(query) => [query_name(query), " query"].concat(),
        Place::CostTarget(index) => at("cost", index),
        Place::CostReference(index) => at("reference of cost", index),
    }
}

const fn query_name(query: Query) -> &'static str {
    match query {
        Query::ActivationRequired => "activation required",
        Query::ActivationBlocked => "activation blocked",
        Query::CancelAbilities => "cancel abilities",
        Query::BlockAbilities => "block abilities",
        Query::SourceRequired => "source required",
        Query::SourceBlocked => "source blocked",
        Query::TargetRequired => "target required",
        Query::TargetBlocked => "target blocked",
    }
}

/// The findings of `library`, each with the line that says it. A component's own
/// profile is not known yet, so only what holds under any profile is found.
fn lines(library: &Library, table: &TagTable) -> Vec<(Severity, String)> {
    let found = library.validate(table, Profile::Native);
    let line = |held: Finding| {
        let where_in = place(held.place);
        let text = [
            "GAS_Core: \"",
            &held.definition,
            "\" ",
            reason(held.code),
            " (",
            &where_in,
            ").",
        ]
        .concat();
        (held.severity, text)
    };
    found.into_iter().map(line).collect()
}

pub(crate) fn say(library: &Library, table: &TagTable) {
    for (severity, text) in lines(library, table) {
        match severity {
            Severity::Error => report(&[&text]),
            Severity::Warning => refused(&[&text]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gas_core::effects::{Component, DurationPolicy, EffectDefinition};
    use gas_core::tags::{Operator, TagDeclarations, TagError, TagQuery, TagQueryExpression};

    #[test]
    fn a_tag_the_table_does_not_hold_is_said_as_an_error() -> Result<(), TagError> {
        let table = TagTable::build(&TagDeclarations::default())?;
        let mut other = TagTable::build(&TagDeclarations::default())?;
        let stranger = other.intern("State.Stunned")?;
        let mut guard = EffectDefinition::new(DurationPolicy::Instant);
        let query = TagQuery::new(TagQueryExpression {
            operator: Operator::AnyOf,
            tags: vec![stranger],
            expressions: Vec::new(),
        });
        guard.components.push(Component::BlockAbilities(query));
        let mut library = Library::default();
        let named = library.effect("Guard", guard);
        assert!(named.is_ok());

        let said = lines(&library, &table);

        let expected =
            "GAS_Core: \"Guard\" has a query with a tag the table does not hold (component 0).";
        assert_eq!(said, [(Severity::Error, expected.to_owned())]);
        Ok(())
    }
}
