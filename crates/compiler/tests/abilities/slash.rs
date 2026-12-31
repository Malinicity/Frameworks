//! An ability written as a graph, with the rules it uses: it pays, hurts its
//! owner, hurts it again twice, waits to be struck and ends.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::tables::{add, seconds, text};
use visual::authoring::{Authoring, Refactor};
use visual::document::GraphId;
use visual::graph::{
    AbilityEvent, AbilityNode, DataType, Element, Kind, Literal, NodeId, Pin, Relation, Service,
    SymbolId, ValueType,
};
use visual::semantic::{Held, Row, Table};

/// The owner `Tap` expects, and the line it says when its row is read.
pub const KIN: &str = "Brute";
pub const ROWED: &str = "tap read its row";

pub type Value = (NodeId, Pin);

/// The lines the graph of the ability prints in a whole run.
pub const STRUCK: &str = "slash struck";
pub const BLOW: &str = "slash blow";
pub const COUNTED: &str = "slash counted two blows";
pub const ENDED: &str = "slash ended";
pub const CANCELLED: &str = "slash cancelled";
pub const GRANTED: &str = "guard granted";
pub const PRESSED: &str = "guard pressed";
pub const BRACED: &str = "guard braced";
pub const UNBRACED: &str = "guard unbraced";
pub const READ: &str = "guard read the change";
pub const LEVELLED: &str = "guard kept its level";
pub const REMOVED: &str = "guard removed";
pub const TAPPED: &str = "tap";

pub struct Body<'f> {
    pub fixture: &'f mut Fixture,
    pub graph: GraphId,
}

