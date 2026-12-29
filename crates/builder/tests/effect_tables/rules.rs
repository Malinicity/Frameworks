//! What effects of the tables do to abilities that run or are asked for, to the
//! stacks of two sources and to the ticks of a period, with the two graph
//! abilities those checks cancel.

use super::author::{Arg, Author, COMPONENT, Value};
use super::slash;
use super::support::{Fixture, Outcome};
use super::tables::seconds;
use visual::graph::{AbilityEvent, AbilityNode, Kind, Literal, Pin};

pub const SAID: &[&str] = &[
    "START",
    "block refused the ability and nothing was spent",
    "block left the others alone",
    "the ability runs once the block is gone",
    "channel started",
    "hum started",
    "channel cancelled",
    "cancel applied",
    "hum finished",
    "hum ended",
    "the other ability was not cancelled",
    "one source stopped at its limit",
    "each source holds its own stacks",
    "refreshing kept the period and the duration started again",
    "refreshed duration ran out",
    "resetting delayed the tick",
    "reset period ticked again",
    "resetting kept the duration",
    "DONE",
];

/// An ability that waits two seconds, and says how it got to its end. `name`
/// is `Channel`, which a tag of melee picks, or `Hum`, which none does.
fn waits(fixture: &mut Fixture, name: &str, words: [&str; 4]) -> Outcome {
    let [started, finished, cancelled, ended] = words;
    let (_, function) = slash::class(fixture, name)?;
    let graph = function.graph;
    let mut body = slash::Body { fixture, graph };
    let activated = body.node(AbilityNode::On(AbilityEvent::Activated))?;
    let at = body.says((activated, Pin::Next), started)?;
    let delay = body.fixture.place_in(graph, Kind::Delay)?;
    let held = body.literal(seconds(2.0))?;
    body.wire(held, (delay, Pin::Seconds))?;
    body.wire(at, (delay, Pin::Enter))?;
    body.says((delay, Pin::Completed), finished)?;
    let end = body.node(AbilityNode::On(AbilityEvent::Ended))?;
    let how = body.fixture.place_in(graph, Kind::Branch)?;
    body.wire((end, Pin::Slot(0)), (how, Pin::Condition))?;
    body.wire((end, Pin::Next), (how, Pin::Enter))?;
    body.says((how, Pin::True), cancelled)?;
    body.says((how, Pin::False), ended)?;
    Ok(())
}

pub fn waiting(fixture: &mut Fixture) -> Outcome {
    let channel = [
        "channel started",
        "channel finished",
        "channel cancelled",
        "channel ended",
    ];
    waits(fixture, "Channel", channel)?;
    let hum = ["hum started", "hum finished", "hum cancelled", "hum ended"];
    waits(fixture, "Hum", hum)
}

pub fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let hero = author.find(COMPONENT, "Hero/AbilitySystemComponent")?;
    let foe = author.find(COMPONENT, "Foe/AbilitySystemComponent")?;
    blocks(author, hero)?;
    cancels(author, hero)?;
    by_source(author, hero, foe)?;
    refreshing(author, hero)?;
    resetting(author, hero)?;
    author.says("DONE")
}

fn activates(author: &mut Author<'_>, hero: Value, ability: &'static str, ran: bool) -> Outcome {
    author.holds(hero, "try_activate_ability", ability, ran)
}

/// `Smite` pays 10 of `Mana`, takes a cooldown and takes 10 of `Health`.
fn blocks(author: &mut Author<'_>, hero: Value) -> Outcome {
    for ability in ["Smite", "Hasten"] {
        author.holds(hero, "grant_ability", ability, true)?;
    }
    author.apply(hero, "Silence", true)?;
    activates(author, hero, "Smite", false)?;
    author.reads(hero, "Mana", 50.0)?;
    author.reads(hero, "Health", 100.0)?;
    author.holds(hero, "has_tag", "Cooldown.Smite", false)?;
    author.says("block refused the ability and nothing was spent")?;
    activates(author, hero, "Hasten", true)?;
    author.says("block left the others alone")?;
    author.removes(hero, "Silence")?;
    activates(author, hero, "Smite", true)?;
    author.reads(hero, "Mana", 40.0)?;
    author.reads(hero, "Health", 90.0)?;
    author.holds(hero, "has_tag", "Cooldown.Smite", true)?;
    author.says("the ability runs once the block is gone")
}

