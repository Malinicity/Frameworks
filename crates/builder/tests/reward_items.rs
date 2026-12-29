//! A reward of several kinds of item in the engine: the columns of its row and
//! its rows of the table `RewardItem` are paid whole or not at all. A graph
//! hands in the quests and says a line for each thing it finds as expected.

#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use tables::{Said, add, seconds, text};
use visual::authoring::{Authoring, Inherited, Refactor};
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Element, Kind, Literal, NodeId, Parts, Pin, Relation, Service, SymbolId,
    ValueType,
};
use visual::semantic::Shape;

const NAME: &str = "reward-items";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"reward_items\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Driver\" type=\"Driver\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\
bag = NodePath(\"../Bag\")\n";
const SAID: &[&str] = &[
    "START",
    // The bag has room for the gem of the column and not for the relics of a row.
    "REFUSED",
    "herb kept",
    "ore kept",
    "no gem",
    "no relic",
    // Two kinds are taken and two are given.
    "PAID",
    "herb taken",
    "ore taken",
    "gem given",
    "ring given",
    "DONE",
];

#[derive(Clone, Copy)]
enum Arg {
    Name(&'static str),
    Count(i64),
}

type Value = (NodeId, Pin);

/// The body of `_ready` being written and where it goes on from.
struct Author<'c> {
    fixture: Fixture,
    catalog: &'c Catalog,
    graph: GraphId,
    last: Value,
}

