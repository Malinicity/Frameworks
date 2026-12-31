//! The capture of a save and the one way a save is restored (plan 9.1 to 9.3).
//! The files are written, read and deleted by the node `SaveSlots` of the main
//! scene, with the Save, Load and Delete Save nodes.

use godot::classes::{CharacterBody3D, Time};
use godot::global::{godot_error, godot_warn};
use godot::prelude::*;

use super::menu::note;
use super::run::Run;
use super::{hud, panels};
use crate::modules::combat::actor::CombatActor;
use crate::modules::combat::asc::Asc;
use crate::modules::combat::damage;
use crate::modules::combat::data::play_rule;
use crate::modules::combat::ranks;
use crate::modules::combat::session::CombatSession;
use crate::modules::domain_ids::{AnchorId, EncounterId};
use crate::modules::loadout::{self, Kind, Slots};

/// A save that was read and names only what this game has.
struct Record {
    anchor: AnchorId,
    run: Run,
    gas: Vec<u8>,
    random: i64,
}

pub(super) fn saves(session: &Gd<CombatSession>) -> Option<Gd<Node>> {
    let found = session
        .get_parent()
        .and_then(|main| main.get_node_or_null("SaveSlots"));
    if found.is_none() {
        godot_error!("flow: no node SaveSlots");
    }
    found
}

pub(super) fn field<T: FromGodot>(saves: &Gd<Node>, name: &str) -> Option<T> {
    saves.get(name).try_to::<T>().ok()
}

/// Reads a slot into the node and says what it holds, as a translation key.
pub fn read(session: &Gd<CombatSession>, slot: i64) -> &'static str {
    let Some(mut saves) = saves(session) else {
        return "SLOT_CORRUPT";
    };
    let said = saves.call("read", &[slot.to_variant()]).to_string();
    let state = match said.as_str() {
        "SLOT_EMPTY" => return "SLOT_EMPTY",
        "SLOT_USED" => "SLOT_USED",
        "SLOT_RECOVERED" => "SLOT_RECOVERED",
        _ => return "SLOT_CORRUPT",
    };
    let version = field::<i64>(&saves, "content_version");
    let held = field::<i64>(&saves, "record_slot");
    if held != Some(slot) || version != play_rule().map(|play| play.content_version) {
        // A file of an older build: the card says it is damaged and can delete it.
        godot_warn!("flow: slot {slot} holds slot {held:?} of content {version:?}");
        return "SLOT_CORRUPT";
    }
    state
}

/// Deletes both files of a slot.
pub fn delete(session: &Gd<CombatSession>, slot: i64) -> bool {
    saves(session).is_some_and(|mut saves| {
        saves
            .call("delete", &[slot.to_variant()])
            .try_to::<bool>()
            .is_ok_and(|done| done)
    })
}

fn asc_of(player: &Gd<CharacterBody3D>) -> Option<Asc> {
    player.get_node_or_null("ASC").map(Asc)
}

/// The slots of a dictionary of the save, put one by one.
fn equipped(saves: &Gd<Node>, name: &str, kind: Kind, slots: &mut Slots) -> Option<()> {
    let held = field::<Dictionary<i64, GString>>(saves, name)?;
    for (index, row) in held.iter_shared() {
        let row = row.to_string();
        if loadout::kind(&row) != Some(kind) {
            return None;
        }
        slots.put(kind, usize::try_from(index).ok()?, &row).ok()?;
    }
    Some(())
}

/// What the node read last, checked against this game.
fn record(saves: &Gd<Node>, slot: i64) -> Option<Record> {
    let anchor = AnchorId::from_name(&field::<GString>(saves, "anchor")?.to_string())?;
    let (actives, passives) = hud::slot_counts()?;
    let mut slots = Slots::empty(actives, passives);
    equipped(saves, "active", Kind::Spell, &mut slots)?;
    equipped(saves, "passive", Kind::Passive, &mut slots)?;
    let mut run = Run::new(slot, slots);
    for name in field::<Array<GString>>(saves, "cleared")?.iter_shared() {
        run.clear(EncounterId::from_name(&name.to_string())?);
    }
    let lit = field::<Array<GString>>(saves, "lit")?;
    run.lit = lit.iter_shared().map(|name| name.to_string()).collect();
    let mut gas = Vec::new();
    for byte in field::<Array<i64>>(saves, "gas")?.iter_shared() {
        gas.push(u8::try_from(byte).ok()?);
    }
    Some(Record {
        anchor,
        run,
        gas,
        random: field::<i64>(saves, "random")?,
    })
}

