//! Pure functions that the tables of the rules name, and those tables: `strike`
//! and `rally` give the amount of a change, `drain` writes two attributes each
//! time its effect executes.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::tables::{add, seconds, text};
use visual::authoring::{Authoring, Refactor};
use visual::graph::{Kind, Literal, NodeId, Pin, ValueType};
use visual::semantic::Purity;

type Value = (NodeId, Pin);

/// The body of one pure function.
pub struct Body<'f> {
    fixture: &'f mut Fixture,
    pub function: Function,
}

impl<'f> Body<'f> {
    /// A pure function of numbers, each input with what it is worth when
    /// nothing is brought for it.
    pub fn pure(
        fixture: &'f mut Fixture,
        name: &str,
        inputs: &[(&str, f64)],
        outputs: &[&str],
    ) -> Made<Self> {
        let inputs = inputs.iter().map(|(n, value)| port(n, seconds(*value)));
        let outputs = outputs.iter().map(|n| port(n, seconds(0.0)));
        let mut function = fixture.function(name, inputs.collect(), outputs.collect())?;
        fixture.returns(&mut function)?;
        let ret = function.ret.ok_or("no return")?;
        fixture.connect_in(
            function.graph,
            (function.entry, Pin::Next),
            (ret, Pin::Enter),
        )?;
        fixture.commit(&Refactor::SetPurity {
            id: function.id,
            purity: Purity::Pure,
        })?;
        Ok(Self { fixture, function })
    }

    pub fn input(&self, at: usize) -> Made<Value> {
        let pin = self.fixture.port_of(self.function.id, true, at)?;
        Ok((self.function.entry, pin))
    }

    pub fn number(&mut self, value: f64) -> Made<Value> {
        let node = self
            .fixture
            .literal_in(self.function.graph, seconds(value))?;
        Ok((node, Pin::Value))
    }

    /// The answer of an operator over two numbers.
    pub fn of(&mut self, operator: Kind, a: Value, b: Value) -> Made<Value> {
        let graph = self.function.graph;
        let node = self.fixture.place_in(graph, operator)?;
        let session = self.fixture.authoring.session(graph).ok_or("no body")?;
        let held = session.graph().node(node).ok_or("no node")?;
        let data = |pins: &[visual::graph::PinSpec]| -> Vec<Pin> {
            let data = pins.iter().filter(|s| matches!(s.ty, ValueType::Data(_)));
            data.map(|spec| spec.pin).collect()
        };
        let (takes, gives) = (data(held.inputs()), data(held.outputs()));
        for (from, pin) in [a, b].into_iter().zip(takes) {
            self.fixture.connect_in(graph, from, (node, pin))?;
        }
        Ok((node, *gives.first().ok_or("no answer")?))
    }

    pub fn gives(&mut self, values: &[Value]) -> Outcome {
        let ret = self.function.ret.ok_or("no return")?;
        for (at, value) in values.iter().enumerate() {
            let pin = self.fixture.port_of(self.function.id, false, at)?;
            self.fixture
                .connect_in(self.function.graph, *value, (ret, pin))?;
        }
        Ok(())
    }
}

/// `strike`, `rally`, `drain` and `broken`.
pub fn functions(fixture: &mut Fixture) -> Outcome {
    // Armor - Attack * Level - Bonus.
    let inputs = [
        ("Level", 0.0),
        ("Source_Attack", 0.0),
        ("Target_Armor", 0.0),
        ("Caller_Damage_Bonus", 3.0),
    ];
    let mut strike = Body::pure(fixture, "strike", &inputs, &["amount"])?;
    let (level, attack) = (strike.input(0)?, strike.input(1)?);
    let (armor, bonus) = (strike.input(2)?, strike.input(3)?);
    let blow = strike.of(Kind::Multiply, attack, level)?;
    let through = strike.of(Kind::Subtract, armor, blow)?;
    let all = strike.of(Kind::Subtract, through, bonus)?;
    strike.gives(&[all])?;
    let mut rally = Body::pure(fixture, "rally", &[("Source_Attack", 0.0)], &["amount"])?;
    let attack = rally.input(0)?;
    rally.gives(&[attack])?;
    // For each stack takes half the Attack of the source in health, and half the
    // mana the target has at that moment, once.
    let inputs = [
        ("Source_Attack", 0.0),
        ("Target_Mana", 0.0),
        ("Stacks", 1.0),
    ];
    let mut drain = Body::pure(fixture, "drain", &inputs, &["Health", "Mana"])?;
    let (attack, mana, stacks) = (drain.input(0)?, drain.input(1)?, drain.input(2)?);
    let half = drain.number(-0.5)?;
    let blow = drain.of(Kind::Multiply, attack, half)?;
    let health = drain.of(Kind::Multiply, blow, stacks)?;
    let again = drain.number(-0.5)?;
    let mana = drain.of(Kind::Multiply, mana, again)?;
    drain.gives(&[health, mana])?;
    // Divides by zero: it has no number to give.
    let mut broken = Body::pure(fixture, "broken", &[("Source_Attack", 0.0)], &["amount"])?;
    let attack = broken.input(0)?;
    let none = broken.number(0.0)?;
    let nothing = broken.of(Kind::Multiply, attack, none)?;
    let amount = broken.of(Kind::Divide, attack, nothing)?;
    broken.gives(&[amount])?;
    tagged(fixture)
}

