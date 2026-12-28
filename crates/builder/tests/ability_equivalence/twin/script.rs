//! The script of the local game, frame by frame, and what it checks: values of
//! the graph side, so that two sides that both do nothing do not pass.

use super::{FAR, FOE, HERO, INPUT, SIDES, Side, Twin, read, say};
use gas_core::world::World;
use gas_godot::{library, with_world};
use godot::prelude::*;

impl Twin {
    /// An attribute of an actor of the graph side, now.
    pub(super) fn now(&self, role: usize, name: &str) -> f64 {
        let held = self.sides.first().and_then(|side| side.entity(role));
        let id = library().and_then(|library| library.attribute_id(name));
        let found = held.zip(id).map(|(who, id)| {
            let read = with_world(|world| world.attributes(who)?.current(id));
            match read {
                Ok(Some(value)) => value,
                _ => f64::NAN,
            }
        });
        match found {
            Some(value) => value,
            None => f64::NAN,
        }
    }

    pub(super) fn check(&mut self, name: &str, role: usize, attribute: &str, expected: f64) {
        let found = self.now(role, attribute);
        let holds = (found - expected).abs() < 1e-9;
        if !holds {
            say(&format!("{name}: {attribute} is {found}, not {expected}"));
        }
        self.note(name, holds);
    }

    /// How often the graph side's hero was told `words` since the last part.
    pub(super) fn heard(&self, words: &str) -> usize {
        let from = self.marks.first().and_then(|held| held.first()).copied();
        let Some((lines, from)) = self
            .sides
            .first()
            .and_then(|side| side.lines.first())
            .zip(from)
        else {
            return 0;
        };
        let lines = lines.borrow();
        let held = lines.iter().skip(from);
        held.filter(|line| line.contains(words)).count()
    }

    pub(super) fn count(&mut self, name: &str, words: &str, expected: usize) {
        let found = self.heard(words);
        if found != expected {
            say(&format!(
                "{name}: {words} heard {found} times, not {expected}"
            ));
        }
        self.note(name, found == expected);
    }

    /// Both sides read the same, actor by actor, and compare what each was told
    /// since the last part.
    pub(super) fn close(&mut self, part: &str) {
        let readings = |world: &mut World, side: &Side, role: usize| {
            let Some(who) = side.entity(role) else {
                return String::from("no actor");
            };
            read(world, who)
        };
        for side in &self.sides {
            for role in [HERO, FOE, FAR] {
                if let Ok(line) = with_world(|world| readings(world, side, role)) {
                    side.told(role, line);
                }
            }
        }
        let mut same = self.sides.len() == 2;
        let mut told = 0;
        for role in [HERO, FOE, FAR] {
            let mut parts = Vec::new();
            for (at, side) in self.sides.iter().enumerate() {
                let Some(lines) = side.lines.get(role) else {
                    continue;
                };
                let lines = lines.borrow();
                let from = self.marks.get(at).and_then(|held| held.get(role)).copied();
                let since: Vec<String> = match from {
                    Some(from) => lines.iter().skip(from).cloned().collect(),
                    None => Vec::new(),
                };
                if let Some(mark) = self.marks.get_mut(at).and_then(|held| held.get_mut(role)) {
                    *mark = lines.len();
                }
                parts.push(since);
            }
            let equal = parts.first() == parts.get(1);
            // The reading alone says that nothing happened to this actor.
            told += parts.first().map_or(0, |held| held.len().saturating_sub(1));
            if !equal {
                for (side, lines) in SIDES.iter().zip(&parts) {
                    say(&format!("--- {part}, {side}, actor {role}"));
                    for line in lines {
                        say(line);
                    }
                }
            }
            same &= equal;
        }
        self.note(&["same ", part].concat(), same && told > 0);
    }