/// Every checkpoint glow of the sector being played, named as a save holds it.
/// A glow is the `Glow` under a checkpoint's area, which the scene shows when
/// the player enters.
fn glows(session: &Gd<CombatSession>) -> Vec<(String, Gd<Node3D>)> {
    // The sector is the child of the main node that no scene owns and that
    // marks checkpoints.
    let sector = session.get_parent().and_then(|main| {
        let children = main.get_children();
        let mut children = children.iter_shared();
        children.find(|node| node.get_owner().is_none() && node.has_node("Checkpoints"))
    });
    let Some(sector) = sector else {
        return Vec::new();
    };
    let found = sector.find_children_ex("Glow").owned(false).done();
    found
        .iter_shared()
        .filter(|node| {
            node.get_parent()
                .is_some_and(|parent| parent.is_class("Area3D"))
        })
        .filter_map(|node| node.try_cast::<Node3D>().ok())
        .map(|glow| {
            let path = sector.get_path_to(&glow).to_string();
            ([sector.get_name().to_string(), path].join("/"), glow)
        })
        .collect()
}

/// Shows again the glows of the checkpoints a save says were reached.
fn relight(session: &Gd<CombatSession>, lit: &[String]) {
    for (name, mut glow) in glows(session) {
        if lit.contains(&name) {
            glow.show();
        }
    }
}

/// Fills the node with the run at `anchor`.
fn fill(saves: &mut Gd<Node>, run: &Run, anchor: &AnchorId, asc: &Asc) -> Option<()> {
    let keyed = |slots: &[Option<String>]| {
        let mut held = Dictionary::<i64, GString>::new();
        for (index, row) in (0_i64..).zip(slots) {
            if let Some(row) = row {
                held.set(index, &GString::from(row.as_str()));
            }
        }
        held
    };
    let mut cleared = Array::<GString>::new();
    for id in EncounterId::all().filter(|id| run.is_cleared(*id)) {
        cleared.push(&GString::from(id.name()));
    }
    let mut gas = Array::<i64>::new();
    for byte in asc.save_state() {
        gas.push(i64::from(byte));
    }
    let random = asc.0.clone().call("get_random_state", &[]);
    let version = play_rule()?.content_version;
    let now = Time::singleton().get_unix_time_from_system() as i64;
    note(saves, "level", &(asc.attribute("Level") as i64).to_variant());
    saves.set("content_version", &version.to_variant());
    saves.set("record_slot", &run.slot.to_variant());
    saves.set("saved_at", &now.to_variant());
    saves.set("active", &keyed(&run.slots.active).to_variant());
    saves.set("passive", &keyed(&run.slots.passive).to_variant());
    saves.set("anchor", &GString::from(anchor.name()).to_variant());
    saves.set("cleared", &cleared.to_variant());
    saves.set("random", &random.try_to::<i64>().ok()?.to_variant());
    saves.set("gas", &gas.to_variant());
    Some(())
}

/// Capture the run at `anchor` and write it; `fresh` refuses a used slot.
pub fn save(
    session: &Gd<CombatSession>,
    anchor: AnchorId,
    fresh: bool,
) -> Result<(), &'static str> {
    let mut saves = saves(session).ok_or("SAVE_FAILED")?;
    let shown = glows(session);
    let slot = {
        let held = session.bind();
        let run = held.run.as_ref().ok_or("SAVE_FAILED")?;
        let asc = held.player().as_ref().and_then(asc_of).ok_or("SAVE_FAILED")?;
        fill(&mut saves, run, &anchor, &asc).ok_or("SAVE_FAILED")?;
        let mut lit = run.lit.clone();
        for (name, glow) in shown {
            if glow.is_visible() && !lit.contains(&name) {
                lit.push(name);
            }
        }
        let lit: Array<GString> = lit.iter().map(GString::from).collect();
        saves.set("lit", &lit.to_variant());
        run.slot
    };
    let said = saves.call("write", &[slot.to_variant(), fresh.to_variant()]);
    match said.to_string().as_str() {
        "SAVE_DONE" => {
            let place = anchor.name();
            godot_print!("save: slot {slot} written at {place}");
            Ok(())
        }
        "SLOT_USED" => Err("SLOT_USED"),
        "SLOT_CORRUPT" => Err("SLOT_CORRUPT"),
        other => {
            godot_error!("flow: slot {slot} was not saved: {other}");
            Err("SAVE_FAILED")
        }
    }
}

