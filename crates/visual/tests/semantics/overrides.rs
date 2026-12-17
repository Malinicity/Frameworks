//! Replacing an inherited function when the class it is inherited from is
//! declared in another document.

use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Authoring, Code, Refactor, StructureError};
use visual::document::{DocumentId, GraphId};
use visual::graph::{GraphError, Literal, Session, SymbolId};
use visual::semantic::{Scope, Visibility};

/// Document 7 declares `Stats` with `heal(amount: Integer) -> (healed: Boolean)`.
struct Source {
    fixture: Fixture,
    class: SymbolId,
    heal: SymbolId,
    graph: GraphId,
}

fn sign(fixture: &mut Fixture, id: SymbolId, amount: Literal) -> Outcome {
    fixture.plan_commit(&Refactor::SetSignature {
        id,
        inputs: Vec::from([port(None, "amount", amount)]),
        outputs: Vec::from([port(None, "healed", Literal::Boolean(false))]),
    })?;
    Ok(())
}

fn source() -> Made<Source> {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(class, "Stats")?;
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (heal, graph) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    fixture.plan_commit(&Refactor::SetOwner {
        id: heal,
        owner: Some(class),
    })?;
    let renamed = fixture.authoring.rename_graph(graph, "Stats.heal");
    renamed.map_err(|error| error.message())?;
    sign(&mut fixture, heal, Literal::Integer(5))?;
    Ok(Source {
        fixture,
        class,
        heal,
        graph,
    })
}

/// Document 99: `Player` inherits from the imported `Stats` and declares a
/// function with the name and signature of `heal`.
struct User {
    fixture: Fixture,
    import: SymbolId,
    class: SymbolId,
    own: SymbolId,
}

fn user(source: &Source) -> Made<User> {
    let session = Session::new(256, 256).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let authoring = Authoring::new(DocumentId::new(99), graphs);
    let mut fixture = Fixture {
        authoring: authoring.map_err(|error| error.message())?,
        main: GraphId::new(0),
    };
    let import = fixture.declare(&Refactor::Import {
        document: source.fixture.authoring.id(),
        symbol: source.class,
        name: "Stats".into(),
    })?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(class, "Player")?;
    fixture.plan_commit(&Refactor::Reparent {
        class,
        base: Some(import),
    })?;
    let outcome = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (own, graph) = outcome.symbol.zip(outcome.graph).ok_or("no function")?;
    fixture.plan_commit(&Refactor::SetOwner {
        id: own,
        owner: Some(class),
    })?;
    let renamed = fixture.authoring.rename_graph(graph, "Player.heal");
    renamed.map_err(|error| error.message())?;
    sign(&mut fixture, own, Literal::Integer(5))?;
    let mut user = User {
        fixture,
        import,
        class,
        own,
    };
    user.take(source)?;
    Ok(user)
}

impl User {
    fn update(&self, source: &Source) -> Made<Refactor> {
        let other = &source.fixture.authoring;
        let interface = self
            .fixture
            .authoring
            .interface_of(self.import, |id| (id == other.id()).then_some(other));
        let interface = interface.ok_or("the import did not resolve")?;
        Ok(Refactor::UpdateImport {
            id: self.import,
            interface,
        })
    }

    fn take(&mut self, source: &Source) -> Outcome {
        let refactor = self.update(source)?;
        self.fixture.plan_commit(&refactor)?;
        Ok(())
    }

    fn heal(&self) -> Made<SymbolId> {
        let import = self.fixture.authoring.symbols().import(self.import);
        let members = &import.ok_or("no import")?.members;
        let found = members.iter().find(|member| &*member.name == "heal");
        Ok(found.ok_or("heal was not taken")?.id)
    }

    fn replace(&self) -> Made<Refactor> {
        Ok(Refactor::SetOverride {
            function: self.own,
            target: Some(self.heal()?),
        })
    }

    fn overridden(&self) -> Option<SymbolId> {
        self.fixture
            .authoring
            .symbols()
            .function(self.own)?
            .overrides
    }

    fn incompatible(&self) -> usize {
        let findings = self.fixture.authoring.diagnostics();
        let found = findings.iter();
        found
            .filter(|f| f.code == Code::IncompatibleOverride)
            .count()
    }
}

