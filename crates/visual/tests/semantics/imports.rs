//! Classes declared by another document, resolved against the documents that
//! are available when they are looked at.

use crate::engine::catalog;
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, Code, ImportedClass, MemberKind, Refactor};
use visual::document::DocumentId;
use visual::graph::{DataType, GraphError, Session, SymbolId};
use visual::semantic::{Scope, Visibility};

struct Source {
    fixture: Fixture,
    base: SymbolId,
    class: SymbolId,
}

/// `PlayerStats` inherits from `CharacterStats`. The base has a public
/// variable and a private one, the class a protected signal.
fn source() -> Made<Source> {
    let mut fixture = Fixture::new()?;
    let base = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(base, "CharacterStats")?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(class, "PlayerStats")?;
    fixture.plan_commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let health = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(base),
        ty: DataType::Float,
    })?;
    fixture.plan_commit(&Refactor::RenameVariable {
        id: health,
        name: "health".into(),
    })?;
    let secret = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(base),
        ty: DataType::Integer,
    })?;
    fixture.plan_commit(&Refactor::SetVisibility {
        id: secret,
        visibility: Visibility::Private,
    })?;
    let signal = fixture.declare(&Refactor::CreateSignal { owner: Some(class) })?;
    fixture.rename(signal, "levelled_up")?;
    fixture.plan_commit(&Refactor::SetVisibility {
        id: signal,
        visibility: Visibility::Protected,
    })?;
    Ok(Source {
        fixture,
        base,
        class,
    })
}

fn importing(class: SymbolId) -> Made<(Authoring, SymbolId)> {
    let session = Session::new(16, 16).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let document = Authoring::new(DocumentId::new(99), graphs);
    let mut document = document.map_err(|error| error.message())?;
    let plan = document.plan(&Refactor::Import {
        document: DocumentId::new(7),
        symbol: class,
        name: "PlayerStats".into(),
    });
    let outcome = document.commit(plan.map_err(|error| error.message())?);
    let id = outcome.map_err(|error| error.message())?.symbol;
    Ok((document, id.ok_or("nothing was imported")?))
}

fn resolve<'a>(
    document: &'a Authoring,
    import: SymbolId,
    open: &'a [&'a Authoring],
) -> Made<ImportedClass<'a>> {
    let resolved = document.imported_class(import, |id| {
        open.iter().copied().find(|other| other.id() == id)
    });
    resolved.ok_or_else(|| "not an import".into())
}

#[test]
fn an_import_resolves_to_the_members_another_document_may_use() -> Outcome {
    let source = source()?;
    let (document, import) = importing(source.class)?;
    let open = [&source.fixture.authoring];
    let ImportedClass::Resolved { name, members, .. } = resolve(&document, import, &open)? else {
        return Err("the import did not resolve".into());
    };
    assert_eq!(name, "PlayerStats");
    let found: Vec<_> = members
        .iter()
        .map(|member| (member.name, member.visibility, member.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("levelled_up", Visibility::Protected, MemberKind::Signal),
            (
                "health",
                Visibility::Public,
                MemberKind::Variable(DataType::Float)
            ),
        ]
    );
    Ok(())
}

#[test]
fn an_import_from_a_document_that_is_not_open_is_unavailable() -> Outcome {
    let source = source()?;
    let (document, import) = importing(source.class)?;
    let resolved = resolve(&document, import, &[])?;
    assert!(matches!(resolved, ImportedClass::Unavailable));
    Ok(())
}

#[test]
fn an_import_of_a_class_its_document_no_longer_declares_is_missing() -> Outcome {
    let mut source = source()?;
    let (document, import) = importing(source.class)?;
    source
        .fixture
        .plan_commit(&Refactor::Delete(source.class))?;
    let open = [&source.fixture.authoring];
    let resolved = resolve(&document, import, &open)?;
    assert!(matches!(resolved, ImportedClass::Missing));
    Ok(())
}

#[test]
fn a_rename_in_the_source_is_seen_through_the_identity() -> Outcome {
    let mut source = source()?;
    let (document, import) = importing(source.class)?;
    source.fixture.rename(source.class, "HeroStats")?;
    source.fixture.rename(source.base, "Stats")?;
    let open = [&source.fixture.authoring];
    let ImportedClass::Resolved { name, .. } = resolve(&document, import, &open)? else {
        return Err("the import did not resolve".into());
    };
    assert_eq!(name, "HeroStats");
    Ok(())
}

