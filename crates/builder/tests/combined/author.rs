//! The document of the combined game: the rules and the dialogue of the sample,
//! three state trees, two queries and one class drawn as a graph.

use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Authoring, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::{DocumentData, GraphId};
use visual::graph::{Builtin, DataType, Kind, Literal, NodeId, Parts, Pin, Service, SymbolId};
use visual::semantic::{
    Content, Held, Measure, Query, QueryField, QueryGenerator, QueryPick, QueryTest, RulePriority,
    Shape, StateTree, TestPart, TreeRule, TreeState, TreeTask, TreeWhen,
};

const SAMPLE: &str = include_str!("../../../../examples/action_sample/smith.fwdoc");
const ASC: &str = "AbilitySystemComponent";

fn state(name: &str, parent: Option<u16>) -> TreeState {
    TreeState {
        name: name.into(),
        parent,
        ..TreeState::default()
    }
}

fn on(event: &str, to: u16) -> TreeRule {
    TreeRule {
        id: 0,
        when: TreeWhen::Event(event.into()),
        to,
        priority: RulePriority::Normal,
        reselect: false,
    }
}

/// Greets through the dialogue until it is alarmed, and again once it is calm.
fn watch(dialogue: SymbolId) -> Made<StateTree> {
    let mut tree = StateTree {
        states: vec![
            state("Watch", None),
            state("Greet", Some(0)),
            state("Alert", Some(0)),
        ],
        ..StateTree::default()
    };
    let greet = tree.states.get_mut(1).ok_or("no greeting")?;
    greet.tasks.push(TreeTask::Talk(Some(dialogue)));
    greet.rules.push(on("Alarm", 2));
    let alert = tree.states.get_mut(2).ok_or("no alert")?;
    alert.tags.push("State.Alert".into());
    alert.rules.push(on("Calm", 1));
    Ok(tree)
}

fn looks(name: &str, query: SymbolId) -> Made<StateTree> {
    let mut tree = StateTree {
        states: vec![state(name, None)],
        ..StateTree::default()
    };
    let root = tree.states.first_mut().ok_or("no root")?;
    root.tasks.push(TreeTask::Query(Some(query), None));
    Ok(tree)
}

fn asked(mut query: Query, words: &[&str], edits: &[(QueryField, &str)]) -> Made<Query> {
    for word in words {
        let what = Measure::of(word).map_err(|_| "no such measure")?;
        query.tests.push(QueryTest::new(what));
    }
    for (field, text) in edits {
        query
            .set(*field, text)
            .map_err(|_| "a query refused a value")?;
    }
    Ok(query)
}

/// Three places round a foe in a world of volumes.
fn flank() -> Made<Query> {
    let query = Query {
        bound: Vec::new(),
        targets: "foes".into(),
        mask: 2,
        generator: QueryGenerator::of("cone").map_err(|_| "no cone")?,
        tests: Vec::new(),
        pick: QueryPick::Top(3),
        ..Query::default()
    };
    let words = ["distance", "path", "visible", "free", "project", "height"];
    asked(
        query,
        &words,
        &[
            (QueryField::Test(0, TestPart::Curve), "inverse"),
            (QueryField::Test(1, TestPart::Weight), "0.5"),
            (QueryField::Test(2, TestPart::Low), "0.5"),
            (QueryField::Test(2, TestPart::High), "1.5"),
            (QueryField::Test(5, TestPart::From), "asker"),
            (QueryField::Test(5, TestPart::Weight), "0"),
            (QueryField::Test(5, TestPart::Low), "-1"),
            (QueryField::Test(5, TestPart::High), "2"),
        ],
    )
}

/// The best place round a foe in a flat world.
fn surround() -> Made<Query> {
    let query = Query {
        bound: Vec::new(),
        volume: false,
        targets: "flat_foes".into(),
        mask: 2,
        generator: QueryGenerator::of("around").map_err(|_| "no ring")?,
        tests: Vec::new(),
        pick: QueryPick::Best,
        issued: 0,
    };
    asked(
        query,
        &["distance", "visible", "free", "path", "project"],
        &[
            (QueryField::Number(0), "100"),
            (QueryField::Test(0, TestPart::From), "asker"),
            (QueryField::Test(0, TestPart::Curve), "inverse"),
            (QueryField::Test(0, TestPart::High), "1000"),
            (QueryField::Test(1, TestPart::From), "asker"),
            (QueryField::Test(2, TestPart::Low), "16"),
            (QueryField::Test(3, TestPart::High), "1000"),
            (QueryField::Test(3, TestPart::Weight), "0"),
        ],
    )
}

