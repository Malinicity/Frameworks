//! The slots of the player, and what the rows allow to learn and to put in them
//! (plan 5.6). Spells and passives are row names; ranks live in GAS and points
//! are derived, so nothing here holds either.

/// The highest level. As Unreal's `FindLevelForXP`, the last `LevelAward` row
/// is no level: it is only where the bar of the highest one ends.
pub fn max_level() -> i64 {
    crate::data::level_award::names().len().saturating_sub(1) as i64
}

/// The level a total of experience reaches, by the `LevelAward` rows.
pub fn level_for(xp: i64) -> i64 {
    let reached: i64 = crate::data::level_award::names()
        .iter()
        .filter_map(|name| crate::data::level_award::row(name))
        .take_while(|row| row.xp <= xp)
        .map(|_| 1)
        .sum();
    reached.min(max_level())
}

/// The total of experience `level` began at.
pub fn xp_at(level: i64) -> i64 {
    usize::try_from(level - 1)
        .ok()
        .and_then(|index| crate::data::level_award::names().get(index))
        .and_then(|name| crate::data::level_award::row(name))
        .map_or(0, |row| row.xp)
}

/// The total of experience the level after `level` asks, or where the bar of
/// the highest level ends.
pub fn xp_after(level: i64, xp: i64) -> i64 {
    usize::try_from(level)
        .ok()
        .and_then(|index| crate::data::level_award::names().get(index))
        .and_then(|name| crate::data::level_award::row(name))
        .map_or(xp, |row| row.xp)
}

/// `(attribute, spell)` points the `LevelAward` rows give up to `level`.
pub fn earned(level: i64) -> (i64, i64) {
    usize::try_from(level)
        .into_iter()
        .flat_map(|rows| crate::data::level_award::names().iter().take(rows))
        .filter_map(|name| crate::data::level_award::row(name))
        .fold((0, 0), |(attributes, spells), row| {
            (
                attributes + row.attribute_award,
                spells + row.spell_award,
            )
        })
}

/// Attribute points spent: the raises of the bases over their first values.
pub fn attribute_spent(raised: f64, gain: f64, cost: f64) -> i64 {
    (raised / gain * cost).round() as i64
}

/// Spell points spent by `(held, free)` ranks.
pub fn spell_spent(ranks: impl Iterator<Item = (u8, u8)>, cost: i64) -> i64 {
    ranks
        .map(|(held, free)| i64::from(held.saturating_sub(free)))
        .sum::<i64>()
        .saturating_mul(cost)
}

/// A `Spell` row of the player: offensive or passive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Spell,
    Passive,
}

/// Why a command of a menu is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoPoints,
    LevelTooLow,
    RankCap,
    NotLearned,
    BadSlot,
    Duplicate,
}

pub fn kind(row: &str) -> Option<Kind> {
    match crate::data::spell::row(row)?.kind.as_str() {
        "Offensive" => Some(Kind::Spell),
        "Passive" => Some(Kind::Passive),
        _ => None,
    }
}

fn of_kind(wanted: Kind) -> impl Iterator<Item = &'static str> {
    crate::data::spell::names()
        .iter()
        .copied()
        .filter(move |name| kind(name) == Some(wanted))
}

/// The offensive spells, in row order.
pub fn spells() -> impl Iterator<Item = &'static str> {
    of_kind(Kind::Spell)
}

/// The skill list of the screens: the spells, then the passives.
pub fn skills() -> impl Iterator<Item = &'static str> {
    spells().chain(of_kind(Kind::Passive))
}

/// The level each rank of `row` needs, rank 1 first. A point after the first
/// asks no further level; there are as many ranks as points can ever buy.
pub fn gates(row: &str) -> Vec<i64> {
    let Some(found) = kind(row).and_then(|_| crate::data::spell::row(row)) else {
        return Vec::new();
    };
    let ranks = earned(max_level()).1 + i64::from(start_rank(row));
    let Ok(ranks) = usize::try_from(ranks) else {
        return Vec::new();
    };
    vec![found.level_requirement; ranks]
}

/// The rank of `row` a new game gives for free: a spell with a start slot.
pub fn start_rank(row: &str) -> u8 {
    u8::from(crate::data::spell::row(row).is_some_and(|spell| !spell.start_slot.is_empty()))
}

/// The rank that follows `held`, for a player of `level` with `free` spell
/// points; `gates` are the levels of the ranks.
pub fn next_rank(gates: &[i64], held: u8, level: i64, free: i64, cost: i64) -> Result<u8, Refusal> {
    let needed = gates.get(usize::from(held)).ok_or(Refusal::RankCap)?;
    if level < *needed {
        return Err(Refusal::LevelTooLow);
    }
    if free < cost {
        return Err(Refusal::NoPoints);
    }
    held.checked_add(1).ok_or(Refusal::RankCap)
}

/// The active slots in their order: the name a `Spell` row gives a start slot
/// by, and the input action that casts it. The keys come first, as a save keys
/// its slots by place.
pub const ACTIVE: [(&str, &str); 6] = [
    ("1", "slot_1"),
    ("2", "slot_2"),
    ("3", "slot_3"),
    ("4", "slot_4"),
    ("LMB", "primary_click"),
    ("RMB", "secondary_click"),
];

/// The places of the two mouse buttons in `ACTIVE`.
pub const PRIMARY: usize = 4;
pub const SECONDARY: usize = 5;

/// What the equipped slots hold, by row name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slots {
    pub active: Vec<Option<String>>,
    pub passive: Vec<Option<String>>,
}

impl Slots {
    pub fn empty(active: usize, passive: usize) -> Self {
        Self {
            active: vec![None; active],
            passive: vec![None; passive],
        }
    }

    /// Puts `row` in the slot `index` of its kind.
    pub fn put(&mut self, kind: Kind, index: usize, row: &str) -> Result<(), Refusal> {
        let slots = match kind {
            Kind::Spell => &mut self.active,
            Kind::Passive => &mut self.passive,
        };
        if index >= slots.len() {
            return Err(Refusal::BadSlot);
        }
        // A spell moves between slots, and takes the place of what was there.
        for (other, held) in slots.iter_mut().enumerate() {
            if other == index {
                *held = Some(row.to_owned());
            } else if held.as_deref() == Some(row) {
                *held = None;
            }
        }
        Ok(())
    }

    /// The free spells of a new game, each in the slot its row names.
    pub fn fill<'a>(&mut self, spells: impl Iterator<Item = &'a str>) -> Result<(), Refusal> {
        for row in spells {
            let spell = crate::data::spell::row(row).ok_or(Refusal::BadSlot)?;
            let place = ACTIVE
                .iter()
                .position(|(name, _)| *name == spell.start_slot)
                .ok_or(Refusal::BadSlot)?;
            self.put(Kind::Spell, place, row)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
