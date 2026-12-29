//! The members of a class another document declares, taken into the importing
//! document as an interface it can build nodes from and reconnect by identity.

use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Authoring, Code, Refactor, Severity};
use visual::document::{DocumentId, GraphId};
use visual::graph::{
    DataType, GraphError, Kind, Literal, NodeId, Pin, Session, SymbolId, ValueType,
};
use visual::semantic::{Access, Scope, Visibility};

/// Document 7 declares `Stats`, with one member of each kind.
struct Source {
    fixture: Fixture,
    base: SymbolId,
    class: SymbolId,
    health: SymbolId,
    heal: SymbolId,
    died: SymbolId,
}

fn rename_variable(fixture: &mut Fixture, id: SymbolId, name: &str) -> Outcome {
    let name = name.into();
    fixture.plan_commit(&Refactor::RenameVariable { id, name })?;
    Ok(())
}

fn source() -> Made<Source> {
    let mut fixture = Fixture::new()?;
    let base = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(base, "Actor")?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(class, "Stats")?;
    fixture.plan_commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let health = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(class),
        ty: DataType::Float,
    })?;
    rename_variable(&mut fixture, health, "health")?;
    let heal = fixture.declare(&Refactor::CreateFunction)?;
    fixture.plan_commit(&Refactor::SetOwner {
        id: heal,
        owner: Some(class),
    })?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: heal,
        inputs: Vec::from([port(None, "amount", Literal::Integer(5))]),
        outputs: Vec::from([port(None, "healed", Literal::Boolean(false))]),
    })?;
    let died = fixture.declare(&Refactor::CreateSignal { owner: Some(class) })?;
    fixture.rename(died, "died")?;
    Ok(Source {
        fixture,
        base,
        class,
        health,
        heal,
        died,
    })
}

/// Document 99, which imports `Stats` and has taken its members.
struct User {
    fixture: Fixture,
    import: SymbolId,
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
        document: DocumentId::new(7),
        symbol: source.class,
        name: "Stats".into(),
    })?;
    let mut user = User { fixture, import };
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

    fn member(&self, name: &str) -> Made<SymbolId> {
        let symbols = self.fixture.authoring.symbols();
        let import = symbols.import(self.import).ok_or("no import")?;
        let found = import.members.iter().find(|m| &*m.name == name);
        Ok(found.ok_or("no such member")?.id)
    }

    fn names(&self) -> Made<Vec<String>> {
        let symbols = self.fixture.authoring.symbols();
        let import = symbols.import(self.import).ok_or("no import")?;
        let mut names: Vec<String> = import.members.iter().map(|m| m.name.to_string()).collect();
        names.sort();
        Ok(names)
    }

    fn pins(&self, node: NodeId) -> Made<Vec<(String, ValueType)>> {
        let session = self.fixture.authoring.session(self.fixture.main);
        let node = session
            .and_then(|s| s.graph().node(node))
            .ok_or("no node")?;
        let pins = node.inputs().iter().chain(node.outputs());
        Ok(pins
            .map(|spec| (spec.label().to_string(), spec.ty))
            .collect())
    }

    fn found(&self, code: Code, source: Option<&Source>) -> usize {
        let other = source.map(|source| &source.fixture.authoring);
        let found = self
            .fixture
            .authoring
            .diagnostics_with(|id| other.filter(|other| other.id() == id));
        found.iter().filter(|finding| finding.code == code).count()
    }
}

#[test]
fn the_members_of_an_imported_class_are_taken_by_name() -> Outcome {
    let source = source()?;
    let user = user(&source)?;
    assert_eq!(user.names()?, ["died", "function", "health"]);
    Ok(())
}

#[test]
fn a_private_member_is_not_taken() -> Outcome {
    let mut source = source()?;
    source.fixture.plan_commit(&Refactor::SetVisibility {
        id: source.health,
        visibility: Visibility::Private,
    })?;
    let user = user(&source)?;
    assert_eq!(user.names()?, ["died", "function"]);
    Ok(())
}

