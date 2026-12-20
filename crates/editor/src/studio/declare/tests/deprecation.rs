//! Marking a member as deprecated from its Inspector.

use super::{Outcome, act, add, selected, studio};
use crate::studio::Studio;
use crate::studio::declare::{Act, NewSymbol};
use visual::authoring::Code;
use visual::graph::{GraphError, Kind, SymbolId};
use visual::semantic::Access;

fn note(studio: &Studio, id: SymbolId) -> Option<&str> {
    let document = studio.workspace.document()?;
    document.authoring().symbols().deprecation(id)
}

fn warned(studio: &Studio) -> bool {
    let findings = studio.declarations.findings();
    findings.iter().any(|held| held.code == Code::DeprecatedUse)
}

#[test]
fn a_member_is_marked_deprecated_and_says_what_to_use() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let id = selected(&studio)?;
    add(&mut studio, Kind::Get(id))?;
    act(&mut studio, Act::Select(id));
    assert!(!warned(&studio));

    act(&mut studio, Act::Deprecate(true));
    assert_eq!(note(&studio, id), Some(""));
    assert!(warned(&studio));
    act(&mut studio, Act::Note(String::from("Use vitality")));
    act(&mut studio, Act::CommitNote);
    assert_eq!(note(&studio, id), Some("Use vitality"));

    // What is typed is applied when its author goes on to something else.
    act(&mut studio, Act::Note(String::from("Use vigour")));
    act(&mut studio, Act::Access(Access::ReadOnly));
    assert_eq!(note(&studio, id), Some("Use vigour"));

    act(&mut studio, Act::Deprecate(false));
    assert_eq!(note(&studio, id), None);
    assert!(!warned(&studio));
    Ok::<(), GraphError>(())
}
