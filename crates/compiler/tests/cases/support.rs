//! One document, and the short operations tests build programs with.

use std::error::Error;
use visual::authoring::{Authoring, CaseDraft, Outcome as Created, PortDraft, Refactor};
use visual::document::{DocumentId, GraphId};
use visual::graph::{
    DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Pin, Position, Session, SymbolId,
};

pub type Made<T> = Result<T, Box<dyn Error>>;
pub type Outcome = Made<()>;

pub struct Fixture {
    pub authoring: Authoring,
    next: i32,
}

pub struct Function {
    pub id: SymbolId,
    pub graph: GraphId,
    pub entry: NodeId,
    pub ret: Option<NodeId>,
}

pub fn port(name: &str, default: Literal) -> PortDraft {
    PortDraft {
        id: None,
        name: name.into(),
        default,
    }
}

impl Fixture {
    pub fn new(document: u128) -> Made<Self> {
        let session = Session::new(256, 256).map_err(GraphError::message)?;
        let graphs = [(Box::from("Main"), session)];
        let authoring = Authoring::new(DocumentId::new(document), graphs);
        Ok(Self {
            authoring: authoring.map_err(|error| error.message())?,
            next: 0,
        })
    }

    pub fn commit(&mut self, refactor: &Refactor) -> Made<Created> {
        let plan = self.authoring.plan(refactor);
        let plan = plan.map_err(|error| error.message())?;
        let outcome = self.authoring.commit(plan);
        Ok(outcome.map_err(|error| error.message())?)
    }

    pub fn place_in(&mut self, graph: GraphId, kind: Kind) -> Made<NodeId> {
        self.next += 300;
        let at = Position::new(self.next, 0);
        let placed = self
            .authoring
            .place(graph, kind, at)
            .map_err(GraphError::message)?;
        placed.ok_or_else(|| "nothing was placed".into())
    }

    pub fn connect_in(
        &mut self,
        graph: GraphId,
        from: (NodeId, Pin),
        to: (NodeId, Pin),
    ) -> Outcome {
        let link = Edit::Connect(
            Endpoint {
                node: from.0,
                pin: from.1,
            },
            Endpoint {
                node: to.0,
                pin: to.1,
            },
        );
        let session = self.authoring.session(graph).ok_or("missing graph")?;
        let revision = session.revision();
        let applied = self.authoring.edit(graph).apply(revision, link);
        applied.map_err(GraphError::message)?;
        Ok(())
    }

    /// A function with the given parameters and results, with its entry and,
    /// when it has results, its return placed.
    pub fn function(
        &mut self,
        name: &str,
        inputs: Vec<PortDraft>,
        outputs: Vec<PortDraft>,
    ) -> Made<Function> {
        let outcome = self.commit(&Refactor::CreateFunction)?;
        let id = outcome.symbol.ok_or("no function")?;
        let graph = outcome.graph.ok_or("no graph")?;
        self.authoring
            .rename_graph(graph, name)
            .map_err(|error| error.message())?;
        if !inputs.is_empty() || !outputs.is_empty() {
            self.commit(&Refactor::SetSignature {
                id,
                inputs,
                outputs,
            })?;
        }
        let session = self.authoring.session(graph).ok_or("no body")?;
        let nodes = session.graph().nodes();
        let entry = nodes
            .filter(|node| node.kind() == Kind::Entry(id))
            .map(|node| node.id())
            .next();
        let entry = entry.ok_or("no entry")?;
        Ok(Function {
            id,
            graph,
            entry,
            ret: None,
        })
    }

    pub fn returns(&mut self, function: &mut Function) -> Made<NodeId> {
        let node = self.place_in(function.graph, Kind::Return(function.id))?;
        function.ret = Some(node);
        Ok(node)
    }

    pub fn port_of(&self, function: SymbolId, input: bool, index: usize) -> Made<Pin> {
        let declared = self
            .authoring
            .symbols()
            .function(function)
            .ok_or("no function")?;
        let ports = if input {
            &declared.inputs
        } else {
            &declared.outputs
        };
        Ok(Pin::Port(ports.get(index).ok_or("no port")?.id))
    }
}

