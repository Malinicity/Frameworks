//! A function declared pure is called for its results alone: its call takes
//! no execution, and its body changes nothing outside its own locals.

use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Authoring, Code, Extraction, Refactor};
use visual::document::{DocumentId, GraphId};
use visual::graph::{DataType, GraphError, Kind, Literal, Pin, Session, SymbolId, ValueType};
use visual::semantic::{Purity, Scope};

struct Pure {
    fixture: Fixture,
    function: SymbolId,
    body: GraphId,
}

fn declared() -> Made<Pure> {
    let mut fixture = Fixture::new()?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: function,
        inputs: Vec::from([port(None, "amount", Literal::Integer(1))]),
        outputs: Vec::from([port(None, "total", Literal::Integer(0))]),
    })?;
    let symbols = fixture.authoring.symbols();
    let body = symbols.function(function).ok_or("no function")?.graph;
    Ok(Pure {
        fixture,
        function,
        body,
    })
}

fn pure() -> Made<Pure> {
    let mut made = declared()?;
    made.make(Purity::Pure)?;
    Ok(made)
}

impl Pure {
    fn make(&mut self, purity: Purity) -> Outcome {
        let id = self.function;
        self.fixture
            .plan_commit(&Refactor::SetPurity { id, purity })?;
        Ok(())
    }

    fn member(&mut self, scope: Scope) -> Made<SymbolId> {
        self.fixture.declare(&Refactor::CreateVariable {
            scope,
            ty: DataType::Integer,
        })
    }

    fn effects(&self) -> usize {
        let found = self.fixture.authoring.diagnostics();
        let effects = found.iter().filter(|f| f.code == Code::EffectInPure);
        effects.count()
    }
}

#[test]
fn a_call_to_a_pure_function_has_data_pins_only() -> Outcome {
    let mut made = pure()?;
    let call = made.fixture.place(Kind::Call(made.function))?;
    let session = made.fixture.authoring.session(made.fixture.main);
    let node = session
        .and_then(|s| s.graph().node(call))
        .ok_or("no call")?;
    let pins = node.inputs().iter().chain(node.outputs());
    let types: Vec<ValueType> = pins.map(|spec| spec.ty).collect();
    assert_eq!(types, [ValueType::INTEGER, ValueType::INTEGER]);
    Ok(())
}

#[test]
fn making_a_function_pure_states_the_execution_connections_it_removes() -> Outcome {
    let mut made = declared()?;
    let first = made.fixture.place(Kind::Call(made.function))?;
    let second = made.fixture.place(Kind::Call(made.function))?;
    made.fixture
        .connect((first, Pin::Next), (second, Pin::Enter))?;
    let plan = made.fixture.plan(&Refactor::SetPurity {
        id: made.function,
        purity: Purity::Pure,
    })?;
    assert_eq!(plan.impact().links, 1);
    assert_eq!(made.fixture.links(), 1);
    made.fixture.commit(plan)?;
    assert_eq!(made.fixture.links(), 0);
    made.fixture.undo()?;
    assert_eq!(made.fixture.links(), 1);
    Ok(())
}