/// Gives the loaded player the random state of the save or of the new game.
fn seed(session: &Gd<CombatSession>, random: i64) -> Option<()> {
    let asc = session.bind().player().as_ref().and_then(asc_of)?;
    asc.0.clone().call("set_random_state", &[random.to_variant()]);
    Some(())
}

/// Says on the output what the run holds, so that a headless run shows it.
fn told(session: &Gd<CombatSession>, what: &str) {
    let held = session.bind();
    let (Some(run), Some(asc)) = (held.run.as_ref(), held.player().as_ref().and_then(asc_of))
    else {
        return;
    };
    let random = asc.0.clone().call("get_random_state", &[]);
    let points = panels::points(&asc);
    godot_print!(
        "{what}: slot {} level {} xp {} points {points:?} active {:?} passive {:?} cleared {:?} random {random}",
        run.slot,
        asc.attribute("Level"),
        asc.attribute("Experience"),
        run.slots.active,
        run.slots.passive,
        run.cleared,
    );
    if let Some(play) = play_rule() {
        let [health, most, mana, deepest] =
            ["Health", "MaxHealth", "Mana", "MaxMana"].map(|name| asc.attribute(name));
        let primaries: Vec<(&str, f64)> = play
            .primary_attributes
            .iter()
            .map(|name| (name.as_str(), asc.base_attribute(name)))
            .collect();
        let learned: Vec<(&str, u8)> = loadout::skills()
            .map(|row| (row, ranks::rank(&asc, row)))
            .filter(|(_, rank)| *rank > 0)
            .collect();
        godot_print!(
            "{what} gas: health {health}/{most} mana {mana}/{deepest} primaries {primaries:?} ranks {learned:?}"
        );
    }
    // What the main node holds: a left-over node of another world shows here.
    if let Some(main) = session.get_parent() {
        let nodes: Vec<String> = main
            .get_children()
            .iter_shared()
            .map(|node| node.get_name().to_string())
            .collect();
        godot_print!("{what} world: {nodes:?}");
    }
}

/// Whether GAS, restored, writes back the very record it was given: then
/// nothing was granted, initialised or refilled on top of it.
fn read_back(session: &Gd<CombatSession>, record: &[u8]) {
    let Some(asc) = session.bind().player().as_ref().and_then(asc_of) else {
        return;
    };
    let same = if asc.save_state() == record {
        "identical"
    } else {
        "different"
    };
    let bytes = record.len();
    godot_print!("restored: the GAS record of {bytes} bytes reads back {same}");
}

/// What the run held when the player died: a restore goes back on it.
pub fn died(session: Option<&Gd<CombatSession>>) {
    if let Some(session) = session {
        told(session, "died");
    }
}

/// The loaded player agrees with the save and the rows.
fn whole(session: &Gd<CombatSession>) -> bool {
    let held = session.bind();
    let (Some(run), Some(asc)) = (held.run.as_ref(), held.player().as_ref().and_then(asc_of))
    else {
        return false;
    };
    let level = loadout::level_for(asc.attribute("Experience") as i64);
    asc.attribute("Level") == level as f64
        && asc.attribute("Health") > 0.0
        && panels::points(&asc).is_some_and(|(attributes, spells)| attributes >= 0 && spells >= 0)
        && run
            .slots
            .active
            .iter()
            .chain(&run.slots.passive)
            .flatten()
            .all(|row| ranks::rank(&asc, row) > 0)
}

/// Ends the world: the sector, the player and what they left under the main
/// node (strikes, effects). Those were added while playing, so no scene owns
/// them, unlike the nodes of the main scene.
pub fn close_world(session: &mut Gd<CombatSession>) {
    session.bind_mut().unload();
    let Some(mut main) = session.get_parent() else {
        return;
    };
    for mut node in main.get_children().iter_shared() {
        if node.get_owner().is_none() {
            main.remove_child(&node);
            node.queue_free();
        }
    }
}

