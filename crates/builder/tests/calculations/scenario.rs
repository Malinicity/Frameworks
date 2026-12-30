//! What the hero does to the foe, and what each of them then reads.

use crate::author::{Arg, Author, COMPONENT, Value};
use crate::support::Outcome;

/// Apply `effect` of the hero to the foe.
fn hits(
    author: &mut Author<'_>,
    (hero, foe): (Value, Value),
    effect: &'static str,
    level: f64,
) -> Outcome {
    let args = [Arg::Node(foe), Arg::Name(effect), Arg::Number(level)];
    author.call((COMPONENT, "apply_effect_to"), hero, &args)?;
    Ok(())
}

pub fn body(author: &mut Author<'_>) -> Outcome {
    author.says("START")?;
    let hero = author.find(COMPONENT, "Hero/AbilitySystemComponent")?;
    let foe = author.find(COMPONENT, "Foe/AbilitySystemComponent")?;
    let both = (hero, foe);
    // Armor 5 - Attack 10 * level 2 - the 3 of a caller that brings nothing.
    hits(author, both, "Strike", 2.0)?;
    author.reads(foe, "Health", 82.0)?;
    author.says("struck by level, both sides and the default")?;
    // 2 * Attack 10 + 1 more Attack while it lasts.
    author.apply(hero, "Buff", true)?;
    author.reads(hero, "Attack", 31.0)?;
    author.says("rallied by coefficient and amount")?;
    hits(author, both, "Strike", 1.0)?;
    author.reads(foe, "Health", 53.0)?;
    author.reads(hero, "Health", 100.0)?;
    author.says("the attack of the source")?;
    hits(author, both, "Drain", 1.0)?;
    hits(author, both, "Drain", 1.0)?;
    author.removes(hero, "Buff")?;
    author.reads(hero, "Attack", 10.0)?;
    // It ticks each second for two and a half.
    author.wait(1.5)?;
    author.reads(foe, "Health", 22.0)?;
    author.reads(foe, "Mana", 25.0)?;
    author.says("two stacks taken with the attack the source had")?;
    author.wait(1.5)?;
    author.reads(foe, "Health", -9.0)?;
    author.reads(foe, "Mana", 12.5)?;
    author.says("half the mana the target had then")?;
    // 5 health and a mark; the mark is then read, and costs 10 more.
    hits(author, both, "Blow", 1.0)?;
    author.reads(foe, "Health", -14.0)?;
    hits(author, both, "Blow", 1.0)?;
    author.reads(foe, "Health", -29.0)?;
    author.says("a tag read, a roll drawn and an effect asked for")?;
    // A function that faults refuses the application and changes nothing.
    author.apply(hero, "Broken", false)?;
    author.reads(hero, "Health", 100.0)?;
    author.says("a faulting function refused it")?;
    author.says("DONE")
}