fn cancels(author: &mut Author<'_>, hero: Value) -> Outcome {
    for ability in ["Channel", "Hum"] {
        author.holds(hero, "grant_ability", ability, true)?;
        activates(author, hero, ability, true)?;
    }
    author.wait(0.5)?;
    author.apply(hero, "Interrupt", true)?;
    author.says("cancel applied")?;
    author.wait(2.5)?;
    author.says("the other ability was not cancelled")
}

/// `Bleed` adds 1 to `Attack` for each stack and holds two from one source.
fn by_source(author: &mut Author<'_>, hero: Value, foe: Value) -> Outcome {
    // Take away what `Hasten` added while the block was tried.
    author.removes(hero, "Timed")?;
    author.reads(hero, "Attack", 10.0)?;
    for _ in 0..3 {
        author.apply(hero, "Bleed", true)?;
    }
    author.reads(hero, "Attack", 12.0)?;
    author.says("one source stopped at its limit")?;
    for stacked in [13.0, 14.0, 14.0] {
        let args = [Arg::Node(hero), Arg::Name("Bleed"), Arg::Number(1.0)];
        let said = author.call((COMPONENT, "apply_effect_to"), foe, &args)?;
        author.only(said, Pin::True)?;
        author.reads(hero, "Attack", stacked)?;
    }
    let held = author.call((COMPONENT, "remove_effect"), hero, &[Arg::Name("Bleed")])?;
    author.equals(held, Literal::Integer(2), visual::graph::DataType::Integer)?;
    author.reads(hero, "Attack", 10.0)?;
    author.says("each source holds its own stacks")
}

/// `Drip` takes 1 of `Focus` each second for three; applying it again starts
/// its duration over and leaves its period where it was.
fn refreshing(author: &mut Author<'_>, hero: Value) -> Outcome {
    author.apply(hero, "Drip", true)?;
    author.wait(2.5)?;
    author.reads(hero, "Focus", 48.0)?;
    author.apply(hero, "Drip", true)?;
    // The tick of the third second: a period that had started over waits more.
    author.wait(0.75)?;
    author.reads(hero, "Focus", 47.0)?;
    author.wait(2.0)?;
    author.reads(hero, "Focus", 45.0)?;
    author.holds(hero, "has_effect", "Drip", true)?;
    author.says("refreshing kept the period and the duration started again")?;
    author.wait(0.5)?;
    author.holds(hero, "has_effect", "Drip", false)?;
    author.reads(hero, "Focus", 45.0)?;
    author.says("refreshed duration ran out")
}

/// `Drop` is `Drip` whose period starts over and whose duration does not.
fn resetting(author: &mut Author<'_>, hero: Value) -> Outcome {
    author.apply(hero, "Drop", true)?;
    author.wait(1.5)?;
    author.reads(hero, "Focus", 44.0)?;
    author.apply(hero, "Drop", true)?;
    // Past the second second, where the tick was before the period started over.
    author.wait(0.75)?;
    author.reads(hero, "Focus", 44.0)?;
    author.says("resetting delayed the tick")?;
    author.wait(0.5)?;
    author.reads(hero, "Focus", 43.0)?;
    author.says("reset period ticked again")?;
    author.wait(0.5)?;
    author.holds(hero, "has_effect", "Drop", false)?;
    author.reads(hero, "Focus", 43.0)?;
    author.says("resetting kept the duration")
}
