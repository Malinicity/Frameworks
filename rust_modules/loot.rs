//! The drop roll of Unreal's `LootTiers`. The draws are the caller's.

/// One kind of item: it rolls `max` times with `chance` out of 100.
pub struct Tier<'a> {
    pub name: &'a str,
    pub chance: f64,
    pub max: i64,
}

/// The items of one death, in the order of the tiers. `draw` gives one number
/// from 0 to 1; `None` when it gives none.
pub fn roll<'a>(
    tiers: impl IntoIterator<Item = Tier<'a>>,
    mut draw: impl FnMut() -> Option<f64>,
) -> Option<Vec<&'a str>> {
    let mut items = Vec::new();
    for tier in tiers {
        for _ in 0..tier.max {
            // Unreal: `FRandRange(1, 100) < ChanceToSpawn`.
            if 1.0 + draw()? * 99.0 < tier.chance {
                items.push(tier.name);
            }
        }
    }
    Some(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic tiers: no value here is one of the game's.
    fn tiers() -> [Tier<'static>; 2] {
        [
            Tier {
                name: "a",
                chance: 50.0,
                max: 2,
            },
            Tier {
                name: "b",
                chance: 50.0,
                max: 1,
            },
        ]
    }

    #[test]
    fn each_roll_under_the_chance_drops_one() {
        let mut draws = [0.0, 0.9, 0.1].into_iter();
        assert_eq!(roll(tiers(), || draws.next()), Some(vec!["a", "b"]));
        assert_eq!(roll(tiers(), || None), None);
    }
}
