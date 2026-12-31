//! What the editor offers for abilities: the graph classes and the functions a cell
//! of the tables can name, and the rows the text inputs of ability nodes name.
//! The tables, the classes and the functions can be in any document of the project.

use super::Studio;
use visual::graph::{AbilityNode, Kind, Pin, Service};
use visual::semantic::RowKind;
use visual::semantic::calculation::{PortRows, calculation};
use visual::semantic::relations::{CalculationRole, Names, Target, relation};

/// The structure of the table whose rows a data input of an ability node names.
fn table_of(kind: Kind, pin: Pin) -> Option<&'static str> {
    let Kind::Service(Service::Ability(node), _) = kind else {
        return None;
    };
    named_by(node, pin)
}

fn named_by(node: AbilityNode, pin: Pin) -> Option<&'static str> {
    let Pin::Slot(slot) = pin else {
        return None;
    };
    node.names(slot).map(|named| named.table)
}

impl Studio {
    /// The names of the ability graph classes, in order.
    pub(super) fn ability_classes(&self) -> Vec<String> {
        let documents = self.project_documents().into_iter();
        let symbols = documents.map(|document| document.authoring().symbols());
        let classes = symbols.flat_map(|held| &held.classes);
        let classes = classes.filter(|class| class.ability);
        let mut names: Vec<String> = classes.map(|class| class.name.to_string()).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The functions that a build would take as the `role` calculation, in order.
    pub(super) fn calculations(&self, role: CalculationRole) -> Vec<String> {
        let rows = self.project_rows();
        let names = |kind| rows.rows(kind).map(|(_, name)| name).collect::<Vec<_>>();
        let (attributes, tags) = (names(RowKind::Attribute), names(RowKind::Tag));
        let effects = names(RowKind::Effect);
        let held = self.project_documents().into_iter();
        let held: Vec<_> = held
            .map(|document| document.authoring().symbols())
            .collect();
        let ports = PortRows {
            attributes: &attributes,
            tags: &tags,
            effects: &effects,
            documents: &held,
        };
        let documents = self.project_documents().into_iter();
        let functions: Vec<_> = documents
            .flat_map(|document| {
                let authoring = document.authoring();
                let functions = authoring.symbols().functions.iter();
                functions.filter_map(move |held| Some((authoring.name(held.graph)?, held)))
            })
            .collect();
        // A name two functions have is refused, so neither is offered.
        let fit = functions.iter().filter(|(name, _)| {
            calculation(functions.iter().copied(), (name, role), ports).is_ok()
        });
        let mut names: Vec<String> = fit.map(|(name, _)| String::from(*name)).collect();
        names.sort_unstable();
        names
    }

    /// What a cell of `column` in the table of `structure` is chosen among, and what
    /// an empty one says. None where a cell is typed.
    pub(super) fn named_in(
        &self,
        structure: &str,
        column: &str,
    ) -> Option<(Vec<String>, &'static str)> {
        let Names::One(link) = relation(structure, column)?.names else {
            return None;
        };
        match link.to {
            Target::Class => Some((self.ability_classes(), "No graph: applies the Effect")),
            Target::Function(role) => Some((self.calculations(role), "No function")),
            Target::Row(_) | Target::Dialogue => None,
        }
    }

    /// The rows offered for the text input `pin` of a node of `kind`.
    pub(super) fn ability_rows(&self, kind: Kind, pin: Pin) -> Option<Vec<Box<str>>> {
        let of = RowKind::of(table_of(kind, pin)?)?;
        let rows = self.project_rows();
        Some(rows.rows(of).map(|(_, name)| name.into()).collect())
    }
}

#[cfg(test)]
mod tests;
