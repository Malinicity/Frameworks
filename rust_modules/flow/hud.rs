//! What the HUD shows, read from GAS, the run and the rows each time.

use godot::classes::control::SizeFlags;
use godot::classes::{AnimationPlayer, Control, Label};
use godot::global::{godot_error, HorizontalAlignment};
use godot::obj::Inherits;
use godot::prelude::*;

use super::game::GameFlow;
use super::panels;
use crate::modules::combat::asc::Asc;
use crate::modules::combat::data::play_rule;
use crate::modules::combat::ranks;
use crate::modules::loadout::{self, Kind};

/// The translation key of a spell row.
fn spell_key(row: &str) -> String {
    ["ABILITY_", &row.to_uppercase()].concat()
}

/// The translation key of a passive row.
fn passive_key(row: &str) -> String {
    ["PASSIVE_", &row.to_uppercase()].concat()
}

/// A widget record `horizontal center` only compiles to a size flag, so the
/// text of each label marked with it is centred here.
pub fn centre_captions(screen: &Gd<Control>) {
    let labels = screen.find_children_ex("*").type_("Label").owned(false).done();
    for node in labels.iter_shared() {
        let Ok(mut label) = node.try_cast::<Label>() else {
            continue;
        };
        if label.get_h_size_flags() == SizeFlags::SHRINK_CENTER {
            label.set_horizontal_alignment(HorizontalAlignment::CENTER);
        }
    }
}

/// The key a screen lists a spell or a passive row by.
pub fn skill_key(row: &str) -> String {
    match loadout::kind(row) {
        Some(Kind::Passive) => passive_key(row),
        _ => spell_key(row),
    }
}

/// How many active and passive slots there are, from the `PlayRule` row.
pub fn slot_counts() -> Option<(usize, usize)> {
    let rule = play_rule()?;
    let actives = usize::try_from(rule.active_slots).ok()?;
    let passives = usize::try_from(rule.passive_slots).ok()?;
    if actives == 0 || passives == 0 {
        godot_error!("hud: PlayRule has no ActiveSlots or PassiveSlots");
        return None;
    }
    Some((actives, passives))
}

fn text(value: &str) -> Variant {
    GString::from(value).to_variant()
}

impl GameFlow {
    /// What was refused or done, for the log only: the game shows no status line.
    pub fn status(&mut self, key: &str) {
        godot_print!("status: {key}");
    }

    /// A node of the HUD screen, by name.
    fn hud_part<T: Inherits<Node>>(&self, name: &str) -> Option<Gd<T>> {
        let part = self
            .screens
            .as_ref()
            .and_then(|screens| screens.hud.find_child_ex(name).owned(false).done())
            .and_then(|node| node.try_cast::<T>().ok());
        if part.is_none() {
            godot_error!("hud: no node {name}");
        }
        part
    }

    /// The message of a level reached; its timer hides it again.
    pub fn show_level(&mut self, level: i64) {
        if let Some(mut number) = self.hud_part::<Label>("LevelUpNumber") {
            number.set_text(&format!("Level {level}"));
        }
        self.show_level_message(true);
        self.grow_level_message();
        if let Some(timer) = self.level_timer.as_mut() {
            timer.start();
        }
    }

    /// The message scales in from its centre. The clip is in the HUD scene;
    /// the message is a widget control made when the game runs, so the player
    /// is pointed at it here.
    fn grow_level_message(&self) {
        let (Some(mut message), Some(mut motion)) = (
            self.hud_part::<Control>("LevelUp"),
            self.hud_part::<AnimationPlayer>("LevelMotion"),
        ) else {
            return;
        };
        let centre = message.get_size() * 0.5;
        message.set_pivot_offset(centre);
        let target = motion.get_path_to(&message);
        motion.stop();
        motion.set_root_node(&target);
        motion.play_ex().name("message").done();
        motion.advance(0.0);
    }

    pub fn show_level_message(&self, shown: bool) {
        if let Some(mut message) = self.hud_part::<Control>("LevelUp") {
            message.set_visible(shown);
        }
    }

    pub fn refresh_hud(&mut self) {
        let Some((player, _)) = self.actor() else {
            return;
        };
        let Some(session) = self.session.clone() else {
            return;
        };
        let asc = player.get_node_or_null("ASC").map(Asc);
        let held = session.bind();
        let (Some(run), Some(asc), Some(screens), Some((actives, passives))) = (
            held.run.as_ref(),
            asc,
            self.screens.as_mut(),
            slot_counts(),
        ) else {
            return;
        };
        let Some((attribute_points, spell_points)) = panels::points(&asc) else {
            return;
        };
        let hud = &mut screens.hud;
        let vitals = ["Health", "MaxHealth", "Mana", "MaxMana"]
            .map(|name| asc.attribute(name).floor().to_variant());
        hud.call("set_vitals", &vitals);
        // Level and experience are GAS's; the next level's row is the goal. As
        // Unreal, the bar holds what was gained within the level.
        let level = asc.attribute("Level") as i64;
        let xp = asc.attribute("Experience") as i64;
        let floor = loadout::xp_at(level);
        let next = loadout::xp_after(level, xp);
        // Past the end of the highest level the bar stays full.
        let gained = (xp - floor).min(next - floor);
        let numbers = [level, gained, next - floor, attribute_points, spell_points]
            .map(|value| value.to_variant());
        hud.call("set_progress", &numbers);
        for (slot, number) in (0..actives).zip(1_i64..) {
            let (name, cooldown) = match run.active_slot(slot) {
                Some(row) => (spell_key(row), asc.cooldown_remaining(row)),
                None => ("HUD_SLOT_EMPTY".to_owned(), 0.0),
            };
            hud.call(
                "set_slot",
                &[number.to_variant(), text(&name), cooldown.to_variant()],
            );
        }
        for (slot, number) in (0..passives).zip(1_i64..) {
            let held = run.passive_slot(slot);
            let name = held.map_or_else(|| "PASSIVE_NONE".to_owned(), passive_key);
            let rank = held.map_or(0, |row| ranks::rank(&asc, row));
            let args = [
                number.to_variant(),
                text(&name),
                i64::from(rank).to_variant(),
            ];
            hud.call("set_passive", &args);
        }
    }
}
