//! What the program declares, as the lists the generated crate is told apart by.

use crate::ir::{Function, Program};
use crate::readable::Instanced;

/// The classes a Debug build numbers its instances by.
pub(super) fn instanced(program: &Program) -> Vec<Instanced> {
    let classes = program.classes.iter().map(|class| Instanced {
        document: class.id.document,
        name: class.name.clone(),
    });
    classes.collect()
}

/// The class of each function, in the order a Debug build numbers them.
pub(super) fn owners(program: &Program) -> Vec<Option<u32>> {
    let owner = |function: &Function| {
        let classes = &program.classes;
        let at = classes
            .iter()
            .position(|class| Some(class.id) == function.owner);
        at.map(crate::origin::number)
    };
    program.functions.iter().map(owner).collect()
}

pub(super) fn declarations(program: &Program) -> Vec<(u128, u32)> {
    let functions = program.functions.iter().map(|item| item.id);
    let classes = program.classes.iter().map(|item| item.id);
    let structures = program.structures.iter().map(|item| item.id);
    let enumerations = program.enumerations.iter().map(|item| item.id);
    let all: std::collections::BTreeSet<_> = functions
        .chain(classes)
        .chain(structures)
        .chain(enumerations)
        .map(|held| (held.document, held.id.number()))
        .collect();
    all.into_iter().collect()
}
