//! A class that reads single fields and elements out of what its variables
//! hold, for what the compiler writes and for what the engine then does.

use crate::support::{Fixture, Function, Made, Outcome, port};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{
    DataType, Element, Flow, Kind, Literal, NodeId, Operation, Pin, SymbolId, ValueType,
};

type Out = (NodeId, Pin);

const NAMES: DataType = DataType::Map(visual::graph::Key::Text, Element::Text);
const WHOLE: DataType = DataType::Integer;

/// The declarations the graphs below are about.
struct Shelf {
    item: SymbolId,
    name: SymbolId,
    score: SymbolId,
    bag: SymbolId,
    items: SymbolId,
    /// The variable that holds a bag.
    held: SymbolId,
    named: SymbolId,
    /// A key of the map: a text written as a literal would be built each time.
    key: SymbolId,
    seen: SymbolId,
}

/// The data pin of `node` at a place.
fn pin(fixture: &Fixture, body: &Function, node: NodeId, gives: bool, at: usize) -> Made<Out> {
    let session = fixture.authoring.session(body.graph).ok_or("no body")?;
    let found = session.graph().node(node).ok_or("no node")?;
    let pins = if gives {
        found.outputs()
    } else {
        found.inputs()
    };
    let mut data = pins
        .iter()
        .filter(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
    Ok((node, data.nth(at).ok_or("no pin")?.pin))
}

/// A node of `kind` fed by `given` in order, and what it gives first.
fn node(fixture: &mut Fixture, body: &Function, kind: Kind, given: &[Out]) -> Made<Out> {
    let placed = fixture.place_in(body.graph, kind)?;
    for (at, from) in given.iter().enumerate() {
        let to = pin(fixture, body, placed, false, at)?;
        fixture.connect_in(body.graph, *from, to)?;
    }
    pin(fixture, body, placed, true, 0)
}

fn value(fixture: &mut Fixture, body: &Function, held: Literal) -> Made<Out> {
    Ok((fixture.literal_in(body.graph, held)?, Pin::Value))
}

fn get(fixture: &mut Fixture, body: &Function, variable: SymbolId) -> Made<Out> {
    node(fixture, body, Kind::Get(variable), &[])
}

/// The field `field` of a value of the structure `of`.
fn part(
    fixture: &mut Fixture,
    body: &Function,
    (of, field): (SymbolId, SymbolId),
    whole: Out,
) -> Made<Out> {
    let (split, _) = node(fixture, body, Kind::Break(of), &[whole])?;
    Ok((split, Pin::Port(field)))
}

fn collect(
    fixture: &mut Fixture,
    body: &Function,
    (operation, ty): (Operation, DataType),
    given: &[Out],
) -> Made<Out> {
    node(fixture, body, Kind::Collection(operation, ty), given)
}

fn length(fixture: &mut Fixture, body: &Function, text: Out) -> Made<Out> {
    collect(fixture, body, (Operation::Length, DataType::Text), &[text])
}

fn add(fixture: &mut Fixture, body: &Function, left: Out, right: Out) -> Made<Out> {
    node(fixture, body, Kind::AddInteger, &[left, right])
}

impl Shelf {
    fn many(&self) -> DataType {
        DataType::List(Element::Struct(self.item))
    }

    /// The item at `at` of the bag the variable holds.
    fn item_at(&self, fixture: &mut Fixture, body: &Function, at: Out) -> Made<Out> {
        let bag = get(fixture, body, self.held)?;
        let items = part(fixture, body, (self.bag, self.items), bag)?;
        collect(fixture, body, (Operation::Get, self.many()), &[items, at])
    }

    /// A new item.
    fn made(&self, fixture: &mut Fixture, body: &Function, name: &str, score: i64) -> Made<Out> {
        let name = value(fixture, body, Literal::Text(name.into()))?;
        let score = value(fixture, body, Literal::Integer(score))?;
        let (made, _) = node(fixture, body, Kind::Make(self.item), &[])?;
        fixture.connect_in(body.graph, name, (made, Pin::Port(self.name)))?;
        fixture.connect_in(body.graph, score, (made, Pin::Port(self.score)))?;
        Ok((made, Pin::Value))
    }

    /// A new bag of `items`.
    fn packed(&self, fixture: &mut Fixture, body: &Function, items: &[(&str, i64)]) -> Made<Out> {
        let mut list = value(fixture, body, Literal::default_of(self.many()))?;
        for (name, score) in items {
            let item = self.made(fixture, body, name, *score)?;
            list = collect(
                fixture,
                body,
                (Operation::Append, self.many()),
                &[list, item],
            )?;
        }
        node(fixture, body, Kind::Make(self.bag), &[list])
    }
}

fn structure(fixture: &mut Fixture, name: &str, fields: &[(&str, DataType)]) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateStructure)?;
    let name = name.into();
    fixture.commit(&Refactor::Rename { id, name })?;
    let fields = fields
        .iter()
        .map(|(name, ty)| port(name, Literal::default_of(*ty)))
        .collect();
    fixture.commit(&Refactor::SetFields { id, fields })?;
    Ok(id)
}