/// Rebuild the world of a slot from disk. A refusal before the old world is
/// removed leaves it; a refusal of GAS after that leaves none.
pub fn restore(session: &mut Gd<CombatSession>, slot: i64) -> Result<(), &'static str> {
    match read(session, slot) {
        "SLOT_USED" | "SLOT_RECOVERED" => {}
        "SLOT_EMPTY" => return Err("SLOT_EMPTY"),
        _ => return Err("SLOT_CORRUPT"),
    }
    let Some(saved) = saves(session).and_then(|saves| record(&saves, slot)) else {
        godot_error!("flow: slot {slot} does not fit this game");
        return Err("RESTORE_FAILED");
    };
    let record = saved.gas.clone();
    let lit = saved.run.lit.clone();
    close_world(session);
    if let Err(why) = session
        .bind_mut()
        .load(saved.run, saved.anchor, Some(saved.gas))
    {
        godot_error!("flow: not restored: {why}");
        return Err("RESTORE_FAILED");
    }
    if seed(session, saved.random).is_none() || !whole(session) {
        godot_error!("flow: the restored player does not match the save");
        session.bind_mut().unload();
        return Err("RESTORE_FAILED");
    }
    relight(session, &lit);
    read_back(session, &record);
    refill(session);
    told(session, "restored");
    Ok(())
}

/// Unreal saves no health, mana, cooldown or debuff: every map it loads from a
/// save starts full and clean.
fn refill(session: &Gd<CombatSession>) {
    let player = session.bind().player().clone();
    let parts = player.as_ref().and_then(|player| {
        Some((
            asc_of(player)?,
            player.try_get_node_as::<CombatActor>("Combat")?,
        ))
    });
    let Some((asc, actor)) = parts else {
        godot_error!("flow: the restored player has no combat parts");
        return;
    };
    for effect in damage::debuffs() {
        asc.remove(effect);
    }
    for row in loadout::spells().filter(|row| ranks::rank(&asc, row) > 0) {
        asc.reset_cooldown(row);
    }
    if !actor.bind().rest() {
        godot_error!("flow: the restored player was not refilled");
    }
}

/// As Unreal's map entrance, the stair takes the player whatever is going on: the
/// save holds the destination and the map is then loaded from it.
pub fn travel(
    session: &mut Gd<CombatSession>,
    anchor: AnchorId,
    slot: i64,
) -> Result<(), &'static str> {
    // A cast in flight does not cross.
    let asc = session.bind().player().as_ref().and_then(asc_of);
    if let Some(asc) = asc {
        asc.cancel_all();
    }
    save(session, anchor, false)?;
    restore(session, slot)
}

/// The first save of a slot, written before the game is played.
pub fn new_game(
    session: &mut Gd<CombatSession>,
    slot: i64,
    player_name: &GString,
) -> Result<(), &'static str> {
    match read(session, slot) {
        "SLOT_EMPTY" => {}
        "SLOT_CORRUPT" => return Err("SLOT_CORRUPT"),
        _ => return Err("SLOT_USED"),
    }
    let mut node = saves(session).ok_or("SAVE_FAILED")?;
    note(&mut node, "player_name", &player_name.to_variant());
    let (anchor, random) = {
        let held = session.bind();
        (held.start_anchor().ok_or("SAVE_FAILED")?, held.new_seed())
    };
    let (actives, passives) = hud::slot_counts().ok_or("SAVE_FAILED")?;
    let mut slots = Slots::empty(actives, passives);
    let free = loadout::spells().filter(|row| loadout::start_rank(row) > 0);
    if slots.fill(free).is_err() {
        godot_error!("flow: a free spell of a new game names no slot it can take");
        return Err("SAVE_FAILED");
    }
    if let Err(why) = session
        .bind_mut()
        .load(Run::new(slot, slots), anchor.clone(), None)
    {
        godot_error!("flow: no new game: {why}");
        return Err("SAVE_FAILED");
    }
    let written = seed(session, random as i64)
        .ok_or("SAVE_FAILED")
        .and_then(|()| save(session, anchor, true));
    if let Err(why) = written {
        session.bind_mut().unload();
        return Err(why);
    }
    told(session, "new game");
    Ok(())
}