#[test]
fn execution_goes_on_past_calls_that_become_pure() -> Outcome {
    let mut made = declared()?;
    let before = made.fixture.place(Kind::Print)?;
    let first = made.fixture.place(Kind::Call(made.function))?;
    let second = made.fixture.place(Kind::Call(made.function))?;
    let after = made.fixture.place(Kind::Print)?;
    for (from, to) in [(before, first), (first, second), (second, after)] {
        made.fixture.connect((from, Pin::Next), (to, Pin::Enter))?;
    }
    // Three connections go and one takes their place: two are lost.
    let change = Refactor::SetPurity {
        id: made.function,
        purity: Purity::Pure,
    };
    let planned = made.fixture.authoring.plan(&change);
    assert_eq!(planned.map_err(|error| error.message())?.impact().links, 2);
    made.make(Purity::Pure)?;
    let session = made.fixture.authoring.session(made.fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let ends = |link: visual::graph::Link| (link.from.node, link.to.node);
    let links: Vec<_> = graph.edges().map(ends).collect();
    assert_eq!(links, [(before, after)]);
    made.fixture.undo()?;
    assert_eq!(made.fixture.links(), 3);
    Ok(())
}

#[test]
fn declaring_the_purity_a_function_already_has_is_not_a_change() -> Outcome {
    let made = pure()?;
    let again = Refactor::SetPurity {
        id: made.function,
        purity: Purity::Pure,
    };
    assert!(made.fixture.authoring.plan(&again).is_err());
    Ok(())
}

#[test]
fn a_pure_function_writes_its_own_locals() -> Outcome {
    let mut made = pure()?;
    let local = made.member(Scope::Local(made.function))?;
    made.fixture.place_in(made.body, Kind::Set(local), 0)?;
    assert_eq!(made.effects(), 0);
    Ok(())
}

#[test]
fn a_pure_function_reads_a_member() -> Outcome {
    let mut made = pure()?;
    let member = made.member(Scope::Member)?;
    made.fixture.place_in(made.body, Kind::Get(member), 0)?;
    assert_eq!(made.effects(), 0);
    Ok(())
}

#[test]
fn writing_a_member_in_a_pure_function_is_reported() -> Outcome {
    let mut made = pure()?;
    let member = made.member(Scope::Member)?;
    made.fixture.place_in(made.body, Kind::Set(member), 0)?;
    assert_eq!(made.effects(), 1);
    made.make(Purity::Impure)?;
    assert_eq!(made.effects(), 0);
    Ok(())
}

#[test]
fn emitting_a_signal_in_a_pure_function_is_reported() -> Outcome {
    let mut made = pure()?;
    let signal = made
        .fixture
        .declare(&Refactor::CreateSignal { owner: None })?;
    made.fixture.place_in(made.body, Kind::Emit(signal), 0)?;
    assert_eq!(made.effects(), 1);
    Ok(())
}

#[test]
fn an_effect_of_the_catalog_in_a_pure_function_is_reported() -> Outcome {
    let mut made = pure()?;
    made.fixture.place_in(made.body, Kind::Print, 0)?;
    assert_eq!(made.effects(), 1);
    Ok(())
}

#[test]
fn a_pure_function_calls_pure_functions_only() -> Outcome {
    let mut made = pure()?;
    let other = made.fixture.declare(&Refactor::CreateFunction)?;
    made.fixture.place_in(made.body, Kind::Call(other), 0)?;
    assert_eq!(made.effects(), 1);
    made.fixture.plan_commit(&Refactor::SetPurity {
        id: other,
        purity: Purity::Pure,
    })?;
    assert_eq!(made.effects(), 0);
    Ok(())
}

#[test]
fn an_effect_inside_a_collapsed_graph_is_reported_there() -> Outcome {
    let mut made = pure()?;
    let print = made.fixture.place_in(made.body, Kind::Print, 0)?;
    made.fixture.plan_commit(&Refactor::Extract {
        graph: made.body,
        nodes: Vec::from([print]),
        into: Extraction::Collapse,
    })?;
    let found = made.fixture.authoring.diagnostics();
    let effects: Vec<_> = found
        .iter()
        .filter(|f| f.code == Code::EffectInPure)
        .collect();
    assert_eq!(effects.len(), 1);
    assert!(effects.iter().all(|finding| finding.graph != made.body));
    Ok(())
}

#[test]
fn a_reusable_macro_with_an_effect_is_reported_where_a_pure_function_uses_it() -> Outcome {
    let mut made = pure()?;
    let expansion = made.fixture.declare(&Refactor::CreateMacro)?;
    let symbols = made.fixture.authoring.symbols();
    let inside = symbols.expansion(expansion).ok_or("no macro")?.graph;
    made.fixture
        .place_in(made.body, Kind::Expand(expansion), 0)?;
    assert_eq!(made.effects(), 0);
    made.fixture.place_in(inside, Kind::Print, 0)?;
    let found = made.fixture.authoring.diagnostics();
    let effects: Vec<_> = found
        .iter()
        .filter(|f| f.code == Code::EffectInPure)
        .collect();
    assert_eq!(effects.len(), 1);
    assert!(effects.iter().all(|finding| finding.graph == made.body));
    Ok(())
}

#[test]
fn an_override_that_changes_purity_is_incompatible() -> Outcome {
    let mut fixture = Fixture::new()?;
    let base = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(base, "Actor")?;
    let derived = fixture.declare(&Refactor::CreateClass)?;
    fixture.rename(derived, "Player")?;
    fixture.plan_commit(&Refactor::Reparent {
        class: derived,
        base: Some(base),
    })?;
    let mut method = |owner, name: &str| -> Made<SymbolId> {
        let id = fixture.declare(&Refactor::CreateFunction)?;
        fixture.plan_commit(&Refactor::SetOwner {
            id,
            owner: Some(owner),
        })?;
        let symbols = fixture.authoring.symbols();
        let graph = symbols.function(id).ok_or("no body")?.graph;
        let renamed = fixture.authoring.rename_graph(graph, name);
        renamed.map_err(|error| error.message())?;
        Ok(id)
    };
    let inherited = method(base, "Actor.total")?;
    let replacement = method(derived, "Player.mine")?;
    // An override shares the name of what it replaces, which only a document
    // that already holds the override admits.
    let mut data = fixture.snapshot()?;
    for function in &mut data.symbols.functions {
        if function.id == replacement {
            function.overrides = Some(inherited);
        }
    }
    for named in &mut data.graphs {
        if &*named.name == "Player.mine" {
            named.name = "Player.total".into();
        }
    }
    let restored = Authoring::restore(&data);
    fixture.authoring = restored.map_err(|error| error.message())?;
    let incompatible = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics();
        found.iter().any(|f| f.code == Code::IncompatibleOverride)
    };
    assert!(!incompatible(&fixture));
    fixture.plan_commit(&Refactor::SetPurity {
        id: replacement,
        purity: Purity::Pure,
    })?;
    assert!(incompatible(&fixture));
    Ok(())
}