/// `blow` takes 5 health, 10 more from a target with the tag and 1 more from a
/// source with it, and marks a target that lacks it. Its rolls weigh nothing.
fn tagged(fixture: &mut Fixture) -> Outcome {
    let inputs = [
        ("SourceTag_Damage_Bonus", 0.0),
        ("TargetTag_Damage_Bonus", 0.0),
        ("Roll", 0.0),
        ("Roll_Block", 0.0),
    ];
    let mut blow = Body::pure(fixture, "blow", &inputs, &["Health", "Apply_Marked"])?;
    let (source, target) = (blow.input(0)?, blow.input(1)?);
    let (first, second) = (blow.input(2)?, blow.input(3)?);
    let ten = blow.number(-10.0)?;
    let extra = blow.of(Kind::Multiply, target, ten)?;
    let five = blow.number(-5.0)?;
    let taken = blow.of(Kind::Add, five, extra)?;
    let taken = blow.of(Kind::Subtract, taken, source)?;
    let rolls = blow.of(Kind::Add, first, second)?;
    let zero = blow.number(0.0)?;
    let weightless = blow.of(Kind::Multiply, rolls, zero)?;
    let health = blow.of(Kind::Add, taken, weightless)?;
    let one = blow.number(1.0)?;
    let mark = blow.of(Kind::Subtract, one, target)?;
    blow.gives(&[health, mark])
}

/// What a test changes of the tables before they are declared.
#[derive(Default)]
pub struct Named<'a> {
    pub strike: Option<&'a str>,
    pub drain: Option<&'a str>,
    /// More cells of the row of `Change` that names `strike`.
    pub change: Vec<(&'a str, Literal)>,
    /// More cells of the row of `Effect` that names `drain`.
    pub effect: Vec<(&'a str, Literal)>,
}

/// The document of `authoring` with the rules that name the functions.
pub fn tables(authoring: &Authoring, named: &Named<'_>) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let whole = Literal::Integer;
    let attributes = ["Health", "Mana", "Attack", "Armor"];
    let base = [100.0, 50.0, 10.0, 5.0];
    let attributes: Vec<_> = attributes
        .iter()
        .zip(base)
        .map(|(name, base)| (*name, vec![("Base", seconds(base))]))
        .collect();
    add(
        symbols,
        90_000,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &attributes,
    );
    add(
        symbols,
        90_100,
        "Tag",
        &[("Note", text(""))],
        &[("Damage.Bonus", vec![])],
    );
    let mut drain = vec![
        ("Policy", whole(1)),
        ("Duration", seconds(2.5)),
        ("Period", seconds(1.0)),
        ("Execution", text(named.drain.map_or("drain", |name| name))),
        ("Stacking", whole(2)),
    ];
    drain.retain(|(column, _)| named.effect.iter().all(|(other, _)| other != column));
    drain.extend(named.effect.iter().cloned());
    add(
        symbols,
        90_200,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
            ("Execution", text("")),
            ("Stacking", whole(0)),
        ],
        &[
            ("Strike", vec![]),
            ("Buff", vec![("Policy", whole(2))]),
            ("Drain", drain),
            ("Broken", vec![]),
            ("Blow", vec![("Execution", text("blow"))]),
            (
                "Marked",
                vec![("Policy", whole(2)), ("Grants", text("Damage.Bonus"))],
            ),
        ],
    );
    let mut strike = vec![
        ("Effect", text("Strike")),
        ("Attribute", text("Health")),
        (
            "Calculation",
            text(named.strike.map_or("strike", |name| name)),
        ),
    ];
    strike.extend(named.change.iter().cloned());
    let broken = vec![
        ("Effect", text("Broken")),
        ("Attribute", text("Health")),
        ("Calculation", text("broken")),
    ];
    let rally = vec![
        ("Effect", text("Buff")),
        ("Attribute", text("Attack")),
        ("Calculation", text("rally")),
        ("Coefficient", seconds(2.0)),
        ("Amount", seconds(1.0)),
    ];
    add(
        symbols,
        90_300,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", whole(0)),
            ("Amount", seconds(0.0)),
            ("SourceAttribute", text("")),
            ("Coefficient", seconds(1.0)),
            ("Caller", text("")),
            ("Calculation", text("")),
        ],
        &[("a", strike), ("b", rally), ("c", broken)],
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
