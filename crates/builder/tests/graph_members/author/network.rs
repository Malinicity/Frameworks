//! Audit 8.12: the networked operation from a graph. One class is the
//! authority and one is the replica that asks it; both run in the engine.

use super::{Author, Value, text};
use crate::support::{Made, Outcome, port};
use visual::authoring::{Inherited, Refactor};
use visual::catalog::Catalog;
use visual::graph::{DataType, Kind, Listen, Literal, Pin, SymbolId, Tie};
use visual::semantic::Shape;

const ASC: &str = "AbilitySystemComponent";
const HERO: &str = "Hero/AbilitySystemComponent";
const FOE: &str = "Foe/AbilitySystemComponent";
pub const PORT: i64 = 27_121;

#[path = "initiated.rs"]
pub mod initiated;

impl<'c> Author<'c> {
    /// `HostProbe` is the authority and `JoinProbe` the replica.
    pub fn network(catalog: &'c Catalog) -> Made<Self> {
        let mut author = Self::started(catalog, "HostProbe")?;
        author.authority()?;
        author.probe = author.fixture.class("JoinProbe")?;
        author.reparented()?;
        author.replica()?;
        Ok(author)
    }

    /// Call `name` on the component at `path` with `args` in their order.
    fn on(&mut self, path: &str, name: &str, args: &[Value]) -> Made<Option<Value>> {
        let target = self.find(ASC, path)?;
        let id = self.member(ASC, name)?;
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
        let node = self.put(Kind::Call(id))?;
        self.wire(target, (node, Pin::Target))?;
        for (pin, value) in pins.into_iter().zip(args) {
            self.wire(*value, (node, pin))?;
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
        Ok(output.map(|pin| (node, pin)))
    }

    fn words(&mut self, kind: DataType, words: &str) -> Made<Value> {
        self.literal(text(kind, words))
    }

    fn number(&mut self, value: i64) -> Made<Value> {
        self.literal(Literal::Integer(value))
    }

    fn named(&mut self, words: &str) -> Made<Value> {
        self.words(DataType::Builtin(visual::graph::Builtin::StringName), words)
    }

    fn print(&mut self, value: Value) -> Outcome {
        let print = self.put(Kind::Print)?;
        self.wire(value, (print, Pin::Message))?;
        self.then(print)
    }

    /// Print `yes` or `no` as `condition` says.
    fn either(&mut self, condition: Value, yes: &str, no: &str) -> Outcome {
        let select = self.put(Kind::Select(DataType::Text))?;
        let yes = self.words(DataType::Text, yes)?;
        let no = self.words(DataType::Text, no)?;
        self.wire(condition, (select, Pin::Condition))?;
        self.wire(yes, (select, Pin::True))?;
        self.wire(no, (select, Pin::False))?;
        self.print((select, Pin::Result))
    }

    /// Grant `ability` to the component at `path` and ask to activate it.
    fn ask(&mut self, path: &str, ability: &str, said: &str) -> Outcome {
        let name = self.named(ability)?;
        let grant = self.on(path, "grant_ability_ref", &[name])?;
        let grant = grant.ok_or("no grant")?;
        let decided = self.on(path, "request_activation", &[grant])?;
        self.says(said)?;
        self.print(decided.ok_or("no answer")?)
    }

    /// A method of the class that takes what a signal of the component says.
    fn handler(&mut self, name: &str, takes: Option<(&str, Literal)>) -> Made<(SymbolId, Value)> {
        let takes: Vec<_> = takes
            .into_iter()
            .map(|(name, default)| port(name, default))
            .collect();
        let empty = takes.is_empty();
        let body = self.fixture.method(self.probe, name, takes, Vec::new())?;
        (self.graph, self.last) = (body.graph, (body.entry, Pin::Next));
        let given = if empty {
            (body.entry, Pin::Next)
        } else {
            (body.entry, self.fixture.port_of(body.id, true, 0)?)
        };
        Ok((body.id, given))
    }

    /// `_ready` joins each signal to its handler, those named in `later` as
    /// deferred; the caller writes the rest.
    fn ready(&mut self, joins: &[(&str, &str, SymbolId)], later: &[&str]) -> Outcome {
        let ready = self.offer("Node", "_ready", false)?;
        let inherited = Inherited::Offered(Box::new(ready));
        let class = self.probe;
        let made = self
            .fixture
            .commit(&Refactor::Override { class, inherited })?;
        let (graph, id) = made.graph.zip(made.symbol).ok_or("no function")?;
        self.graph = graph;
        self.last = (self.entry(id)?, Pin::Next);
        for (path, signal, handler) in joins {
            let held = match self.members.get(*signal) {
                Some(held) => *held,
                None => {
                    let offer = self.offer(ASC, signal, true)?;
                    let held = self.fixture.declare(&Refactor::Take(Box::new(offer)))?;
                    self.members.insert((*signal).to_owned(), held);
                    held
                }
            };
            let source = self.find(ASC, path)?;
            let link = Listen {
                tie: Tie::Connect {
                    deferred: later.contains(signal),
                    once: false,
                },
                signal: held,
                method: Some(*handler),
            };
            let joined = self.put(Kind::Listen(link))?;
            self.wire(source, (joined, Pin::Target))?;
            self.then(joined)?;
        }
        Ok(())
    }

    /// The authority: serves, lets each peer that joins own the hero, and runs
    /// what the core agreed to.
    fn authority(&mut self) -> Outcome {
        let grant = self.class("GasGrant")?;
        let (joined, peer) = self.handler("joined", Some(("peer", Literal::Integer(0))))?;
        let id = self.number(1)?;
        self.on(HERO, "share_on_network", &[id, peer])?;
        self.says("PEER")?;
        let takes = Some(("grant", Literal::Null(grant)));
        let (asked, given) = self.handler("asked", takes)?;
        self.says("ASKED")?;
        let ran = self.on(HERO, "try_activate_grant", &[given])?;
        self.either(ran.ok_or("no result")?, "RAN", "FAILED")?;
        let joins = [
            (HERO, "network_peer_joined", joined),
            (HERO, "activation_requested", asked),
        ];
        self.ready(&joins, &[])?;
        for (path, ability) in [(HERO, "Rally"), (HERO, "Decree"), (FOE, "Rally")] {
            let name = self.named(ability)?;
            self.on(path, "grant_ability_ref", &[name])?;
        }
        let port = self.number(PORT)?;
        let hosted = self.on(HERO, "host_network", &[port])?;
        self.either(hosted.ok_or("no result")?, "HOSTING", "NO PORT")?;
        let (one, two, nobody) = (self.number(1)?, self.number(2)?, self.number(0)?);
        self.on(HERO, "share_on_network", &[one, nobody])?;
        self.on(FOE, "share_on_network", &[two, nobody])?;
        Ok(())
    }

    /// The replica: asks for what it may, what only the authority may start and
    /// what belongs to nobody.
    fn replica(&mut self) -> Outcome {
        let (joined, _) = self.handler("met", Some(("peer", Literal::Integer(0))))?;
        self.ask(HERO, "Rally", "RALLY")?;
        self.ask(HERO, "Decree", "DECREE")?;
        self.ask(FOE, "Rally", "FOE")?;
        let (answered, accepted) =
            self.handler("answered", Some(("accepted", Literal::Boolean(false))))?;
        self.either(accepted, "ACCEPTED", "REFUSED")?;
        let tag = text(DataType::Builtin(visual::graph::Builtin::StringName), "");
        let (arrived, _) = self.handler("arrived", Some(("tag", tag)))?;
        self.says("REPLICATED")?;
        // Each answer is said by the component it is about.
        let joins = [
            (HERO, "network_peer_joined", joined),
            (HERO, "activation_answered", answered),
            (FOE, "activation_answered", answered),
            (HERO, "tag_added", arrived),
        ];
        self.ready(&joins, &[])?;
        let address = self.words(DataType::Text, "127.0.0.1")?;
        let port = self.number(PORT)?;
        let asked = self.on(HERO, "join_network", &[address, port])?;
        self.either(asked.ok_or("no result")?, "JOINING", "NO HOST")?;
        let (one, two, nobody) = (self.number(1)?, self.number(2)?, self.number(0)?);
        self.on(HERO, "share_on_network", &[one, nobody])?;
        self.on(FOE, "share_on_network", &[two, nobody])?;
        Ok(())
    }
}