impl Fixture {
    pub fn declare(&mut self, refactor: &Refactor) -> Made<SymbolId> {
        let outcome = self.commit(refactor)?;
        outcome.symbol.ok_or_else(|| "nothing was declared".into())
    }

    /// A local variable of `function`.
    pub fn variable(&mut self, function: SymbolId, name: &str, ty: DataType) -> Made<SymbolId> {
        let scope = visual::semantic::Scope::Local(function);
        let id = self.declare(&Refactor::CreateVariable { scope, ty })?;
        self.commit(&Refactor::RenameVariable {
            id,
            name: name.into(),
        })?;
        Ok(id)
    }

    /// An enumeration and the identities of its cases, in order.
    pub fn enumeration(&mut self, name: &str, cases: &[&str]) -> Made<(SymbolId, Vec<SymbolId>)> {
        let id = self.declare(&Refactor::CreateEnumeration)?;
        self.commit(&Refactor::Rename {
            id,
            name: name.into(),
        })?;
        let drafts = cases.iter().map(|case| CaseDraft {
            id: None,
            name: (*case).into(),
        });
        self.commit(&Refactor::SetCases {
            id,
            cases: drafts.collect(),
        })?;
        let declared = self
            .authoring
            .symbols()
            .enumeration(id)
            .ok_or("no enumeration")?;
        Ok((id, declared.cases.iter().map(|case| case.id).collect()))
    }

    pub fn literal_in(&mut self, graph: GraphId, value: Literal) -> Made<NodeId> {
        let node = self.place_in(graph, Kind::Literal(value.data_type()))?;
        if value == Literal::default_of(value.data_type()) {
            return Ok(node);
        }
        let session = self.authoring.session(graph).ok_or("missing graph")?;
        let revision = session.revision();
        let edit = Edit::Literal(node, value);
        self.authoring
            .edit(graph)
            .apply(revision, edit)
            .map_err(GraphError::message)?;
        Ok(node)
    }
}

impl Fixture {
    pub fn class(&mut self, name: &str) -> Made<SymbolId> {
        let id = self.declare(&Refactor::CreateClass)?;
        self.commit(&Refactor::Rename {
            id,
            name: name.into(),
        })?;
        Ok(id)
    }

    pub fn member(
        &mut self,
        class: SymbolId,
        name: &str,
        ty: DataType,
        value: Literal,
    ) -> Made<SymbolId> {
        let scope = visual::semantic::Scope::Class(class);
        let id = self.declare(&Refactor::CreateVariable { scope, ty })?;
        self.commit(&Refactor::RenameVariable {
            id,
            name: name.into(),
        })?;
        let symbols = self.authoring.symbols();
        if symbols
            .variable(id)
            .is_none_or(|held| held.default != value)
        {
            self.commit(&Refactor::SetDefault { id, value })?;
        }
        Ok(id)
    }

    pub fn signal(
        &mut self,
        class: SymbolId,
        name: &str,
        parameters: Vec<PortDraft>,
    ) -> Made<SymbolId> {
        let id = self.declare(&Refactor::CreateSignal { owner: Some(class) })?;
        self.commit(&Refactor::Rename {
            id,
            name: name.into(),
        })?;
        if !parameters.is_empty() {
            self.commit(&Refactor::SetParameters { id, parameters })?;
        }
        Ok(id)
    }

    /// A function that belongs to `class`: it runs as an instance of it.
    pub fn method(
        &mut self,
        class: SymbolId,
        name: &str,
        inputs: Vec<PortDraft>,
        outputs: Vec<PortDraft>,
    ) -> Made<Function> {
        let function = self.function(name, inputs, outputs)?;
        self.commit(&Refactor::SetOwner {
            id: function.id,
            owner: Some(class),
        })?;
        Ok(function)
    }

    pub fn port_of_signal(&self, signal: SymbolId, index: usize) -> Made<Pin> {
        let declared = self.authoring.symbols().signal(signal).ok_or("no signal")?;
        Ok(Pin::Port(
            declared.parameters.get(index).ok_or("no parameter")?.id,
        ))
    }
}