    pub(super) fn script(&mut self, frame: u32) {
        match frame {
            1 => {
                self.grant("Strike");
                self.send("Event.Strike", FOE);
                self.check("attack_hurts", FOE, "Health", 90.0);
                self.check("attack_pays", HERO, "Mana", 40.0);
            }
            3 => {
                self.close("attack");
                self.activate_on("Strike", FOE);
                self.count("cooldown_refuses", "OnCooldown", 2);
            }
            15 => {
                self.mana(5.0);
                self.activate_on("Strike", FOE);
                self.count("cost_refuses", "InsufficientResources", 2);
                self.mana(50.0);
            }
            16 => {
                self.close("cost and cooldown");
                self.activate("Strike");
                self.count("no_target_is_refused", "MissingTarget", 2);
                self.tag(FOE, "State.Immune", true);
                self.activate_on("Strike", FOE);
                self.count("immune_target_is_cancelled", "cancelled true", 1);
                self.check("immune_target_is_unhurt", FOE, "Health", 90.0);
                self.check("rejection_takes_nothing", HERO, "Mana", 50.0);
                self.tag(FOE, "State.Immune", false);
            }
            18 => {
                self.close("target rejection");
                self.grant("Heal");
                self.activate("Heal");
                self.check("heal_heals", HERO, "Health", 115.0);
                self.check("heal_pays", HERO, "Mana", 45.0);
            }
            19 => {
                self.close("heal");
                self.grant("Rouse");
                self.activate_on("Rouse", FOE);
                self.check("buff_raises", HERO, "Power", 15.0);
                self.check("debuff_lowers", FOE, "Power", 7.0);
            }
            30 => {
                self.check("buff_ends", HERO, "Power", 10.0);
                self.check("debuff_ends", FOE, "Power", 10.0);
                self.close("buff and debuff");
                self.grant("Pulse");
                self.activate("Pulse");
                self.activate("Pulse");
                self.turn();
                self.activate("Pulse");
                self.turn();
                self.activate("Pulse");
                self.count("turn_cooldown_refuses", "OnCooldown", 4);
                self.count("turn_cooldown_ends", "Pulse: Ok", 2);
            }
            31 => {
                self.close("turns");
                self.grant("Sweep");
                self.activate("Sweep");
            }
            33 => {
                self.check("area_hurts_the_near", FOE, "Health", 80.0);
                self.check("area_hurts_the_far", FAR, "Health", 90.0);
                self.close("area");
                self.grant("Charge");
                self.activate("Charge");
            }
            40 => {
                self.check("charge_lands", HERO, "Health", 120.0);
                self.count("charge_adds_its_cue_twice", "cue Add Cue.Aura", 2);
                self.count("charge_removes_both", "cue Remove Cue.Aura", 2);
                self.close("latent task and looping cue");
                self.activate("Charge");
            }
            41 => {
                self.each("cancel", |world, side| match side.entity(HERO) {
                    Some(hero) => {
                        world.cancel_all_abilities(hero);
                        String::from("asked")
                    }
                    None => String::from("no hero"),
                });
            }
            50 => {
                self.check("cancelled_does_no_damage", HERO, "Health", 120.0);
                self.count("cancel_removes_the_cue", "cue Remove Cue.Aura", 1);
                self.close("cancellation");
                self.grant("Aura");
            }
            57 => self.remove("Aura"),
            62 => {
                let health = self.now(HERO, "Health");
                self.note("passive_regenerates", health > 121.0);
                self.count("passive_ends_with_its_grant", "ended Aura", 1);
                self.close("passive");
                self.grant("Welcome");
                self.count("granted_ability_runs", "ended Welcome", 1);
            }
            63 => {
                self.close("granted");
                self.grant("Sentry");
                self.each("bind", |world, side| match side.handles.get("Sentry") {
                    Some(handle) => {
                        format!("{}", world.bind_ability_input(*handle, INPUT, false))
                    }
                    None => String::from("not granted"),
                });
                self.activate("Sentry");
            }
            64 => self.tag(HERO, "State.Marked", true),
            65 => self.effect("Buff"),
            72 => self.each("press", |world, side| match side.entity(HERO) {
                Some(hero) => {
                    world.press(hero, INPUT);
                    String::from("pressed")
                }
                None => String::from("no hero"),
            }),
            73 => self.each("release", |world, side| match side.entity(HERO) {
                Some(hero) => {
                    world.release(hero, INPUT);
                    String::from("released")
                }
                None => String::from("no hero"),
            }),
            74 => self.each("no", |world, side| match side.entity(HERO) {
                Some(hero) => {
                    world.cancel_input(hero);
                    String::from("declined")
                }
                None => String::from("no hero"),
            }),
            75 => {
                self.count("waits_all_answered", "Regen", 5);
                self.count("declined_heals", "decided false", 1);
                self.count("waits_end", "ended Sentry", 1);
                self.close("waits and declined confirmation");
                self.activate("Charge");
            }
            77 => self.remove("Charge"),
            85 => {
                self.count("removal_stops_the_cue", "cue Remove Cue.Aura", 1);
                self.count("removal_ends_the_run", "ended Charge", 1);
                self.close("teardown");
                say(if self.failed { "FAILED" } else { "PASSED" });
                self.base().get_tree().quit();
            }
            _ => {}
        }
    }
}