#[test]
fn findings_follow_what_is_available() -> Outcome {
    let mut source = source()?;
    let (document, _) = importing(source.class)?;
    let codes = |open: &[&Authoring]| -> Vec<Code> {
        let found =
            document.diagnostics_with(|id| open.iter().copied().find(|other| other.id() == id));
        found.iter().map(|finding| finding.code).collect()
    };
    assert_eq!(codes(&[]), [Code::UnavailableImport]);
    assert_eq!(codes(&[&source.fixture.authoring]), []);
    source
        .fixture
        .plan_commit(&Refactor::Delete(source.class))?;
    let codes = document.diagnostics_with(|_| Some(&source.fixture.authoring));
    let codes: Vec<Code> = codes.iter().map(|finding| finding.code).collect();
    assert_eq!(codes, [Code::MissingImport]);
    Ok(())
}

#[test]
fn an_import_whose_base_cannot_be_resolved_is_reported() -> Outcome {
    let mut source = source()?;
    let far = source.fixture.declare(&Refactor::Import {
        document: DocumentId::new(41),
        symbol: SymbolId::new(2),
        name: "Entity".into(),
    })?;
    source.fixture.plan_commit(&Refactor::Reparent {
        class: source.base,
        base: Some(far),
    })?;
    let (document, import) = importing(source.class)?;
    let open = [&source.fixture.authoring];
    let resolved = resolve(&document, import, &open)?;
    assert!(matches!(
        resolved,
        ImportedClass::Resolved {
            complete: false,
            ..
        }
    ));
    let found = document.diagnostics_with(|id| open.iter().copied().find(|other| other.id() == id));
    let found: Vec<_> = found.iter().map(|f| (f.code, f.symbol)).collect();
    assert_eq!(found, [(Code::UnavailableImport, Some(import))]);
    Ok(())
}

/// Takes `class` of `other` into `fixture`, with the engine class it extends.
fn taking(fixture: &mut Fixture, other: &Fixture, class: SymbolId) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::Import {
        document: other.authoring.id(),
        symbol: class,
        name: "Other".into(),
    })?;
    let source = &other.authoring;
    let interface = fixture
        .authoring
        .interface_of(id, |of| (of == source.id()).then_some(source));
    let interface = interface.ok_or("the import did not resolve")?;
    fixture.plan_commit(&Refactor::UpdateImport { id, interface })?;
    Ok(id)
}

fn counted_class(fixture: &mut Fixture) -> Made<SymbolId> {
    let engine = catalog().ok_or("the engine is not well formed")?;
    let offer = engine.offer_class("RefCounted").ok_or("no class")?;
    let base = Some(fixture.declare(&Refactor::Take(Box::new(offer)))?);
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent { class, base })?;
    Ok(class)
}

#[test]
fn members_of_two_documents_that_keep_each_other_are_said() -> Outcome {
    let mut here = Fixture::new()?;
    let mut there = Fixture::numbered(99)?;
    let mine = counted_class(&mut here)?;
    let theirs = counted_class(&mut there)?;
    let taken = taking(&mut here, &there, theirs)?;
    here.declare(&Refactor::CreateVariable {
        scope: Scope::Class(mine),
        ty: DataType::Object(taken),
    })?;
    let said = |of: &Fixture, other: Option<&Fixture>| {
        let open = other.map(|other| &other.authoring);
        let found = of
            .authoring
            .diagnostics_with(|id| open.filter(|held| held.id() == id));
        found.iter().any(|held| held.code == Code::CountedCycle)
    };
    assert!(!said(&here, Some(&there)));
    let back = taking(&mut there, &here, mine)?;
    there.declare(&Refactor::CreateVariable {
        scope: Scope::Class(theirs),
        ty: DataType::Object(back),
    })?;
    assert!(said(&here, Some(&there)));
    assert!(said(&there, Some(&here)));
    // What the other document declares is not guessed.
    assert!(!said(&here, None));
    Ok(())
}