fn held(data: &mut DocumentData, name: &str, what: Held) -> SymbolId {
    let id = SymbolId::new(data.next_symbol);
    data.next_symbol += 1;
    data.symbols.contents.push(Content {
        id,
        name: name.into(),
        what,
    });
    id
}

fn tree(data: &mut DocumentData, name: &str, mut tree: StateTree) -> Outcome {
    if !tree.number() {
        return Err("a tree could not be numbered".into());
    }
    held(data, name, Held::StateTree(tree));
    Ok(())
}

/// The sample's document with the trees and queries of this game.
fn document() -> Made<Authoring> {
    let mut data = visual::document::decode(SAMPLE).map_err(|_| "the sample does not decode")?;
    let dialogue = data
        .symbols
        .contents
        .iter()
        .find(|content| matches!(content.what, Held::Dialogue(_)) && *content.name == *"Smith")
        .map(|content| content.id)
        .ok_or("the sample has no dialogue of the smith")?;
    let flank = held(&mut data, "Flank", Held::Query(flank()?));
    let surround = held(&mut data, "Surround", Held::Query(surround()?));
    tree(&mut data, "Watch", watch(dialogue)?)?;
    tree(&mut data, "Scout", looks("Scout", flank)?)?;
    tree(&mut data, "Stalk", looks("Stalk", surround)?)?;
    Ok(Authoring::restore(&data).map_err(|_| "the document does not restore")?)
}

struct Drawing<'c> {
    fixture: Fixture,
    catalog: &'c Catalog,
    graph: GraphId,
    last: (NodeId, Pin),
    /// Where a node that is not there leads.
    missing: NodeId,
}

impl Drawing<'_> {
    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    fn then(&mut self, node: NodeId) -> Outcome {
        self.fixture
            .connect_in(self.graph, self.last, (node, Pin::Enter))?;
        self.last = (node, Pin::Next);
        Ok(())
    }

    /// The first data pin `node` takes or gives, past the object it works on.
    fn data(&self, node: NodeId, gives: bool) -> Made<(NodeId, Pin)> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let found = pins.iter().find(|spec| {
            matches!(spec.ty, visual::graph::ValueType::Data(_)) && spec.pin != Pin::Target
        });
        Ok((node, found.ok_or("no value")?.pin))
    }

    /// The node of `class` at the path that `from` gives.
    fn find(&mut self, class: &str, from: (NodeId, Pin)) -> Made<(NodeId, Pin)> {
        let of = self.class(class)?;
        let kind = Kind::Service(Service::Find, Some(of));
        let find = self.fixture.place_in(self.graph, kind)?;
        let path = self.data(find, false)?;
        self.fixture.connect_in(self.graph, from, path)?;
        self.then(find)?;
        self.fixture
            .connect_in(self.graph, (find, Pin::False), (self.missing, Pin::Enter))?;
        self.data(find, true)
    }

    fn name(&mut self, words: &str) -> Made<(NodeId, Pin)> {
        let ty = DataType::Builtin(Builtin::StringName);
        let Literal::Builtin(of, Parts::Text(_)) = Literal::default_of(ty) else {
            return Err("a name is not written as text".into());
        };
        let literal = Literal::Builtin(of, Parts::Text(words.into()));
        Ok((self.fixture.literal_in(self.graph, literal)?, Pin::Value))
    }

    /// Call `name` of `class` on `target` with `args` in their order.
    fn call(
        &mut self,
        (class, name): (&str, &str),
        target: (NodeId, Pin),
        args: &[(NodeId, Pin)],
    ) -> Made<(NodeId, Pin)> {
        let method = |form: &Form| matches!(form, Form::Method { .. });
        let (owner, entry) = self
            .catalog
            .member(class, name, method)
            .ok_or("no method")?;
        let offer = self.catalog.offer(owner, entry).ok_or("not offered")?;
        let id = self.fixture.declare(&Refactor::Take(Box::new(offer)))?;
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(id).ok_or("not kept")?;
        let Shape::Function {
            inputs, outputs, ..
        } = &member.shape
        else {
            return Err("not a function".into());
        };
        let pins: Vec<Pin> = inputs.iter().map(|held| Pin::Port(held.port.id)).collect();
        let output = outputs.first().map(|held| Pin::Port(held.port.id));
        let output = output.ok_or("the method gives nothing")?;
        if pins.len() != args.len() {
            return Err("the method takes another number of values".into());
        }
        let node = self.fixture.place_in(self.graph, Kind::Call(id))?;
        self.fixture
            .connect_in(self.graph, target, (node, Pin::Target))?;
        for (pin, value) in pins.into_iter().zip(args) {
            self.fixture.connect_in(self.graph, *value, (node, pin))?;
        }
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        if held.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
            self.then(node)?;
        }
        Ok((node, output))
    }
}