fn refused(user: &User, refactor: &Refactor) -> bool {
    matches!(
        user.fixture.authoring.plan(refactor),
        Err(StructureError::IncompatibleOverride)
    )
}

#[test]
fn a_function_inherited_through_an_import_can_be_overridden() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let refactor = user.replace()?;
    user.fixture.plan_commit(&refactor)?;
    assert_eq!(user.overridden(), Some(user.heal()?));
    assert_eq!(user.incompatible(), 0);
    assert_eq!(user.fixture.reopened()?, user.fixture.snapshot()?);
    user.fixture.undo()?;
    assert_eq!(user.overridden(), None);
    Ok(())
}

#[test]
fn an_imported_function_with_another_signature_cannot_be_overridden() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let own = user.own;
    let declared = user.fixture.authoring.symbols().function(own);
    let outputs = declared.map(|f| f.outputs.len()).ok_or("no function")?;
    assert_eq!(outputs, 1);
    user.fixture.plan_commit(&Refactor::SetSignature {
        id: own,
        inputs: Vec::new(),
        outputs: Vec::new(),
    })?;
    assert!(refused(&user, &user.replace()?));
    Ok(())
}

#[test]
fn a_class_that_does_not_inherit_the_import_cannot_override_it() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    user.fixture.plan_commit(&Refactor::Reparent {
        class: user.class,
        base: None,
    })?;
    assert!(refused(&user, &user.replace()?));
    Ok(())
}

#[test]
fn an_imported_variable_is_not_something_to_override() -> Outcome {
    let mut source = source()?;
    source.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(source.class),
        ty: visual::graph::DataType::Float,
    })?;
    let user = user(&source)?;
    let import = user.fixture.authoring.symbols().import(user.import);
    let members = &import.ok_or("no import")?.members;
    let variable = members.iter().find(|member| &*member.name != "heal");
    let refactor = Refactor::SetOverride {
        function: user.own,
        target: Some(variable.ok_or("the variable was not taken")?.id),
    };
    assert!(refused(&user, &refactor));
    Ok(())
}

#[test]
fn a_signature_changed_in_the_source_is_reported_once_it_is_taken() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    let refactor = user.replace()?;
    user.fixture.plan_commit(&refactor)?;
    sign(&mut source.fixture, source.heal, Literal::Boolean(false))?;
    assert_eq!(user.incompatible(), 0);
    user.take(&source)?;
    assert_eq!(user.incompatible(), 1);
    Ok(())
}

#[test]
fn a_function_withdrawn_by_the_source_releases_its_override_and_says_so() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    let refactor = user.replace()?;
    user.fixture.plan_commit(&refactor)?;
    let was = user.overridden();
    source.fixture.plan_commit(&Refactor::SetVisibility {
        id: source.heal,
        visibility: Visibility::Private,
    })?;
    let plan = user.fixture.plan(&user.update(&source)?)?;
    assert_eq!(plan.impact().overrides, 1);
    user.fixture.commit(plan)?;
    assert_eq!(user.overridden(), None);
    user.fixture.undo()?;
    assert_eq!(user.overridden(), was);
    Ok(())
}

#[test]
fn deleting_the_import_releases_the_overrides_of_its_members() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let refactor = user.replace()?;
    user.fixture.plan_commit(&refactor)?;
    let plan = user.fixture.plan(&Refactor::Delete(user.import))?;
    assert_eq!(plan.impact().overrides, 1);
    user.fixture.commit(plan)?;
    assert_eq!(user.overridden(), None);
    Ok(())
}

#[test]
fn leaving_the_imported_base_releases_the_override() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let refactor = user.replace()?;
    user.fixture.plan_commit(&refactor)?;
    let plan = user.fixture.plan(&Refactor::Reparent {
        class: user.class,
        base: None,
    })?;
    assert_eq!(plan.impact().overrides, 1);
    Ok(())
}

#[test]
fn the_functions_offered_for_overriding_include_the_imported_ones() -> Outcome {
    let source = source()?;
    let user = user(&source)?;
    let offered = user.fixture.authoring.override_targets(user.own);
    assert_eq!(offered, [(user.heal()?, String::from("Stats.heal"))]);
    let base = source.fixture.authoring.override_targets(source.heal);
    assert_eq!(base, []);
    assert!(source.fixture.authoring.name(source.graph).is_some());
    Ok(())
}