#[test]
fn purity_is_saved_with_the_function() -> Outcome {
    let made = pure()?;
    let reopened = made.fixture.reopened()?;
    assert_eq!(reopened.symbols, *made.fixture.authoring.symbols());
    let found = reopened.symbols.function(made.function);
    assert_eq!(found.map(|f| f.purity), Some(Purity::Pure));
    Ok(())
}

#[test]
fn an_imported_pure_function_is_called_with_data_pins_only() -> Outcome {
    let mut source = Fixture::new()?;
    let class = source.declare(&Refactor::CreateClass)?;
    let function = source.declare(&Refactor::CreateFunction)?;
    source.plan_commit(&Refactor::SetOwner {
        id: function,
        owner: Some(class),
    })?;
    source.plan_commit(&Refactor::SetPurity {
        id: function,
        purity: Purity::Pure,
    })?;
    let session = Session::new(256, 256).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let authoring = Authoring::new(DocumentId::new(99), graphs);
    let mut user = Fixture {
        authoring: authoring.map_err(|error| error.message())?,
        main: GraphId::new(0),
    };
    let import = user.declare(&Refactor::Import {
        document: DocumentId::new(7),
        symbol: class,
        name: "Maths".into(),
    })?;
    let other = &source.authoring;
    let interface = user
        .authoring
        .interface_of(import, |id| (id == other.id()).then_some(other));
    let interface = interface.ok_or("the import did not resolve")?;
    user.plan_commit(&Refactor::UpdateImport {
        id: import,
        interface,
    })?;
    let symbols = user.authoring.symbols();
    let taken = symbols.import(import).ok_or("no import")?;
    let member = taken.members.first().ok_or("nothing was taken")?.id;
    let call = user.place(Kind::Call(member))?;
    // No execution pins. The one input names the instance the method runs on.
    assert_eq!((user.inputs(call), user.outputs(call)), (1, 0));
    let reopened = user.reopened()?;
    assert_eq!(reopened.symbols, *user.authoring.symbols());
    Ok(())
}