#[test]
fn an_imported_variable_is_read_and_written_with_its_type() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let health = user.member("health")?;
    let get = user.fixture.place(Kind::Get(health))?;
    let set = user.fixture.place(Kind::Set(health))?;
    let whose = ValueType::Data(DataType::Object(user.import));
    assert_eq!(
        user.pins(get)?,
        [
            ("Target".into(), whose),
            ("health".into(), ValueType::FLOAT)
        ]
    );
    user.fixture.connect((get, Pin::Value), (set, Pin::Value))?;
    assert_eq!(user.fixture.links(), 1);
    Ok(())
}

#[test]
fn an_imported_function_is_called_with_its_parameters_and_results() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let call = user.fixture.place(Kind::Call(user.member("function")?))?;
    assert_eq!(
        user.pins(call)?,
        [
            ("Exec".into(), ValueType::Execution),
            ("amount".into(), ValueType::INTEGER),
            (
                "Target".into(),
                ValueType::Data(DataType::Object(user.import))
            ),
            ("Exec".into(), ValueType::Execution),
            ("healed".into(), ValueType::Data(DataType::Boolean)),
        ]
    );
    Ok(())
}

#[test]
fn an_imported_signal_is_emitted_and_handled() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let died = user.member("died")?;
    user.fixture.place(Kind::Emit(died))?;
    user.fixture.place(Kind::Handler(died))?;
    assert_eq!(user.fixture.nodes(), 2);
    assert_eq!(user.found(Code::MissingDeclaration, Some(&source)), 0);
    Ok(())
}

#[test]
fn a_read_only_imported_variable_is_not_written() -> Outcome {
    let mut source = source()?;
    source.fixture.plan_commit(&Refactor::SetAccess {
        id: source.health,
        access: Access::ReadOnly,
    })?;
    let mut user = user(&source)?;
    user.fixture.place(Kind::Set(user.member("health")?))?;
    assert_eq!(user.found(Code::ReadOnlyWrite, Some(&source)), 1);
    Ok(())
}

#[test]
fn a_protected_member_is_used_only_from_a_class_that_inherits_the_import() -> Outcome {
    let mut source = source()?;
    source.fixture.plan_commit(&Refactor::SetVisibility {
        id: source.health,
        visibility: Visibility::Protected,
    })?;
    let mut user = user(&source)?;
    let health = user.member("health")?;
    let outside = user.fixture.place(Kind::Get(health));
    assert_eq!(
        outside.err().map(|error| error.to_string()),
        Some(GraphError::Inaccessible.message().to_string())
    );
    let class = user.fixture.declare(&Refactor::CreateClass)?;
    user.fixture.plan_commit(&Refactor::Reparent {
        class,
        base: Some(user.import),
    })?;
    let method = user.fixture.declare(&Refactor::CreateFunction)?;
    user.fixture.plan_commit(&Refactor::SetOwner {
        id: method,
        owner: Some(class),
    })?;
    let symbols = user.fixture.authoring.symbols();
    let body = symbols.function(method).ok_or("no body")?.graph;
    user.fixture.place_in(body, Kind::Get(health), 0)?;
    Ok(())
}

#[test]
fn a_member_renamed_at_the_source_keeps_its_nodes_and_connections() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    let health = user.member("health")?;
    let get = user.fixture.place(Kind::Get(health))?;
    let set = user.fixture.place(Kind::Set(health))?;
    user.fixture.connect((get, Pin::Value), (set, Pin::Value))?;
    rename_variable(&mut source.fixture, source.health, "vitality")?;
    user.take(&source)?;
    assert_eq!(user.member("vitality")?, health);
    let whose = ValueType::Data(DataType::Object(user.import));
    assert_eq!(
        user.pins(get)?,
        [
            ("Target".into(), whose),
            ("vitality".into(), ValueType::FLOAT)
        ]
    );
    assert_eq!(user.fixture.links(), 1);
    Ok(())
}

