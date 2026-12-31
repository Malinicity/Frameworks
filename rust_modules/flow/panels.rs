//! The spells and attributes screens: what they show, and their commands. GAS
//! takes every change; the free points are what is left of the awards.

use godot::classes::{Button, Control, Node, OptionButton, ProgressBar, RichTextLabel};
use godot::global::godot_error;
use godot::obj::Inherits;
use godot::prelude::*;

use super::game::{GameFlow, State};
use super::hud;
use super::spell_text;
use crate::modules::combat::actor::bases;
use crate::modules::combat::asc::Asc;
use crate::modules::combat::data::{archetype, play_rule};
use crate::modules::combat::ranks;
use crate::modules::loadout::{self, Kind, Refusal, Slots};

/// The control `name` of a screen.
fn control<T: Inherits<Node>>(screen: &Gd<Control>, name: &str) -> Option<Gd<T>> {
    let found = screen
        .find_child_ex(name)
        .owned(false)
        .done()
        .and_then(|node| node.try_cast::<T>().ok());
    if found.is_none() {
        godot_error!("flow: a screen has no control {name}");
    }
    found
}

/// The `(option, key)` of each item of a list: an item shows the key of the row
/// it stands for, so no option is matched with a row by its place.
fn items(screen: &Gd<Control>, name: &str) -> Vec<(i64, String)> {
    control::<OptionButton>(screen, name).map_or_else(Vec::new, |list| {
        (0..list.get_item_count())
            .map(|option| {
                let key = list.get_item_text(option).to_string();
                (i64::from(option), key)
            })
            .collect()
    })
}

/// The spell or passive row listed by `key`.
fn skill_of(key: &str) -> Option<&'static str> {
    let found = loadout::skills().find(|row| hud::skill_key(row) == key);
    if found.is_none() {
        godot_error!("flow: no spell or passive row is listed as {key}");
    }
    found
}

/// The primary attribute listed by `key`.
fn attribute_of<'a>(names: &'a [String], key: &str) -> Option<&'a String> {
    let found = names
        .iter()
        .find(|name| ["ATTR_", &name.to_uppercase()].concat() == key);
    if found.is_none() {
        godot_error!("flow: no primary attribute is listed as {key}");
    }
    found
}

/// The key the list `name` of a screen shows at `option`.
fn key_at(screen: &Gd<Control>, name: &str, option: i64) -> Option<String> {
    items(screen, name)
        .into_iter()
        .find(|(at, _)| *at == option)
        .map(|(_, key)| key)
}

/// The value an attribute starts at: what `InitActor` is given from the
/// archetype row.
fn initial(start: &Dictionary<StringName, f64>, name: &str) -> Option<f64> {
    let found = start.get(&StringName::from(["Caller.Value.", name].concat().as_str()));
    if found.is_none() {
        godot_error!("flow: no archetype starts with an attribute {name}");
    }
    found
}

/// The `(attribute, spell)` points still free: what the level awarded less what
/// the GAS bases and ranks hold. Never stored.
pub fn points(asc: &Asc) -> Option<(i64, i64)> {
    let play = play_rule()?;
    let start = bases(&archetype("Player")?);
    let mut raised = 0.0;
    for name in &play.primary_attributes {
        raised += asc.base_attribute(name) - initial(&start, name)?;
    }
    let held = loadout::skills().map(|row| (ranks::rank(asc, row), loadout::start_rank(row)));
    let (attributes, spells) = loadout::earned(asc.attribute("Level") as i64);
    Some((
        attributes - loadout::attribute_spent(raised, play.attribute_gain, play.attribute_cost),
        spells - loadout::spell_spent(held, play.rank_cost as i64),
    ))
}

/// The buttons of a screen whose name matches `pattern`.
fn buttons(screen: &Gd<Control>, pattern: &str) -> Vec<Gd<Button>> {
    screen
        .find_children_ex(pattern)
        .owned(false)
        .done()
        .iter_shared()
        .filter_map(|node| node.try_cast::<Button>().ok())
        .collect()
}

/// The points left, which keep the "+" buttons up while they last, and the
/// derived values: a `Value_<Attribute>` box names the attribute it shows.
fn show_derived(screen: &Gd<Control>, asc: &Asc, free: i64, can: bool) {
    for mut points in buttons(screen, "PointsText") {
        points.set_text(&free.to_string());
    }
    for mut raise in buttons(screen, "Plus?") {
        raise.set_disabled(!can);
    }
    for mut value in buttons(screen, "Value_*") {
        let name = value.get_name().to_string();
        if let Some(attribute) = name.strip_prefix("Value_") {
            // Truncated, as the Unreal panel shows them.
            value.set_text(&asc.attribute(attribute).trunc().to_string());
        }
    }
}