fn field(fixture: &Fixture, of: SymbolId, at: usize) -> Made<SymbolId> {
    let declared = fixture.authoring.symbols().structure(of);
    let found = declared.and_then(|declared| declared.fields.get(at));
    Ok(found.ok_or("no field")?.id)
}

/// A structure of many fields, as a saved game is, read several times in one
/// function: what a copy takes on the stack is what its fields take, not what as
/// many separate variables would.
#[test]
fn a_function_that_holds_several_large_structures_is_compiled() -> Outcome {
    let mut fixture = Fixture::new(11)?;
    let names: Vec<String> = (0..40).map(|at| ["f", &at.to_string()].concat()).collect();
    let fields: Vec<(&str, DataType)> = names
        .iter()
        .map(|name| (name.as_str(), DataType::Text))
        .collect();
    let save = structure(&mut fixture, "Save", &fields)?;
    let class = fixture.class("Keeper")?;
    let kept = DataType::Struct(save);
    let held = fixture.member(class, "held", kept, Literal::default_of(kept))?;
    let outputs = vec![port("r", Literal::Integer(0))];
    let mut body = fixture.method(class, "keep", vec![], outputs)?;
    let many = DataType::List(Element::Struct(save));
    let mut list = value(&mut fixture, &body, Literal::default_of(many))?;
    for _ in 0..14 {
        let copy = get(&mut fixture, &body, held)?;
        let append = (Operation::Append, many);
        list = collect(&mut fixture, &body, append, &[list, copy])?;
    }
    let length = collect(&mut fixture, &body, (Operation::Length, many), &[list])?;
    let ret = fixture.returns(&mut body)?;
    let out = fixture.port_of(body.id, false, 0)?;
    fixture.connect_in(body.graph, length, (ret, out))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (ret, Pin::Enter))?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    compile(&input).map_err(|refused| refused.to_string())?;
    Ok(())
}

fn declared(fixture: &mut Fixture, class: SymbolId) -> Made<Shelf> {
    let item = structure(
        fixture,
        "Item",
        &[("name", DataType::Text), ("score", WHOLE)],
    )?;
    let many = DataType::List(Element::Struct(item));
    let bag = structure(fixture, "Pack", &[("items", many)])?;
    let holds = DataType::Struct(bag);
    let held = fixture.member(class, "bag", holds, Literal::default_of(holds))?;
    let named = fixture.member(class, "named", NAMES, Literal::default_of(NAMES))?;
    let seen = fixture.member(class, "seen", WHOLE, Literal::Integer(0))?;
    let key = fixture.member(class, "key", DataType::Text, Literal::Text("a".into()))?;
    Ok(Shelf {
        item,
        name: field(fixture, item, 0)?,
        score: field(fixture, item, 1)?,
        bag,
        items: field(fixture, bag, 0)?,
        held,
        named,
        key,
        seen,
    })
}

/// A method that gives one whole number, and its return node.
fn gives(
    fixture: &mut Fixture,
    class: SymbolId,
    name: &str,
    inputs: &[&str],
) -> Made<(Function, NodeId, Pin)> {
    let inputs = inputs.iter().map(|name| port(name, Literal::Integer(0)));
    let out = vec![port("out", Literal::Integer(0))];
    let mut body = fixture.method(class, name, inputs.collect(), out)?;
    let ret = fixture.returns(&mut body)?;
    let out = fixture.port_of(body.id, false, 0)?;
    Ok((body, ret, out))
}

/// Put `nodes` one after another between the two ends.
fn steps(fixture: &mut Fixture, body: &Function, from: Out, nodes: &[NodeId], to: Out) -> Outcome {
    let mut from = from;
    for next in nodes {
        fixture.connect_in(body.graph, from, (*next, Pin::Enter))?;
        from = (*next, Pin::Next);
    }
    fixture.connect_in(body.graph, from, to)
}

fn set(fixture: &mut Fixture, body: &Function, variable: SymbolId, given: Out) -> Made<NodeId> {
    let placed = fixture.place_in(body.graph, Kind::Set(variable))?;
    fixture.connect_in(body.graph, given, (placed, Pin::Value))?;
    Ok(placed)
}