#[test]
fn a_type_change_at_the_source_states_the_connections_it_removes() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    let call = user.fixture.place(Kind::Call(user.member("function")?))?;
    let amount = user.fixture.place(Kind::Literal(DataType::Integer))?;
    let session = user.fixture.authoring.session(user.fixture.main);
    let node = session
        .and_then(|s| s.graph().node(call))
        .ok_or("no call")?;
    let input = node.inputs().get(1).ok_or("no parameter")?.pin;
    user.fixture.connect((amount, Pin::Value), (call, input))?;
    let symbols = source.fixture.authoring.symbols();
    let function = symbols.function(source.heal).ok_or("no function")?;
    let id = function.inputs.first().map(|port| port.id);
    let outputs = function.outputs.iter();
    let outputs = outputs
        .map(|p| port(Some(p.id), &p.name, p.default.clone()))
        .collect();
    source.fixture.plan_commit(&Refactor::SetSignature {
        id: source.heal,
        inputs: Vec::from([port(id, "amount", Literal::Text("much".into()))]),
        outputs,
    })?;
    let plan = user.fixture.plan(&user.update(&source)?)?;
    assert_eq!(plan.impact().links, 1);
    assert_eq!(user.fixture.links(), 1);
    user.fixture.commit(plan)?;
    assert_eq!(user.fixture.links(), 0);
    user.fixture.undo()?;
    assert_eq!(user.fixture.links(), 1);
    Ok(())
}

#[test]
fn a_member_removed_at_the_source_takes_its_nodes_only_by_a_plan_that_says_so() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    user.fixture.place(Kind::Emit(user.member("died")?))?;
    source.fixture.plan_commit(&Refactor::Delete(source.died))?;
    assert_eq!(user.fixture.nodes(), 1);
    assert_eq!(user.found(Code::StaleImport, Some(&source)), 1);
    let plan = user.fixture.plan(&user.update(&source)?)?;
    assert_eq!(plan.impact().nodes, 1);
    assert_eq!(user.fixture.nodes(), 1);
    user.fixture.commit(plan)?;
    assert_eq!(user.names()?, ["function", "health"]);
    assert_eq!(user.fixture.nodes(), 0);
    user.fixture.undo()?;
    assert_eq!(user.fixture.nodes(), 1);
    Ok(())
}

#[test]
fn an_interface_that_no_longer_matches_its_source_is_reported() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    assert_eq!(user.found(Code::StaleImport, Some(&source)), 0);
    rename_variable(&mut source.fixture, source.health, "vitality")?;
    assert_eq!(user.found(Code::StaleImport, Some(&source)), 1);
    assert_eq!(user.found(Code::StaleImport, None), 0);
    user.take(&source)?;
    assert_eq!(user.found(Code::StaleImport, Some(&source)), 0);
    Ok(())
}

#[test]
fn an_interface_that_is_already_current_is_not_a_change() -> Outcome {
    let source = source()?;
    let user = user(&source)?;
    let refused = user.fixture.authoring.plan(&user.update(&source)?);
    assert!(refused.is_err());
    Ok(())
}

#[test]
fn a_member_whose_type_only_its_document_knows_is_left_out_by_name() -> Outcome {
    let mut source = source()?;
    let structure = source.fixture.declare(&Refactor::CreateStructure)?;
    let loot = source.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(source.class),
        ty: DataType::Struct(structure),
    })?;
    rename_variable(&mut source.fixture, loot, "loot")?;
    let user = user(&source)?;
    assert_eq!(user.names()?, ["died", "function", "health"]);
    let symbols = user.fixture.authoring.symbols();
    let import = symbols.import(user.import).ok_or("no import")?;
    let left: Vec<&str> = import.withheld.iter().map(|name| &**name).collect();
    assert_eq!(left, ["loot"]);
    // Leaving a member out is said, and does not stop a build.
    assert_eq!(user.found(Code::WithheldMember, Some(&source)), 1);
    assert_eq!(Code::WithheldMember.severity(), Severity::Warning);
    Ok(())
}