/// The skin the icon `name` wears.
fn wear(screen: &Gd<Control>, name: &str, skin: &str) {
    if let Some(mut icon) = control::<ProgressBar>(screen, name) {
        icon.set_theme_type_variation(skin);
    }
}

fn selected(screen: &Gd<Control>) -> i64 {
    control::<OptionButton>(screen, "SkillSelect")
        .map_or(-1, |list| i64::from(list.get_selected()))
}

fn say(screen: &Gd<Control>, name: &str, words: &str) {
    if let Some(mut label) = control::<RichTextLabel>(screen, name) {
        spell_text::write(&mut label, words);
    }
}

/// The trees, the picked skill and what is equipped.
fn show_spells(screen: &Gd<Control>, asc: &Asc, slots: &Slots, free: i64, cost: i64) {
    let chosen = selected(screen);
    let level = asc.attribute("Level") as i64;
    let mut picked = None;
    for (option, key) in items(screen, "SkillSelect") {
        let Some(row) = skill_of(&key) else {
            continue;
        };
        let rank = ranks::rank(asc, row);
        let skin = if rank > 0 { key.as_str() } else { "LockedIcon" };
        wear(screen, &format!("Icon{option}"), skin);
        if let Some(mut lock) = control::<Control>(screen, &format!("Lock{option}")) {
            lock.set_visible(rank == 0);
        }
        if let Some(mut pick) = control::<Button>(screen, &format!("Pick{option}")) {
            pick.set_pressed_no_signal(option == chosen);
        }
        if option == chosen {
            picked = Some((row, rank));
        }
    }
    for mut points in buttons(screen, "PointsText") {
        points.set_text(&free.to_string());
    }
    let (mut about, mut next) = (String::new(), String::new());
    let mut can_learn = false;
    if let Some((row, rank)) = picked {
        (about, next) = spell_text::boxes(screen, row, rank, level);
        let gates = loadout::gates(row);
        can_learn = loadout::next_rank(&gates, rank, level, free, cost).is_ok();
    }
    say(screen, "Desc0", &about);
    say(screen, "Desc1", &next);
    if let Some(mut learn) = control::<Button>(screen, "LearnButton") {
        learn.set_disabled(!can_learn);
    }
    if let Some(mut equip) = control::<Button>(screen, "EquipButton") {
        let held = picked.is_some_and(|(_, rank)| rank > 0);
        equip.set_disabled(!held);
        if !held {
            equip.set_pressed_no_signal(false);
        }
    }
    // The icons are `SlotIcon1` to `SlotIcon4`, `SlotIconL` and `SlotIconR`.
    for (row, (name, _)) in slots.active.iter().zip(loadout::ACTIVE) {
        let skin = row
            .as_deref()
            .map_or_else(|| "HUD_SLOT_EMPTY".to_owned(), hud::skill_key);
        let icon = ["SlotIcon", name.trim_end_matches("MB")].concat();
        wear(screen, &icon, &skin);
    }
    for (row, number) in slots.passive.iter().zip(1..) {
        let skin = row
            .as_deref()
            .map_or_else(|| "PASSIVE_NONE".to_owned(), hud::skill_key);
        wear(screen, &format!("PSlotIcon{number}"), &skin);
    }
}

fn refusal(why: Refusal) -> &'static str {
    match why {
        Refusal::NoPoints => "FEEDBACK_NO_POINTS",
        Refusal::LevelTooLow => "FEEDBACK_LEVEL_TOO_LOW",
        _ => "FEEDBACK_INVALID_TARGET",
    }
}

impl GameFlow {
    /// The game keeps running and the panel's HUD button greys.
    pub fn open_panel(&mut self, spells: bool) {
        self.state = State::Panel;
        self.grey_button(spells, true);
        // Nothing is picked nor waiting for a slot when the trees open.
        if let Some(screens) = self.screens.as_ref().filter(|_| spells) {
            if let Some(mut list) = control::<OptionButton>(&screens.spells, "SkillSelect") {
                list.select(-1);
            }
            if let Some(mut equip) = control::<Button>(&screens.spells, "EquipButton") {
                equip.set_pressed_no_signal(false);
            }
        }
        self.fill_panel(spells);
        if let Some(screens) = self.screens.as_mut() {
            let screen = if spells {
                &mut screens.spells
            } else {
                &mut screens.attributes
            };
            screen.call("open", &[]);
        }
    }

    fn player_asc(&self) -> Option<Asc> {
        let (player, _) = self.actor()?;
        player.get_node_or_null("ASC").map(Asc)
    }

