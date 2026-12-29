//! An ability the authority starts, written as graphs: one class serves and
//! starts it, the other joins, sees what it did and asks for a second one.

use super::super::{Author, Value};
use super::{HERO, text};
use crate::support::{Made, Outcome};
use visual::catalog::Catalog;
use visual::graph::{Builtin, DataType, Kind, Literal, Pin, Relation};

pub const PORT: i64 = 27_122;

impl<'c> Author<'c> {
    /// `ServeProbe` is the authority and `WatchProbe` the replica.
    pub fn initiated(catalog: &'c Catalog) -> Made<Self> {
        let mut author = Self::started(catalog, "ServeProbe")?;
        author.serves()?;
        author.probe = author.fixture.class("WatchProbe")?;
        author.reparented()?;
        author.watches()?;
        Ok(author)
    }

    /// The authority starts `Beacon` by itself once a peer can see it, and runs
    /// `Call` when the peer asks.
    fn serves(&mut self) -> Outcome {
        let grant = self.class("GasGrant")?;
        let (joined, peer) = self.handler("joined", Some(("peer", Literal::Integer(0))))?;
        let id = self.number(1)?;
        self.on(HERO, "share_on_network", &[id, peer])?;
        self.says("PEER")?;
        let beacon = self.named("Beacon")?;
        let started = self.on(HERO, "try_activate_ability", &[beacon])?;
        self.either(started.ok_or("no result")?, "STARTED", "NOT STARTED")?;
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
        for ability in ["Beacon", "Call"] {
            let name = self.named(ability)?;
            self.on(HERO, "grant_ability_ref", &[name])?;
        }
        self.opens("host_network", &[], ("HOSTING", "NO PORT"))
    }

    /// The replica is granted nothing until it has seen the first ability.
    fn watches(&mut self) -> Outcome {
        let none = text(DataType::Builtin(Builtin::StringName), "");
        let (tagged, _) = self.handler("tagged", Some(("added", none)))?;
        let called = self.holds("has_tag", "State.Called")?;
        let branch = self.put(Kind::Branch)?;
        self.wire(called, (branch, Pin::Condition))?;
        self.then(branch)?;
        self.last = (branch, Pin::True);
        self.says("SAW CALLED")?;
        self.attack_is(16.0)?;
        self.last = (branch, Pin::False);
        self.says("SAW LIT")?;
        self.attack_is(15.0)?;
        let held = self.holds("has_ability", "Beacon")?;
        self.either(held, "HOLDS IT", "DOES NOT HOLD IT")?;
        let name = self.named("Call")?;
        let grant = self.on(HERO, "grant_ability_ref", &[name])?;
        let grant = grant.ok_or("no grant")?;
        let decided = self.on(HERO, "request_activation", &[grant])?;
        self.says("CALL")?;
        self.print(decided.ok_or("no answer")?)?;
        let early = self.holds("has_tag", "State.Called")?;
        self.either(early, "PREDICTED", "NOT PREDICTED")?;
        let (answered, accepted) =
            self.handler("answered", Some(("accepted", Literal::Boolean(false))))?;
        self.either(accepted, "ACCEPTED", "REFUSED")?;
        // A tag arrives while the network is at work, when nothing can be
        // asked of the authority: its handler runs deferred.
        let joins = [
            (HERO, "tag_added", tagged),
            (HERO, "activation_answered", answered),
        ];
        self.ready(&joins, &["tag_added"])?;
        let address = self.words(DataType::Text, "127.0.0.1")?;
        self.opens("join_network", &[address], ("JOINING", "NO HOST"))
    }

    /// Open the wire with `call`, then name the hero as the other end does.
    fn opens(&mut self, call: &str, before: &[Value], said: (&str, &str)) -> Outcome {
        let mut args = before.to_vec();
        args.push(self.number(PORT)?);
        let opened = self.on(HERO, call, &args)?;
        self.either(opened.ok_or("no result")?, said.0, said.1)?;
        let (one, nobody) = (self.number(1)?, self.number(0)?);
        self.on(HERO, "share_on_network", &[one, nobody])?;
        Ok(())
    }

    /// What the hero's component answers when asked about `name`.
    fn holds(&mut self, asked: &str, name: &str) -> Made<Value> {
        let name = self.named(name)?;
        let said = self.on(HERO, asked, &[name])?;
        Ok(said.ok_or("no answer")?)
    }

    fn attack_is(&mut self, value: f64) -> Outcome {
        let attack = self.holds("get_attribute", "Attack")?;
        let equal = self.put(Kind::Relate(Relation::Equal, DataType::Float))?;
        let wanted = visual::graph::Float::new(value).ok_or("not a number")?;
        let wanted = self.literal(Literal::Float(wanted))?;
        let session = self
            .fixture
            .authoring
            .session(self.graph)
            .ok_or("no body")?;
        let held = session.graph().node(equal).ok_or("no node")?;
        let data =
            |spec: &&visual::graph::PinSpec| matches!(spec.ty, visual::graph::ValueType::Data(_));
        let into: Vec<Pin> = held.inputs().iter().filter(data).map(|s| s.pin).collect();
        let out = held.outputs().iter().find(data).map(|s| s.pin);
        for (from, to) in [attack, wanted].into_iter().zip(into) {
            self.wire(from, (equal, to))?;
        }
        let out = out.ok_or("no answer")?;
        self.either((equal, out), "ATTACK SEEN", "ATTACK WRONG")
    }
}