/// Add `Duel.witness(hand)`, which calls the handwritten `Hand.heard` of the
/// node at `hand` and gives its answer.
fn witness(mut fixture: Fixture, catalog: &Catalog, duel: SymbolId) -> Made<Fixture> {
    let path = Literal::default_of(DataType::Builtin(Builtin::NodePath));
    let takes = vec![port("hand", path)];
    let gives = vec![port("answered", Literal::Boolean(false))];
    let mut body = fixture.method(duel, "witness", takes, gives)?;
    let ret = fixture.returns(&mut body)?;
    let missing = fixture.returns(&mut body)?;
    let hand = (body.entry, fixture.port_of(body.id, true, 0)?);
    let answered = fixture.port_of(body.id, false, 0)?;
    let mut drawing = Drawing {
        fixture,
        catalog,
        graph: body.graph,
        last: (body.entry, Pin::Next),
        missing,
    };
    let no = drawing
        .fixture
        .literal_in(drawing.graph, Literal::Boolean(false))?;
    drawing
        .fixture
        .connect_in(drawing.graph, (no, Pin::Value), (missing, answered))?;
    let hand = drawing.find("Hand", hand)?;
    let heard = drawing.call(("Hand", "heard"), hand, &[])?;
    drawing
        .fixture
        .connect_in(drawing.graph, heard, (ret, answered))?;
    drawing.then(ret)?;
    Ok(drawing.fixture)
}

/// The game's document, with `Duel.strike(hero, foe)`: grant Strike to the
/// hero and ask to use it on the foe; whether the world agreed. A catalog that
/// holds the handwritten `Hand` also gets `Duel.witness`.
pub fn game(catalog: &Catalog) -> Made<Authoring> {
    let mut fixture = Fixture::new(0xc0b1)?;
    fixture.authoring = document()?;
    let duel = fixture.class("Duel")?;
    let path = Literal::default_of(DataType::Builtin(Builtin::NodePath));
    let takes = vec![port("hero", path.clone()), port("foe", path)];
    let gives = vec![port("struck", Literal::Boolean(false))];
    let mut body = fixture.method(duel, "strike", takes, gives)?;
    let ret = fixture.returns(&mut body)?;
    // A node that is not there leads to a second return, which says no.
    let missing = fixture.returns(&mut body)?;
    let hero = (body.entry, fixture.port_of(body.id, true, 0)?);
    let foe = (body.entry, fixture.port_of(body.id, true, 1)?);
    let struck = fixture.port_of(body.id, false, 0)?;
    let mut drawing = Drawing {
        fixture,
        catalog,
        graph: body.graph,
        last: (body.entry, Pin::Next),
        missing,
    };
    let node = drawing.class("Node")?;
    let base = Refactor::Reparent {
        class: duel,
        base: Some(node),
    };
    drawing.fixture.commit(&base)?;
    let no = drawing
        .fixture
        .literal_in(drawing.graph, Literal::Boolean(false))?;
    drawing
        .fixture
        .connect_in(drawing.graph, (no, Pin::Value), (missing, struck))?;
    let hero = drawing.find(ASC, hero)?;
    let foe = drawing.find(ASC, foe)?;
    let ability = drawing.name("Strike")?;
    let grant = drawing.call((ASC, "grant_ability_ref"), hero, &[ability])?;
    let event = drawing.name("Event.Strike")?;
    let decided = drawing.call((ASC, "activate_grant_on"), hero, &[grant, event, foe])?;
    drawing
        .fixture
        .connect_in(drawing.graph, decided, (ret, struck))?;
    drawing.then(ret)?;
    let mut fixture = drawing.fixture;
    if catalog.member("Hand", "heard", |_| true).is_some() {
        fixture = witness(fixture, catalog, duel)?;
    }
    Ok(fixture.authoring)
}