impl Body<'_> {
    pub fn node(&mut self, node: AbilityNode) -> Made<NodeId> {
        let kind = Kind::Service(Service::Ability(node), None);
        self.fixture.place_in(self.graph, kind)
    }

    pub fn wire(&mut self, from: Value, to: Value) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    pub fn literal(&mut self, value: Literal) -> Made<Value> {
        Ok((self.fixture.literal_in(self.graph, value)?, Pin::Value))
    }

    /// A node of an ability with a constant at each of its first data inputs.
    pub fn with(&mut self, node: AbilityNode, values: &[Literal]) -> Made<NodeId> {
        let node = self.node(node)?;
        for (slot, value) in (0..).zip(values) {
            let value = self.literal(value.clone())?;
            self.wire(value, (node, Pin::Slot(slot)))?;
        }
        Ok(node)
    }

    pub fn says(&mut self, from: Value, words: &str) -> Made<Value> {
        let words = self.literal(text(words))?;
        let print = self.fixture.place_in(self.graph, Kind::Print)?;
        self.wire(words, (print, Pin::Message))?;
        self.wire(from, (print, Pin::Enter))?;
        Ok((print, Pin::Next))
    }

    /// The data pins of `node`: those it gives, or takes.
    fn data(&self, node: NodeId, gives: bool) -> Made<Vec<Value>> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let pins = if gives { held.outputs() } else { held.inputs() };
        let data = pins
            .iter()
            .filter(|spec| matches!(spec.ty, ValueType::Data(_)));
        Ok(data.map(|spec| (node, spec.pin)).collect())
    }

    fn operator(&mut self, kind: Kind, a: Value, b: Value) -> Made<Value> {
        let node = self.fixture.place_in(self.graph, kind)?;
        for (from, to) in [a, b].into_iter().zip(self.data(node, false)?) {
            self.wire(from, to)?;
        }
        Ok(*self.data(node, true)?.first().ok_or("no answer")?)
    }

    fn hurt(&mut self, from: Value) -> Made<Value> {
        let hurt = [text("Hurt"), Literal::Boolean(false)];
        let apply = self.with(AbilityNode::Apply, &hurt)?;
        self.wire(from, (apply, Pin::Enter))?;
        Ok((apply, Pin::Next))
    }

    /// Count one blow in the variable of the class.
    fn count(&mut self, from: Value, blows: SymbolId) -> Made<Value> {
        let get = self.fixture.place_in(self.graph, Kind::Get(blows))?;
        let held = *self.data(get, true)?.first().ok_or("no value")?;
        let one = self.literal(Literal::Integer(1))?;
        let sum = self.operator(Kind::AddInteger, held, one)?;
        let set = self.fixture.place_in(self.graph, Kind::Set(blows))?;
        let into = *self.data(set, false)?.first().ok_or("no input")?;
        self.wire(sum, into)?;
        self.wire(from, (set, Pin::Enter))?;
        Ok((set, Pin::Next))
    }

    fn branch(&mut self, from: Value, condition: Value) -> Made<NodeId> {
        let branch = self.fixture.place_in(self.graph, Kind::Branch)?;
        self.wire(condition, (branch, Pin::Condition))?;
        self.wire(from, (branch, Pin::Enter))?;
        Ok(branch)
    }

    /// A node that waits or acts, entered from `from`, and where it goes on.
    fn after(&mut self, from: Value, node: NodeId) -> Made<Value> {
        self.wire(from, (node, Pin::Enter))?;
        let out = match self.is_wait(node)? {
            true => Pin::Completed,
            false => Pin::Next,
        };
        Ok((node, out))
    }

    fn is_wait(&self, node: NodeId) -> Made<bool> {
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let mut outputs = held.outputs().iter();
        Ok(outputs.any(|spec| spec.pin == Pin::Completed))
    }

    fn step(&mut self, from: Value, node: AbilityNode, values: &[Literal]) -> Made<Value> {
        let node = self.with(node, values)?;
        self.after(from, node)
    }

    fn equal(&mut self, a: Value, b: Value) -> Made<Value> {
        let equal = Kind::Relate(Relation::Equal, DataType::Float);
        self.operator(equal, a, b)
    }

    fn guard(&mut self, seen: SymbolId) -> Outcome {
        let no = || Literal::Boolean(false);
        for (event, words) in [
            (AbilityEvent::Granted, GRANTED),
            (AbilityEvent::Removed, REMOVED),
            (AbilityEvent::InputPressed, PRESSED),
        ] {
            let node = self.node(AbilityNode::On(event))?;
            self.says((node, Pin::Next), words)?;
        }
        let activated = self.node(AbilityNode::On(AbilityEvent::Activated))?;
        let level = (activated, Pin::Slot(0));
        let delay = self.fixture.place_in(self.graph, Kind::Delay)?;
        let duration = self.literal(seconds(0.2))?;
        self.wire(duration, (delay, Pin::Seconds))?;
        self.wire((activated, Pin::Next), (delay, Pin::Enter))?;
        let braced = [text("State.Braced"), no()];
        let has = self.with(AbilityNode::HasTag, &braced)?;
        let until = self.node(AbilityNode::Condition)?;
        self.wire((has, Pin::Slot(0)), (until, Pin::Slot(0)))?;
        let at = self.after((delay, Pin::Completed), until)?;
        let at = self.says(at, BRACED)?;
        let at = self.step(at, AbilityNode::TagRemoved, &[text("State.Braced")])?;
        let at = self.says(at, UNBRACED)?;
        let confirm = self.node(AbilityNode::WaitConfirm)?;
        let at = self.after(at, confirm)?;
        let answered = self.branch(at, (confirm, Pin::Slot(0)))?;
        self.confirmed((answered, Pin::True), seen, level)?;
        self.declined((answered, Pin::False))
    }

    fn confirmed(&mut self, from: Value, seen: SymbolId, level: Value) -> Outcome {
        let no = || Literal::Boolean(false);
        let cue = [text("Cue.Guard"), no()];
        let at = self.step(from, AbilityNode::Cue, &cue)?;
        let strike = [text("Event.Strike"), seconds(3.0), no()];
        let at = self.step(at, AbilityNode::Send, &strike)?;
        let changed = self.with(AbilityNode::AttributeChanged, &[text("Health")])?;
        let at = self.after(at, changed)?;
        let set = self.fixture.place_in(self.graph, Kind::Set(seen))?;
        let into = *self.data(set, false)?.first().ok_or("no input")?;
        self.wire((changed, Pin::Slot(0)), into)?;
        self.wire(at, (set, Pin::Enter))?;
        let low = [text("Health"), no(), seconds(1000.0)];
        let at = self.step((set, Pin::Next), AbilityNode::Threshold, &low)?;
        let get = self.fixture.place_in(self.graph, Kind::Get(seen))?;
        let held = *self.data(get, true)?.first().ok_or("no value")?;
        let health = self.with(AbilityNode::Attribute, &[text("Health"), no()])?;
        let same = self.equal(held, (health, Pin::Slot(0)))?;
        let checked = self.branch(at, same)?;
        let at = self.says((checked, Pin::True), READ)?;
        let one = self.literal(seconds(1.0))?;
        let kept = self.equal(level, one)?;
        let checked = self.branch(at, kept)?;
        let at = self.says((checked, Pin::True), LEVELLED)?;
        self.step(at, AbilityNode::End, &[no()])?;
        Ok(())
    }

    fn declined(&mut self, from: Value) -> Outcome {
        let any = [text("")];
        let at = self.step(from, AbilityNode::TagAdded, &[text("State.Braced")])?;
        let at = self.step(at, AbilityNode::EffectApplied, &any)?;
        let at = self.step(at, AbilityNode::EffectRemoved, &any)?;
        let press = self.node(AbilityNode::WaitPress)?;
        let at = self.after(at, press)?;
        let release = self.node(AbilityNode::WaitRelease)?;
        let at = self.after(at, release)?;
        let level = self.node(AbilityNode::Level)?;
        let one = self.literal(seconds(1.0))?;
        let same = self.equal((level, Pin::Slot(0)), one)?;
        let checked = self.branch(at, same)?;
        self.step(
            (checked, Pin::True),
            AbilityNode::End,
            &[Literal::Boolean(true)],
        )?;
        Ok(())
    }

    fn slash(&mut self, blows: SymbolId) -> Outcome {
        let activated = self.node(AbilityNode::On(AbilityEvent::Activated))?;
        let commit = self.node(AbilityNode::Commit)?;
        self.wire((activated, Pin::Next), (commit, Pin::Enter))?;
        self.says((commit, Pin::False), "slash refused")?;
        let hurt = self.hurt((commit, Pin::Next))?;
        let struck = self.says(hurt, STRUCK)?;
        let twice = [seconds(0.2), Literal::Integer(2)];
        let repeat = self.with(AbilityNode::Repeat, &twice)?;
        self.wire(struck, (repeat, Pin::Enter))?;
        let again = self.hurt((repeat, Pin::Body))?;
        let counted = self.count(again, blows)?;
        self.says(counted, BLOW)?;
        let strike = [text("Event.Strike"), Literal::Boolean(false)];
        let event = self.with(AbilityNode::WaitEvent, &strike)?;
        self.wire((repeat, Pin::Completed), (event, Pin::Enter))?;
        let answer = self.hurt((event, Pin::Completed))?;
        let get = self.fixture.place_in(self.graph, Kind::Get(blows))?;
        let held = *self.data(get, true)?.first().ok_or("no value")?;
        let two = self.literal(Literal::Integer(2))?;
        let equal = Kind::Relate(Relation::Equal, DataType::Integer);
        let both = self.operator(equal, held, two)?;
        let checked = self.branch(answer, both)?;
        let counted = self.says((checked, Pin::True), COUNTED)?;
        let end = self.with(AbilityNode::End, &[Literal::Boolean(false)])?;
        self.wire(counted, (end, Pin::Enter))?;
        let ended = self.node(AbilityNode::On(AbilityEvent::Ended))?;
        let how = self.branch((ended, Pin::Next), (ended, Pin::Slot(0)))?;
        self.says((how, Pin::True), CANCELLED)?;
        self.says((how, Pin::False), ENDED)?;
        Ok(())
    }
}