impl Author<'_> {
    fn class(&mut self, name: &str) -> Made<SymbolId> {
        if let Some(held) = self.fixture.authoring.symbols().native_named(name) {
            return Ok(held.id);
        }
        let offer = self.catalog.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// The data pins of `node` past its target: those it gives, or takes.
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
            .filter(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(data.map(|spec| (node, spec.pin)).collect())
    }

    fn wire(&mut self, from: Value, to: Value) -> Outcome {
        self.fixture.connect_in(self.graph, from, to)
    }

    fn literal(&mut self, value: Literal) -> Made<Value> {
        Ok((self.fixture.literal_in(self.graph, value)?, Pin::Value))
    }

    fn then(&mut self, node: NodeId) -> Outcome {
        self.wire(self.last, (node, Pin::Enter))?;
        self.last = (node, Pin::Next);
        Ok(())
    }

    fn says(&mut self, words: &str) -> Outcome {
        let words = self.literal(Literal::Text(words.into()))?;
        let print = self.fixture.place_in(self.graph, Kind::Print)?;
        self.wire(words, (print, Pin::Message))?;
        self.then(print)
    }

    /// Go on only by `way` of a branch on `said`.
    fn only(&mut self, said: Value, way: Pin) -> Outcome {
        let branch = self.fixture.place_in(self.graph, Kind::Branch)?;
        self.wire(said, (branch, Pin::Condition))?;
        self.wire(self.last, (branch, Pin::Enter))?;
        self.last = (branch, way);
        Ok(())
    }

    fn find(&mut self, class: &str, path: &str) -> Made<Value> {
        let of = self.class(class)?;
        let find = Kind::Service(Service::Find, Some(of));
        let find = self.fixture.place_in(self.graph, find)?;
        let path = Literal::Builtin(Builtin::NodePath, Parts::Text(path.into()));
        let path = self.literal(path)?;
        let into = *self.data(find, false)?.first().ok_or("no path")?;
        self.wire(path, into)?;
        self.then(find)?;
        Ok(*self.data(find, true)?.first().ok_or("no node")?)
    }

    /// Call `class.name` on `target`: what it returns.
    fn call(&mut self, (class, name): (&str, &str), target: Value, args: &[Arg]) -> Made<Value> {
        self.class(class)?;
        let catalog = self.catalog;
        let found = catalog.member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no method")?;
        let offer = catalog.offer(owner, member).ok_or("no offer")?;
        let named = self.fixture.authoring.symbols().native_named(class);
        let held = named.and_then(|held| held.members.iter().find(|m| *m.name == *name));
        let id = match held {
            Some(held) => held.id,
            None => self.fixture.declare(&Refactor::Take(Box::new(offer)))?,
        };
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(id).ok_or("not kept")?;
        let Shape::Function { inputs, .. } = &member.shape else {
            return Err("not a function".into());
        };
        let inputs: Vec<Pin> = inputs.iter().map(|held| Pin::Port(held.port.id)).collect();
        let node = self.fixture.place_in(self.graph, Kind::Call(id))?;
        self.wire(target, (node, Pin::Target))?;
        for (pin, arg) in inputs.into_iter().zip(args) {
            let value = match arg {
                Arg::Name(name) => {
                    Literal::Builtin(Builtin::StringName, Parts::Text((*name).into()))
                }
                Arg::Count(count) => Literal::Integer(*count),
            };
            let value = self.literal(value)?;
            self.wire(value, (node, pin))?;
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
        Ok(*self.data(node, true)?.first().ok_or("no result")?)
    }

    /// Say `words` when the bag holds `count` of `item`, and stop when not.
    fn holds(&mut self, bag: Value, item: &'static str, count: i64, words: &str) -> Outcome {
        let held = self.call(("ItemBag", "count_of"), bag, &[Arg::Name(item)])?;
        let equal = Kind::Relate(Relation::Equal, DataType::Integer);
        let equal = self.fixture.place_in(self.graph, equal)?;
        let count = self.literal(Literal::Integer(count))?;
        for (from, to) in [held, count].into_iter().zip(self.data(equal, false)?) {
            self.wire(from, to)?;
        }
        let said = *self.data(equal, true)?.first().ok_or("no answer")?;
        self.only(said, Pin::True)?;
        self.says(words)
    }

    /// Finish the quest called `name` and hand it in: what the journal answers.
    fn hand_in(&mut self, journal: Value, name: &'static str) -> Made<Value> {
        let class = "QuestJournal";
        self.call((class, "accept_quest"), journal, &[Arg::Name(name)])?;
        let go = [Arg::Name("go"), Arg::Count(1)];
        self.call((class, "hear_event"), journal, &go)?;
        self.call((class, "turn_in_quest"), journal, &[Arg::Name(name)])
    }

    /// `_ready` of the root of the scene.
    fn driver(mut fixture: Fixture, catalog: &Catalog) -> Made<Fixture> {
        let class = fixture.class("Driver")?;
        let offer = catalog.offer_class("Node").ok_or("no class")?;
        fixture.declare(&Refactor::Take(Box::new(offer)))?;
        let found = catalog.member("Node", "_ready", |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no _ready")?;
        let offer = catalog.offer(owner, member).ok_or("no offer")?;
        let inherited = Inherited::Offered(Box::new(offer));
        let made = fixture.commit(&Refactor::Override { class, inherited })?;
        let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
        let session = fixture.authoring.session(graph).ok_or("no body")?;
        let mut nodes = session.graph().nodes();
        let entry = nodes.find(|node| node.kind() == Kind::Entry(id));
        let entry = entry.ok_or("no entry")?.id();
        drop(nodes);
        let mut author = Author {
            fixture,
            catalog,
            graph,
            last: (entry, Pin::Next),
        };
        author.body()?;
        Ok(author.fixture)
    }

    fn body(&mut self) -> Outcome {
        self.says("START")?;
        let bag = self.find("ItemBag", "Hero/Bag")?;
        let journal = self.find("QuestJournal", "Hero/Journal")?;
        for (item, count) in [("herb", 2), ("ore", 3)] {
            let add = [Arg::Name(item), Arg::Count(count)];
            self.call(("ItemBag", "add_item"), bag, &add)?;
        }
        let paid = self.hand_in(journal, "hoard")?;
        self.only(paid, Pin::False)?;
        self.says("REFUSED")?;
        self.holds(bag, "herb", 2, "herb kept")?;
        self.holds(bag, "ore", 3, "ore kept")?;
        self.holds(bag, "gem", 0, "no gem")?;
        self.holds(bag, "relic", 0, "no relic")?;
        let paid = self.hand_in(journal, "trade")?;
        self.only(paid, Pin::True)?;
        self.says("PAID")?;
        self.holds(bag, "herb", 0, "herb taken")?;
        self.holds(bag, "ore", 0, "ore taken")?;
        self.holds(bag, "gem", 1, "gem given")?;
        self.holds(bag, "ring", 1, "ring given")?;
        self.says("DONE")
    }
}

/// The tables of the game, in a bag of four cells in a row.
fn declare(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let (whole, no) = (Literal::Integer, Literal::Boolean(false));
    let state = Literal::List {
        of: Element::Integer,
        items: Box::new([]),
    };
    let stacked: Said = vec![("MaxStack", whole(5))];
    add(
        symbols,
        90_000,
        "Item",
        &[
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(1)),
            ("MaxStack", whole(1)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            ("State", state),
        ],
        &[
            ("herb", stacked.clone()),
            ("ore", stacked),
            ("gem", vec![]),
            ("ring", vec![]),
            ("relic", vec![]),
        ],
    );
    add(
        symbols,
        90_100,
        "Bag",
        &[
            ("Width", whole(4)),
            ("Height", whole(1)),
            ("MayTurn", no.clone()),
            ("Capacity", whole(0)),
            ("MaxItems", whole(8)),
        ],
        &[("bag", vec![])],
    );
    let paying = |name| (name, vec![("Reward", text(name))]);
    add(
        symbols,
        90_200,
        "Quest",
        &[
            ("Mode", whole(0)),
            ("Abandon", whole(1)),
            ("TimeLimit", seconds(0.0)),
            ("RepeatAfter", seconds(0.0)),
            ("Reward", text("")),
        ],
        &[paying("hoard"), paying("trade")],
    );
    let asked = |quest| vec![("Quest", text(quest)), ("Name", text("go"))];
    add(
        symbols,
        90_300,
        "Objective",
        &[
            ("Quest", text("")),
            ("Goal", whole(0)),
            ("Name", text("")),
            ("Target", whole(1)),
            ("Optional", no.clone()),
            ("Hidden", no),
        ],
        &[("a", asked("hoard")), ("b", asked("trade"))],
    );
    add(
        symbols,
        90_400,
        "Event",
        &[("Tag", text(""))],
        &[("go", vec![])],
    );
    let columns = |take, count, give| {
        vec![
            ("Take", text(take)),
            ("TakeCount", whole(count)),
            ("Give", text(give)),
        ]
    };
    add(
        symbols,
        90_500,
        "Reward",
        &[
            ("Take", text("")),
            ("TakeCount", whole(1)),
            ("Give", text("")),
            ("GiveCount", whole(1)),
            ("Effect", text("")),
            ("Ability", text("")),
            ("Event", text("")),
            ("Source", text("")),
        ],
        &[
            ("hoard", columns("ore", 1, "gem")),
            ("trade", columns("herb", 2, "gem")),
        ],
    );
    let row = |reward, side, item, count| {
        vec![
            ("Reward", text(reward)),
            ("Side", text(side)),
            ("Item", text(item)),
            ("Count", whole(count)),
        ]
    };
    add(
        symbols,
        90_600,
        "RewardItem",
        &[
            ("Reward", text("")),
            ("Side", text("")),
            ("Item", text("")),
            ("Count", whole(1)),
        ],
        &[
            ("a", row("hoard", "Give", "relic", 2)),
            ("b", row("trade", "Take", "ore", 3)),
            ("c", row("trade", "Give", "ring", 1)),
        ],
    );
    // A document names each thing once, and `add` names a table as its structure.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

fn game() -> Made<PathBuf> {
    let library = project::sample()?;
    let ours = [String::from("Driver")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let fixture = Author::driver(Fixture::new(0x17E)?, &catalog)?;
    let authoring = declare(&fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let repository = project::repository();
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    Ok(project)
}

#[test]
fn a_reward_of_several_items_is_paid_whole_or_not_at_all() -> Outcome {
    let project = game()?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "10"])?;
    let said = run.finished()?;
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{said}");
    let printed: Vec<&str> = said.lines().filter(|line| SAID.contains(line)).collect();
    assert_eq!(printed, SAID, "in:\n{said}");
    Ok(())
}
