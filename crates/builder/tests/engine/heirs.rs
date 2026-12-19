//! Classes of the project that inherit from one another, in one document and
//! across two, run by the engine.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{catalog, promises::play};
use compiler::{Input, compile};
use visual::authoring::{Authoring, Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{DataType, Kind, Literal, NodeId, Pin, Refer, SymbolId};
use visual::semantic::Exported;

const PLAY: &str = r#"extends SceneTree
func _initialize():
	var cat = Cat.new()
	var dog = Dog.new()
	var puppy = Puppy.new()
	print("ABSTRACT ", ClassDB.class_exists("Creature"), " ", ClassDB.class_exists("Dog"))
	var zoo = Zoo.new()
	for held in zoo.get_property_list():
		if held.name == "pet": print("PET ", held.hint, " ", held.hint_string)
	zoo.pet = dog
	print("KEPT ", zoo.pet == dog)
	root.add_child(zoo)
	for held in [cat, dog, puppy]:
		root.add_child(held)
		held.hurt.connect(func(n): print("HURT ", held.get_class(), " ", n))
	await process_frame
	for held in [cat, dog, puppy]:
		print("EACH ", held.get_class(), " rank ", held.rank(), " health ", held.health,
			" woken ", held.woken)
		print("ZOO ", zoo.ask(held), " ", zoo.harm(held), " ", held.health, " ", zoo.barks(held),
			" ", zoo.tail(held))
	print("NOTHING ", zoo.barks(null), " ", zoo.tail(null), " ", zoo.valid(null), " ", zoo.valid(cat))
	var other = Node.new()
	print("OTHER ", zoo.ask(other))
	other.free()
	puppy.free()
	print("FREED ", zoo.valid(cat))
	quit()
"#;

fn whole(name: &str) -> visual::authoring::PortDraft {
    port(name, Literal::Integer(0))
}

/// The result of the only output of `node` that carries a value.
fn result(fixture: &Fixture, graph: GraphId, node: NodeId) -> Made<(NodeId, Pin)> {
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let held = session.graph().node(node).ok_or("no node")?;
    Ok((node, held.outputs().last().ok_or("no result")?.pin))
}

/// Put `node`, when it takes a place in execution, between `from` and `to`.
fn steps(
    fixture: &mut Fixture,
    graph: GraphId,
    [from, to]: [(NodeId, Pin); 2],
    node: NodeId,
) -> Outcome {
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let held = session.graph().node(node).ok_or("no node")?;
    if held.inputs().iter().any(|spec| spec.pin == Pin::Enter) {
        fixture.connect_in(graph, from, (node, Pin::Enter))?;
        return fixture.connect_in(graph, (node, Pin::Next), to);
    }
    fixture.connect_in(graph, from, to)
}

/// `body` answers `more`, added to what `first` gives when there is one.
fn answers(
    fixture: &mut Fixture,
    body: &mut Function,
    first: Option<NodeId>,
    more: i64,
) -> Outcome {
    let graph = body.graph;
    let ret = match body.ret {
        Some(ret) => ret,
        None => fixture.returns(body)?,
    };
    let out = fixture.port_of(body.id, false, 0)?;
    let mut value = (
        fixture.literal_in(graph, Literal::Integer(more))?,
        Pin::Value,
    );
    let start = (body.entry, Pin::Next);
    if let Some(first) = first {
        let held = result(fixture, graph, first)?;
        let add = fixture.place_in(graph, Kind::AddInteger)?;
        fixture.connect_in(graph, held, (add, Pin::Left))?;
        fixture.connect_in(graph, value, (add, Pin::Right))?;
        value = (add, Pin::Result);
        steps(fixture, graph, [start, (ret, Pin::Enter)], first)?;
    } else {
        fixture.connect_in(graph, start, (ret, Pin::Enter))?;
    }
    fixture.connect_in(graph, value, (ret, out))
}

/// The function `class` has of its own in place of `inherited`.
fn replaces(fixture: &mut Fixture, class: SymbolId, inherited: Inherited) -> Made<Function> {
    let made = fixture.commit(&Refactor::Override { class, inherited })?;
    let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
    let session = fixture.authoring.session(graph).ok_or("no body")?;
    let find = |kind: Kind| {
        let mut nodes = session.graph().nodes();
        nodes.find(|node| node.kind() == kind).map(|node| node.id())
    };
    Ok(Function {
        id,
        graph,
        entry: find(Kind::Entry(id)).ok_or("no entry")?,
        ret: find(Kind::Return(id)),
    })
}

/// A class whose `rank` is that of the class it inherits from and `more`.
fn heir(fixture: &mut Fixture, class: SymbolId, rank: SymbolId, more: i64) -> Outcome {
    let mut own = replaces(fixture, class, Inherited::Known(rank))?;
    let parent = fixture.place_in(own.graph, Kind::Parent(rank))?;
    answers(fixture, &mut own, Some(parent), more)
}

fn derived(fixture: &mut Fixture, name: &str, base: SymbolId) -> Made<SymbolId> {
    let class = fixture.class(name)?;
    let base = Some(base);
    fixture.commit(&Refactor::Reparent { class, base })?;
    Ok(class)
}

/// Add one to `member` when the engine says the node is ready.
fn wakes(
    fixture: &mut Fixture,
    class: SymbolId,
    ready: Inherited,
    member: SymbolId,
) -> Made<SymbolId> {
    let parent = match &ready {
        Inherited::Known(id) => Some(*id),
        Inherited::Offered(_) => None,
    };
    let own = replaces(fixture, class, ready)?;
    let graph = own.graph;
    let mut start = (own.entry, Pin::Next);
    let get = fixture.place_in(graph, Kind::Get(member))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let add = fixture.place_in(graph, Kind::AddInteger)?;
    let set = fixture.place_in(graph, Kind::Set(member))?;
    fixture.connect_in(graph, (get, Pin::Value), (add, Pin::Left))?;
    fixture.connect_in(graph, (one, Pin::Value), (add, Pin::Right))?;
    fixture.connect_in(graph, (add, Pin::Result), (set, Pin::Value))?;
    if let Some(parent) = parent {
        let parent = fixture.place_in(graph, Kind::Parent(parent))?;
        fixture.connect_in(graph, start, (parent, Pin::Enter))?;
        start = (parent, Pin::Next);
    }
    fixture.connect_in(graph, start, (set, Pin::Enter))?;
    Ok(own.id)
}

struct Creatures {
    creature: SymbolId,
    rank: SymbolId,
    health: SymbolId,
    hurt: SymbolId,
    dog: SymbolId,
}

fn creatures(fixture: &mut Fixture, catalog: &Catalog) -> Made<Creatures> {
    let creature = fixture.class("Creature")?;
    let is_abstract = true;
    fixture.commit(&Refactor::SetAbstract {
        class: creature,
        is_abstract,
    })?;
    let health = fixture.member(creature, "health", DataType::Integer, Literal::Integer(100))?;
    let woken = fixture.member(creature, "woken", DataType::Integer, Literal::Integer(0))?;
    for (id, name) in [(health, "health"), (woken, "woken")] {
        let export = Some(Box::new(Exported::named(name)));
        fixture.commit(&Refactor::SetExport { id, export })?;
    }
    let hurt = fixture.signal(creature, "hurt", vec![whole("amount")])?;
    let mut rank = fixture.method(creature, "rank", Vec::new(), vec![whole("answer")])?;
    answers(fixture, &mut rank, None, 1)?;
    let known = |form: &Form| matches!(form, Form::Method { .. });
    let found = catalog.member("Node", "_ready", known);
    let (owner, entry) = found.ok_or("no method")?;
    let offer = catalog.offer(owner, entry).ok_or("not offered")?;
    let ready = wakes(
        fixture,
        creature,
        Inherited::Offered(Box::new(offer)),
        woken,
    )?;
    derived(fixture, "Cat", creature)?;
    let dog = derived(fixture, "Dog", creature)?;
    heir(fixture, dog, rank.id, 10)?;
    fixture.commit(&Refactor::SetStart {
        class: dog,
        member: health,
        value: Some(Literal::Integer(50)),
    })?;
    // A dog wakes twice: what its base does, and its own part of it.
    wakes(fixture, dog, Inherited::Known(ready), woken)?;
    Ok(Creatures {
        creature,
        rank: rank.id,
        health,
        hurt,
        dog,
    })
}

/// A class that works on creatures without knowing which they are.
fn zoo(fixture: &mut Fixture, known: &Creatures) -> Outcome {
    let class = fixture.class("Zoo")?;
    let null = Literal::Null(known.creature);
    let pet = fixture.member(class, "pet", DataType::Object(known.creature), null)?;
    let export = Some(Box::new(Exported::named("pet")));
    fixture.commit(&Refactor::SetExport { id: pet, export })?;
    let given = || vec![port("held", Literal::Null(known.creature))];
    let flag = || vec![port("answer", Literal::Boolean(false))];

    let mut ask = fixture.method(class, "ask", given(), vec![whole("answer")])?;
    let call = fixture.place_in(ask.graph, Kind::Call(known.rank))?;
    let creature = (ask.entry, fixture.port_of(ask.id, true, 0)?);
    fixture.connect_in(ask.graph, creature, (call, Pin::Target))?;
    answers(fixture, &mut ask, Some(call), 1000)?;

    // Takes one from the health, says so through the creature and answers it.
    let mut harm = fixture.method(class, "harm", given(), vec![whole("answer")])?;
    let graph = harm.graph;
    let ret = fixture.returns(&mut harm)?;
    let creature = (harm.entry, fixture.port_of(harm.id, true, 0)?);
    let get = fixture.place_in(graph, Kind::Get(known.health))?;
    fixture.connect_in(graph, creature, (get, Pin::Target))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let less = fixture.place_in(graph, Kind::SubtractInteger)?;
    fixture.connect_in(graph, (get, Pin::Value), (less, Pin::Left))?;
    fixture.connect_in(graph, (one, Pin::Value), (less, Pin::Right))?;
    let set = fixture.place_in(graph, Kind::Set(known.health))?;
    fixture.connect_in(graph, creature, (set, Pin::Target))?;
    fixture.connect_in(graph, (less, Pin::Result), (set, Pin::Value))?;
    let emit = fixture.place_in(graph, Kind::Emit(known.hurt))?;
    let amount = fixture.port_of_signal(known.hurt, 0)?;
    fixture.connect_in(graph, creature, (emit, Pin::Target))?;
    fixture.connect_in(graph, (one, Pin::Value), (emit, amount))?;
    let out = fixture.port_of(harm.id, false, 0)?;
    fixture.connect_in(graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(graph, (harm.entry, Pin::Next), (set, Pin::Enter))?;
    fixture.connect_in(graph, (set, Pin::Next), (emit, Pin::Enter))?;
    fixture.connect_in(graph, (emit, Pin::Next), (ret, Pin::Enter))?;

    for (name, refer) in [
        ("barks", Refer::Is(known.creature, known.dog)),
        ("valid", Refer::Valid(known.creature)),
    ] {
        let mut body = fixture.method(class, name, given(), flag())?;
        let graph = body.graph;
        let ret = fixture.returns(&mut body)?;
        let creature = (body.entry, fixture.port_of(body.id, true, 0)?);
        let out = fixture.port_of(body.id, false, 0)?;
        let asks = fixture.place_in(graph, Kind::Refer(refer))?;
        fixture.connect_in(graph, creature, (asks, Pin::Value))?;
        fixture.connect_in(graph, (asks, Pin::Result), (ret, out))?;
        fixture.connect_in(graph, (body.entry, Pin::Next), (ret, Pin::Enter))?;
    }

    // The rank of a dog as a dog, or minus one for what is not one.
    let mut tail = fixture.method(class, "tail", given(), vec![whole("answer")])?;
    let graph = tail.graph;
    let creature = (tail.entry, fixture.port_of(tail.id, true, 0)?);
    let cast = fixture.place_in(graph, Kind::Refer(Refer::Cast(known.creature, known.dog)))?;
    fixture.connect_in(graph, creature, (cast, Pin::Value))?;
    fixture.connect_in(graph, (tail.entry, Pin::Next), (cast, Pin::Enter))?;
    let get = fixture.place_in(graph, Kind::Get(known.health))?;
    fixture.connect_in(graph, (cast, Pin::Result), (get, Pin::Target))?;
    let out = fixture.port_of(tail.id, false, 0)?;
    let ret = fixture.returns(&mut tail)?;
    fixture.connect_in(graph, (get, Pin::Value), (ret, out))?;
    fixture.connect_in(graph, (cast, Pin::Next), (ret, Pin::Enter))?;
    let none = fixture.literal_in(graph, Literal::Integer(-1))?;
    let ret = fixture.place_in(graph, Kind::Return(tail.id))?;
    fixture.connect_in(graph, (none, Pin::Value), (ret, out))?;
    fixture.connect_in(graph, (cast, Pin::False), (ret, Pin::Enter))
}

/// A class of another document that inherits from the dog of the first.
fn puppy(from: &Authoring, known: &Creatures) -> Made<Fixture> {
    let mut fixture = Fixture::new(0x5c6)?;
    let dog = fixture.declare(&Refactor::Import {
        document: from.id(),
        symbol: known.dog,
        name: "Dog".into(),
    })?;
    let interface = fixture.authoring.interface_of(dog, |_| Some(from));
    let interface = interface.ok_or("nothing to take")?;
    fixture.commit(&Refactor::UpdateImport { id: dog, interface })?;
    let puppy = derived(&mut fixture, "Puppy", dog)?;
    let taken = |fixture: &Fixture, name: &str| {
        let import = fixture.authoring.symbols().import(dog);
        let members = import.map(|import| import.members.iter());
        let member = members.and_then(|mut held| held.find(|held| &*held.name == name));
        member.map(|held| held.id).ok_or("nothing was taken")
    };
    let rank = taken(&fixture, "rank")?;
    heir(&mut fixture, puppy, rank, 100)?;
    let health = taken(&fixture, "health")?;
    fixture.commit(&Refactor::SetStart {
        class: puppy,
        member: health,
        value: Some(Literal::Integer(5)),
    })?;
    Ok(fixture)
}

#[test]
fn a_class_is_what_it_inherits_and_what_it_changes_of_it() -> Outcome {
    let catalog = catalog::catalog()?;
    let mut first = Fixture::new(0x5c5)?;
    let known = creatures(&mut first, &catalog)?;
    zoo(&mut first, &known)?;
    let second = puppy(&first.authoring, &known)?;
    let generated = compile(&Input::project([&second.authoring, &first.authoring])?)?;
    let lines = [
        "ABSTRACT false true",
        "PET 34 Cat,Dog,Puppy",
        "KEPT true",
        "EACH Cat rank 1 health 100 woken 1",
        "HURT Cat 1",
        "ZOO 1001 99 99 false -1",
        "EACH Dog rank 11 health 50 woken 2",
        "HURT Dog 1",
        "ZOO 1011 49 49 true 49",
        "EACH Puppy rank 111 health 5 woken 2",
        "HURT Puppy 1",
        "ZOO 1111 4 4 true 4",
        "NOTHING false -1 false true",
        "WrongClass",
        "OTHER 0",
        "FREED true",
    ];
    play(&generated, "heirs", (PLAY, &lines))
}