#[test]
fn a_member_that_refers_to_an_imported_class_refers_to_that_import() -> Outcome {
    let mut source = source()?;
    let owner = source.fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(source.class),
        ty: DataType::Object(source.class),
    })?;
    rename_variable(&mut source.fixture, owner, "owner")?;
    let mut user = user(&source)?;
    let get = user.fixture.place(Kind::Get(user.member("owner")?))?;
    let ty = ValueType::Data(DataType::Object(user.import));
    assert_eq!(
        user.pins(get)?,
        [("Target".into(), ty), ("owner".into(), ty)]
    );
    Ok(())
}

#[test]
fn a_taken_interface_is_saved_with_the_document() -> Outcome {
    let source = source()?;
    let user = user(&source)?;
    let reopened = user.fixture.reopened()?;
    assert_eq!(reopened.symbols, *user.fixture.authoring.symbols());
    Ok(())
}

#[test]
fn removing_the_import_states_the_nodes_of_its_members_and_undo_returns_them() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let health = user.member("health")?;
    user.fixture.place(Kind::Get(health))?;
    let plan = user.fixture.plan(&Refactor::Delete(user.import))?;
    assert_eq!(plan.impact().nodes, 1);
    user.fixture.commit(plan)?;
    assert!(user.fixture.authoring.symbols().imports.is_empty());
    assert_eq!(user.fixture.nodes(), 0);
    user.fixture.undo()?;
    assert_eq!(user.member("health")?, health);
    assert_eq!(user.fixture.nodes(), 1);
    Ok(())
}

/// Connect a variable of type `from` to the write of a variable of type `to`.
fn connects(fixture: &mut Fixture, from: SymbolId, to: SymbolId) -> Made<bool> {
    let mut variable = |class| {
        fixture.declare(&Refactor::CreateVariable {
            scope: Scope::Member,
            ty: DataType::Object(class),
        })
    };
    let (read, write) = (variable(from)?, variable(to)?);
    let read = fixture.place(Kind::Get(read))?;
    let write = fixture.place(Kind::Set(write))?;
    Ok(fixture
        .connect((read, Pin::Value), (write, Pin::Value))
        .is_ok())
}

#[test]
fn an_imported_class_is_accepted_where_its_imported_base_is_expected() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let base = user.fixture.declare(&Refactor::Import {
        document: DocumentId::new(7),
        symbol: source.base,
        name: "Actor".into(),
    })?;
    assert!(connects(&mut user.fixture, user.import, base)?);
    assert!(!connects(&mut user.fixture, base, user.import)?);
    Ok(())
}

#[test]
fn a_local_class_is_accepted_where_any_imported_ancestor_is_expected() -> Outcome {
    let source = source()?;
    let mut user = user(&source)?;
    let base = user.fixture.declare(&Refactor::Import {
        document: DocumentId::new(7),
        symbol: source.base,
        name: "Actor".into(),
    })?;
    let local = user.fixture.declare(&Refactor::CreateClass)?;
    user.fixture.plan_commit(&Refactor::Reparent {
        class: local,
        base: Some(user.import),
    })?;
    assert!(connects(&mut user.fixture, local, user.import)?);
    assert!(connects(&mut user.fixture, local, base)?);
    assert!(!connects(&mut user.fixture, user.import, local)?);
    Ok(())
}

#[test]
fn a_base_removed_at_the_source_ends_the_relation_once_the_interface_is_updated() -> Outcome {
    let mut source = source()?;
    let mut user = user(&source)?;
    let base = user.fixture.declare(&Refactor::Import {
        document: DocumentId::new(7),
        symbol: source.base,
        name: "Actor".into(),
    })?;
    source.fixture.plan_commit(&Refactor::Reparent {
        class: source.class,
        base: None,
    })?;
    user.take(&source)?;
    assert!(!connects(&mut user.fixture, user.import, base)?);
    Ok(())
}
