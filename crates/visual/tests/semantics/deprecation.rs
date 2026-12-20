//! Members their author no longer wants used, and the nodes that still use them.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, Code, Refactor, Severity};
use visual::graph::{DataType, Kind, NodeId, SymbolId};
use visual::semantic::Scope;

/// The nodes warned about, with the documents `open` supplies.
fn warned(fixture: &Fixture, open: &[&Authoring]) -> Vec<NodeId> {
    let found = fixture
        .authoring
        .diagnostics_with(|id| open.iter().copied().find(|other| other.id() == id));
    let deprecated = found.iter().filter(|held| held.code == Code::DeprecatedUse);
    deprecated.filter_map(|held| held.node).collect()
}

fn mark(fixture: &mut Fixture, id: SymbolId, note: Option<&str>) -> Outcome {
    let note = note.map(Box::from);
    fixture.plan_commit(&Refactor::SetDeprecated { id, note })?;
    Ok(())
}

#[test]
fn a_node_that_uses_a_deprecated_member_is_warned_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let health = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    })?;
    let heal = fixture.declare(&Refactor::CreateFunction)?;
    let read = fixture.place(Kind::Get(health))?;
    let call = fixture.place(Kind::Call(heal))?;
    assert!(warned(&fixture, &[]).is_empty());
    let before = fixture.snapshot()?.schema();

    mark(&mut fixture, health, Some("Use vitality"))?;
    mark(&mut fixture, heal, Some(""))?;
    assert_eq!(warned(&fixture, &[]), [read, call]);
    assert_eq!(Code::DeprecatedUse.severity(), Severity::Warning);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    assert_eq!(fixture.snapshot()?.schema(), 10);
    let symbols = fixture.authoring.symbols();
    let note = symbols
        .variable(health)
        .and_then(|held| held.deprecated.as_deref());
    assert_eq!(note, Some("Use vitality"));

    mark(&mut fixture, health, None)?;
    mark(&mut fixture, heal, None)?;
    assert!(warned(&fixture, &[]).is_empty());
    assert_eq!(fixture.snapshot()?.schema(), before);
    Ok(())
}

#[test]
fn a_member_deprecated_in_its_document_warns_the_one_that_imports_it() -> Outcome {
    let mut lender = Fixture::numbered(7)?;
    let strike = lender.declare(&Refactor::CreateFunction)?;
    let mut fixture = Fixture::numbered(41)?;
    let document = lender.authoring.id();
    let name = "Combat".into();
    let id = fixture.declare(&Refactor::ImportLibrary { document, name })?;
    let whole = fixture
        .authoring
        .interface_with_types(id, |_| Some(&lender.authoring));
    let interface = whole.ok_or("no interface")?;
    fixture.plan_commit(&Refactor::UpdateImport { id, interface })?;
    let import = fixture.authoring.symbols().import(id).ok_or("no import")?;
    let member = import.members.first().ok_or("no member")?.id;
    let call = fixture.place(Kind::Call(member))?;
    assert!(warned(&fixture, &[&lender.authoring]).is_empty());

    mark(&mut lender, strike, Some("Use smash"))?;
    assert_eq!(warned(&fixture, &[&lender.authoring]), [call]);
    let note = fixture
        .authoring
        .deprecation_of(member, |id| (id == document).then_some(&lender.authoring));
    assert_eq!(note, Some("Use smash"));
    // Nothing is known of a document that is not there.
    assert!(warned(&fixture, &[]).is_empty());
    Ok(())
}

#[test]
fn only_a_member_variable_or_a_function_is_deprecated() -> Made<()> {
    let mut fixture = Fixture::new()?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: None })?;
    let note = Some(Box::from("no"));
    let refused = fixture.plan(&Refactor::SetDeprecated { id: signal, note });
    assert!(refused.is_err());
    Ok(())
}