/// The ability `Guard`: every other node an ability has. What runs waits for the
/// component to be braced and unbraced, to be confirmed and for health to
/// change; what an answer of no would reach is only built.
pub fn guard(fixture: &mut Fixture) -> Outcome {
    let (class, body) = class(fixture, "Guard")?;
    let (stance, cases) = fixture.enumeration("Posture", &["Open", "Closed"])?;
    let first = Literal::Case {
        of: stance,
        case: *cases.first().ok_or("no case")?,
    };
    fixture.member(class, "stance", DataType::Enum(stance), first)?;
    let marks = DataType::List(Element::Integer);
    fixture.member(class, "marks", marks, Literal::default_of(marks))?;
    let zero = seconds(0.0);
    let seen = fixture.member(class, "seen", DataType::Float, zero)?;
    let mut held = Body {
        fixture,
        graph: body.graph,
    };
    held.guard(seen)
}

/// The ability `Tap`, which waits for nothing and so ends as it returns. It
/// reads a cell of the row of a game table that its owner names.
pub fn tap(fixture: &mut Fixture) -> Outcome {
    let (_, body) = class(fixture, "Tap")?;
    let (of, table, wait) = kin(fixture)?;
    let mut held = Body {
        fixture,
        graph: body.graph,
    };
    let activated = held.node(AbilityNode::On(AbilityEvent::Activated))?;
    let after = held.says((activated, Pin::Next), TAPPED)?;
    let owner = held.node(AbilityNode::OwnerRow)?;
    let row = held.fixture.place_in(held.graph, Kind::Row(table))?;
    held.wire((owner, Pin::Slot(0)), (row, Pin::Value))?;
    let split = held.fixture.place_in(held.graph, Kind::Break(of))?;
    held.wire((row, Pin::Result), (split, Pin::Value))?;
    let wanted = held.literal(seconds(0.75))?;
    let kind = Kind::Relate(Relation::Equal, DataType::Float);
    let same = held.operator(kind, (split, Pin::Port(wait)), wanted)?;
    let branch = held.fixture.place_in(held.graph, Kind::Branch)?;
    held.wire(same, (branch, Pin::Condition))?;
    held.wire(after, (branch, Pin::Enter))?;
    held.says((branch, Pin::True), ROWED)?;
    Ok(())
}