    fn fill_panel(&mut self, spells: bool) {
        let (Some(asc), Some(play), Some(session)) =
            (self.player_asc(), play_rule(), self.session.clone())
        else {
            return;
        };
        let (Some((attributes, free)), Some(screens)) = (points(&asc), self.screens.as_mut())
        else {
            return;
        };
        if spells {
            if let Some(run) = session.bind().run.as_ref() {
                show_spells(
                    &screens.spells,
                    &asc,
                    &run.slots,
                    free,
                    play.rank_cost as i64,
                );
            }
        } else {
            for (option, key) in items(&screens.attributes, "AttributeSelect") {
                let Some(name) = attribute_of(&play.primary_attributes, &key) else {
                    continue;
                };
                let value = asc.base_attribute(name);
                screens
                    .attributes
                    .call("set_attribute", &[option.to_variant(), value.to_variant()]);
            }
            let can = attributes as f64 >= play.attribute_cost;
            show_derived(&screens.attributes, &asc, attributes, can);
        }
    }

    /// The spell or passive row the spell list shows at `option`.
    fn listed_skill(&self, option: i64) -> Option<&'static str> {
        let screen = &self.screens.as_ref()?.spells;
        skill_of(&key_at(screen, "SkillSelect", option)?)
    }

    /// Whether a command of a panel is taken now: anywhere, while it is up.
    fn gate(&self) -> bool {
        self.state == State::Panel
    }

    /// A circle of the trees was clicked.
    pub fn pick(&mut self, option: i64) {
        let Some(screens) = self.screens.as_ref().filter(|_| self.gate()) else {
            return;
        };
        if let (Some(mut list), Ok(option)) = (
            control::<OptionButton>(&screens.spells, "SkillSelect"),
            i32::try_from(option),
        ) {
            list.select(option);
        }
        self.fill_panel(true);
    }

    /// An equipped slot was clicked: it takes the picked skill, if Equip waits.
    pub fn place(&mut self, slot: i64, passive: bool) {
        let Some(screens) = self.screens.as_ref().filter(|_| self.gate()) else {
            return;
        };
        let option = selected(&screens.spells);
        let Some(mut equip) = control::<Button>(&screens.spells, "EquipButton") else {
            return;
        };
        if !equip.is_pressed() || option < 0 {
            return;
        }
        let Some(row) = self.listed_skill(option) else {
            return;
        };
        if (loadout::kind(row) == Some(Kind::Passive)) != passive {
            self.status("FEEDBACK_INVALID_TARGET");
            return;
        }
        equip.set_pressed_no_signal(false);
        self.equip(option, slot);
    }

    pub fn learn(&mut self, option: i64) {
        if !self.gate() {
            return;
        }
        let (Some(row), Some(asc), Some(play)) =
            (self.listed_skill(option), self.player_asc(), play_rule())
        else {
            return;
        };
        let Some((_, free)) = points(&asc) else {
            return;
        };
        let next = loadout::next_rank(
            &loadout::gates(row),
            ranks::rank(&asc, row),
            asc.attribute("Level") as i64,
            free,
            play.rank_cost as i64,
        );
        match next {
            Ok(rank) => {
                if ranks::set_rank(&asc, row, rank) {
                    godot_print!("learned: {row} rank {rank}");
                }
            }
            Err(why) => self.status(refusal(why)),
        }
        self.fill_panel(true);
    }

    pub fn equip(&mut self, option: i64, slot: i64) {
        if !self.gate() {
            return;
        }
        let (Some(row), Ok(slot), Some(asc), Some(mut session)) = (
            self.listed_skill(option),
            usize::try_from(slot),
            self.player_asc(),
            self.session.clone(),
        ) else {
            return;
        };
        let Some(kind) = loadout::kind(row) else {
            return;
        };
        let done = if ranks::rank(&asc, row) == 0 {
            Err(Refusal::NotLearned)
        } else {
            session
                .bind_mut()
                .run
                .as_mut()
                .map_or(Err(Refusal::BadSlot), |run| run.slots.put(kind, slot, row))
        };
        if let Err(why) = done {
            self.status(refusal(why));
        }
        self.fill_panel(true);
    }

    /// One raise of an attribute: GAS raises the base, if a point is left.
    pub fn spend(&mut self, option: i64) {
        if !self.gate() {
            return;
        }
        let (Some(asc), Some(play)) = (self.player_asc(), play_rule()) else {
            return;
        };
        let name = self.screens.as_ref().and_then(|screens| {
            let key = key_at(&screens.attributes, "AttributeSelect", option)?;
            attribute_of(&play.primary_attributes, &key)
        });
        let (Some(name), Some((free, _))) = (name, points(&asc)) else {
            return;
        };
        if (free as f64) < play.attribute_cost {
            self.status("FEEDBACK_NO_POINTS");
            return;
        }
        let value = asc.base_attribute(name) + play.attribute_gain;
        let raise = ["Raise", name].concat();
        let caller = ["Caller.Value.", name].concat();
        if !asc.apply_to(&asc, &raise, Some((&caller, value)))
            || asc.base_attribute(name) != value
        {
            godot_error!("flow: {name} was not raised");
            return;
        }
        godot_print!("learned: {name} raised to {value}");
        self.fill_panel(false);
    }
}