/// `fill` puts two items in the bag and one name in the map.
fn fill(fixture: &mut Fixture, class: SymbolId, shelf: &Shelf) -> Outcome {
    let (body, ret, out) = gives(fixture, class, "fill", &[])?;
    let bag = shelf.packed(fixture, &body, &[("sword", 3), ("bow", 4)])?;
    let keep = set(fixture, &body, shelf.held, bag)?;
    let none = value(fixture, &body, Literal::default_of(NAMES))?;
    let key = value(fixture, &body, Literal::Text("a".into()))?;
    let held = value(fixture, &body, Literal::Text("shield".into()))?;
    let map = collect(
        fixture,
        &body,
        (Operation::Insert, NAMES),
        &[none, key, held],
    )?;
    let note = set(fixture, &body, shelf.named, map)?;
    let done = value(fixture, &body, Literal::Integer(1))?;
    fixture.connect_in(body.graph, done, (ret, out))?;
    let start = (body.entry, Pin::Next);
    steps(fixture, &body, start, &[keep, note], (ret, Pin::Enter))
}

/// `peek(at)` is the length of one name in the bag.
fn peek(fixture: &mut Fixture, class: SymbolId, shelf: &Shelf) -> Outcome {
    let (body, ret, out) = gives(fixture, class, "peek", &["at"])?;
    let at = (body.entry, fixture.port_of(body.id, true, 0)?);
    let item = shelf.item_at(fixture, &body, at)?;
    let name = part(fixture, &body, (shelf.item, shelf.name), item)?;
    let long = length(fixture, &body, name)?;
    fixture.connect_in(body.graph, long, (ret, out))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (ret, Pin::Enter))
}

/// `tick(times)` reads a name, a score and an entry of the map on each turn.
fn tick(fixture: &mut Fixture, class: SymbolId, shelf: &Shelf) -> Outcome {
    let (body, ret, out) = gives(fixture, class, "tick", &["times"])?;
    let total = fixture.variable(body.id, "total", WHOLE)?;
    let turn = fixture.place_in(body.graph, Kind::Flow(Flow::For))?;
    let first = value(fixture, &body, Literal::Integer(0))?;
    fixture.connect_in(body.graph, first, (turn, Pin::First))?;
    let times = (body.entry, fixture.port_of(body.id, true, 0)?);
    fixture.connect_in(body.graph, times, (turn, Pin::Last))?;
    let two = value(fixture, &body, Literal::Integer(2))?;
    let at = node(
        fixture,
        &body,
        Kind::RemainderInteger,
        &[(turn, Pin::Index), two],
    )?;
    let item = shelf.item_at(fixture, &body, at)?;
    let name = part(fixture, &body, (shelf.item, shelf.name), item)?;
    let long = length(fixture, &body, name)?;
    let score = part(fixture, &body, (shelf.item, shelf.score), item)?;
    let map = get(fixture, &body, shelf.named)?;
    let key = get(fixture, &body, shelf.key)?;
    let entry = collect(fixture, &body, (Operation::Get, NAMES), &[map, key])?;
    let entry = length(fixture, &body, entry)?;
    let so_far = get(fixture, &body, total)?;
    let sum = add(fixture, &body, so_far, long)?;
    let sum = add(fixture, &body, sum, score)?;
    let sum = add(fixture, &body, sum, entry)?;
    let count = set(fixture, &body, total, sum)?;
    let end = get(fixture, &body, total)?;
    fixture.connect_in(body.graph, end, (ret, out))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (turn, Pin::Enter))?;
    fixture.connect_in(body.graph, (turn, Pin::Body), (count, Pin::Enter))?;
    fixture.connect_in(body.graph, (turn, Pin::Completed), (ret, Pin::Enter))
}