/// A table of the game with a row for the kind of an owner: its structure, the
/// table and the field.
fn kin(fixture: &mut Fixture) -> Made<(SymbolId, SymbolId, SymbolId)> {
    let of = fixture.declare(&Refactor::CreateStructure)?;
    let fields = vec![port("Wait", seconds(0.0))];
    fixture.commit(&Refactor::SetFields { id: of, fields })?;
    let table = fixture.declare(&Refactor::CreateTable(of))?;
    let structure = fixture.authoring.symbols().structure(of);
    let field = structure.and_then(|held| held.fields.first());
    let field = field.ok_or("no field")?.id;
    let row = Row {
        name: KIN.into(),
        value: Literal::Record {
            of,
            fields: vec![(field, seconds(0.75))].into(),
        },
    };
    let what = Box::new(Held::Table(Table {
        of,
        rows: vec![row],
        source: Default::default(),
    }));
    fixture.commit(&Refactor::SetContent { id: table, what })?;
    Ok((of, table, field))
}

/// A class that is a graph of an ability, and the graph its nodes are placed in.
pub fn class(fixture: &mut Fixture, name: &str) -> Made<(SymbolId, Function)> {
    let class = fixture.class(name)?;
    fixture.commit(&Refactor::SetAbility {
        class,
        ability: true,
    })?;
    let held = [name, "_body"].concat();
    let body = fixture.method(class, &held, Vec::new(), Vec::new())?;
    Ok((class, body))
}

/// The ability `Slash`.
pub fn slash(fixture: &mut Fixture) -> Outcome {
    let (class, body) = class(fixture, "Slash")?;
    let blows = fixture.member(class, "blows", DataType::Integer, Literal::Integer(0))?;
    let mut held = Body {
        fixture,
        graph: body.graph,
    };
    held.slash(blows)
}

/// The document of `authoring` with the rules of the game, whose ability
/// `Slash` runs the graph of the class `graph` and which has one more ability
/// for each of `others`, running the graph of that name.
pub fn tables(authoring: &Authoring, graph: &str, others: &[&str]) -> Made<Authoring> {
    tables_with(authoring, graph, others, &[])
}

/// The same, with `extra` fields in the row of `Slash`.
pub fn tables_with(
    authoring: &Authoring,
    graph: &str,
    others: &[&str],
    extra: &[(&str, Literal)],
) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let whole = Literal::Integer;
    add(
        symbols,
        90_000,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &[
            ("Health", vec![("Base", seconds(100.0))]),
            ("Mana", vec![("Base", seconds(50.0))]),
        ],
    );
    add(
        symbols,
        90_100,
        "Tag",
        &[("Note", text(""))],
        &[
            "Event.Strike",
            "Cooldown.Slash",
            "State.Braced",
            "Cue.Guard",
        ]
        .map(|tag| (tag, vec![])),
    );
    add(
        symbols,
        90_200,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[("Hurt", vec![])],
    );
    add(
        symbols,
        90_300,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", whole(0)),
            ("Amount", seconds(0.0)),
        ],
        &[(
            "a",
            vec![
                ("Effect", text("Hurt")),
                ("Attribute", text("Health")),
                ("Amount", seconds(-10.0)),
            ],
        )],
    );
    let mut rows = vec![(
        "Slash",
        vec![
            ("Graph", text(graph)),
            ("Cost", text("Mana")),
            ("CostAmount", seconds(10.0)),
            ("Cooldown", seconds(2.0)),
            ("CooldownTag", text("Cooldown.Slash")),
        ],
    )];
    for (_, fields) in &mut rows {
        fields.extend(extra.iter().cloned());
    }
    let others = others
        .iter()
        .map(|name| (*name, vec![("Graph", text(name))]));
    rows.extend(others);
    add(
        symbols,
        90_400,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", whole(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
            ("Graph", text("")),
            ("Triggers", text("")),
            ("Activation", whole(0)),
            ("NetExecution", whole(0)),
        ],
        &rows,
    );
    // A table is named apart from the structure of its rows, as the editor names them.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}