/// `each()` adds up the names of the bag, one item after another, and puts
/// another bag in the variable before it reads each.
fn each(fixture: &mut Fixture, class: SymbolId, shelf: &Shelf) -> Outcome {
    let (body, ret, out) = gives(fixture, class, "each", &[])?;
    let total = fixture.variable(body.id, "total", WHOLE)?;
    let bag = get(fixture, &body, shelf.held)?;
    let items = part(fixture, &body, (shelf.bag, shelf.items), bag)?;
    let flow = Kind::Flow(Flow::Each(shelf.many()));
    let item = node(fixture, &body, flow, &[items])?;
    let turn = item.0;
    let name = part(fixture, &body, (shelf.item, shelf.name), item)?;
    let long = length(fixture, &body, name)?;
    let so_far = get(fixture, &body, total)?;
    let sum = add(fixture, &body, so_far, long)?;
    let count = set(fixture, &body, total, sum)?;
    let bag = shelf.packed(fixture, &body, &[("axe", 1)])?;
    let swap = set(fixture, &body, shelf.held, bag)?;
    let end = get(fixture, &body, total)?;
    fixture.connect_in(body.graph, end, (ret, out))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (turn, Pin::Enter))?;
    let inside = (turn, Pin::Body);
    fixture.connect_in(body.graph, inside, (swap, Pin::Enter))?;
    fixture.connect_in(body.graph, (swap, Pin::Next), (count, Pin::Enter))?;
    fixture.connect_in(body.graph, (turn, Pin::Completed), (ret, Pin::Enter))
}

/// `mark()` is a text, and `sought()` asks where in the first name it is: the
/// call comes between reading the name and looking into it.
fn sought(fixture: &mut Fixture, class: SymbolId, shelf: &Shelf) -> Outcome {
    let out = vec![port("out", Literal::Text("".into()))];
    let mut mark = fixture.method(class, "mark", Vec::new(), out)?;
    let ret = fixture.returns(&mut mark)?;
    let port = fixture.port_of(mark.id, false, 0)?;
    let held = value(fixture, &mark, Literal::Text("or".into()))?;
    fixture.connect_in(mark.graph, held, (ret, port))?;
    fixture.connect_in(mark.graph, (mark.entry, Pin::Next), (ret, Pin::Enter))?;
    let purity = visual::semantic::Purity::Pure;
    fixture.commit(&Refactor::SetPurity {
        id: mark.id,
        purity,
    })?;

    let (body, ret, out) = gives(fixture, class, "sought", &[])?;
    let first = value(fixture, &body, Literal::Integer(0))?;
    let item = shelf.item_at(fixture, &body, first)?;
    let name = part(fixture, &body, (shelf.item, shelf.name), item)?;
    let call = fixture.place_in(body.graph, Kind::Call(mark.id))?;
    let text = pin(fixture, &body, call, true, 0)?;
    let at = collect(
        fixture,
        &body,
        (Operation::Find, DataType::Text),
        &[name, text],
    )?;
    fixture.connect_in(body.graph, at, (ret, out))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (ret, Pin::Enter))
}

/// `swapped()` reads the first name and writes its length down, puts another
/// bag in the variable and reads again: it gives the length of what is there
/// now, from before and after, and what it wrote down.
fn swapped(fixture: &mut Fixture, class: SymbolId, shelf: &Shelf) -> Outcome {
    let (body, ret, out) = gives(fixture, class, "swapped", &[])?;
    let first = value(fixture, &body, Literal::Integer(0))?;
    let item = shelf.item_at(fixture, &body, first)?;
    let old = part(fixture, &body, (shelf.item, shelf.name), item)?;
    let before = length(fixture, &body, old)?;
    let note = set(fixture, &body, shelf.seen, before)?;
    let bag = shelf.packed(fixture, &body, &[("axe", 1)])?;
    let swap = set(fixture, &body, shelf.held, bag)?;
    // The same output of the same node, which is read anew where it is used.
    let kept = length(fixture, &body, old)?;
    let item = shelf.item_at(fixture, &body, first)?;
    let new = part(fixture, &body, (shelf.item, shelf.name), item)?;
    let now = length(fixture, &body, new)?;
    let ten = value(fixture, &body, Literal::Integer(10))?;
    let hundred = value(fixture, &body, Literal::Integer(100))?;
    let kept = node(fixture, &body, Kind::MultiplyInteger, &[kept, hundred])?;
    let now = node(fixture, &body, Kind::MultiplyInteger, &[now, ten])?;
    let written = get(fixture, &body, shelf.seen)?;
    let sum = add(fixture, &body, kept, now)?;
    let sum = add(fixture, &body, sum, written)?;
    fixture.connect_in(body.graph, sum, (ret, out))?;
    let start = (body.entry, Pin::Next);
    steps(fixture, &body, start, &[note, swap], (ret, Pin::Enter))
}

/// The class `Keeper` and its methods.
pub fn keeper(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Keeper")?;
    let shelf = declared(fixture, class)?;
    fill(fixture, class, &shelf)?;
    peek(fixture, class, &shelf)?;
    tick(fixture, class, &shelf)?;
    each(fixture, class, &shelf)?;
    sought(fixture, class, &shelf)?;
    swapped(fixture, class, &shelf)
}
