//! The main and loading menus: the slot cards, and new, load and delete.

use godot::classes::{Control, LineEdit, Node3D};
use godot::global::godot_error;
use godot::prelude::*;

use super::game::{GameFlow, State};
use super::snapshot;
use crate::modules::combat::asc::Asc;
use crate::modules::combat::data::play_rule;
use crate::modules::combat::session::CombatSession;
use crate::modules::domain_ids::{AnchorId, Sector};

/// The name and the level and map lines of the save last read, as its card of
/// the loading menu shows them; a damaged one says what it is.
fn card(session: &Gd<CombatSession>, state: &str) -> (String, String) {
    if state == "SLOT_CORRUPT" {
        return (state.to_owned(), String::new());
    }
    let Some(saves) = snapshot::saves(session) else {
        return (String::new(), String::new());
    };
    let name = snapshot::field::<GString>(&saves, "player_name");
    let level = snapshot::field::<i64>(&saves, "level");
    if name.is_none() || level.is_none() {
        godot_error!("flow: SaveSlots keeps no player_name or no level");
    }
    let map = snapshot::field::<GString>(&saves, "anchor")
        .and_then(|anchor| AnchorId::from_name(&anchor.to_string()))
        .map_or("", |anchor| match anchor.sector() {
            Sector::Refuge => "First Dungeon",
            Sector::SectorA => "Second Dungeon",
        });
    let level = level.map_or_else(String::new, |level| level.to_string());
    (
        name.map_or_else(String::new, |name| name.to_string()),
        format!("Level: {level}\nMap: {map}"),
    )
}

/// Keeps a value only a card of the loading menu reads.
pub(super) fn note(saves: &mut Gd<Node>, name: &str, value: &Variant) {
    if saves.get(name).is_nil() {
        godot_error!("flow: SaveSlots keeps no {name}");
        return;
    }
    saves.set(name, value);
}

/// The slot of an option of the slot list, which counts from 0.
fn slot_of(option: i64) -> Option<i64> {
    let slot = option.checked_add(1)?;
    (1..=slot_count()).contains(&slot).then_some(slot)
}

fn slot_count() -> i64 {
    play_rule().map_or(0, |play| play.save_slot_count)
}

impl GameFlow {
    /// The main menu, with the three cards of the loading menu filled.
    pub fn show_menu(&mut self) {
        let (Some(session), Some(screens)) = (self.session.clone(), self.screens.as_mut()) else {
            return;
        };
        screens.menu.call("open", &[]);
        for slot in 1..=slot_count() {
            let state = snapshot::read(&session, slot);
            godot_print!("menu: slot {slot} {state}");
            let used = state != "SLOT_EMPTY";
            let (name, summary) = if used {
                card(&session, state)
            } else {
                (String::new(), String::new())
            };
            let args = [
                slot.to_variant(),
                GString::from(name.as_str()).to_variant(),
                GString::from(summary.as_str()).to_variant(),
                used.to_variant(),
            ];
            screens.menu.call("set_slot", &args);
        }
    }

    /// The name typed in the card of a slot.
    fn typed_name(&self, slot: i64) -> GString {
        let name = format!("Name{slot}");
        let field = self
            .screens
            .as_ref()
            .and_then(|screens| screens.menu.find_child_ex(&name).owned(false).done())
            .and_then(|node| node.try_cast::<LineEdit>().ok());
        match field {
            Some(field) => field.get_text(),
            None => {
                godot_error!("flow: the loading menu has no field {name}");
                GString::new()
            }
        }
    }

    fn menu_error(&mut self, key: &str) {
        godot_print!("menu: error {key}");
        if let Some(screens) = self.screens.as_mut() {
            screens
                .menu
                .call("set_error", &[GString::from(key).to_variant()]);
        }
    }

    pub fn fail_to_menu(&mut self, key: &str) {
        self.to_menu();
        self.menu_error(key);
    }

    pub fn new_game(&mut self, option: i64) {
        let (Some(slot), Some(mut session)) = (slot_of(option), self.session.clone()) else {
            return;
        };
        if self.state != State::Menu {
            return;
        }
        let name = self.typed_name(slot);
        self.drop_backdrop();
        match snapshot::new_game(&mut session, slot, &name) {
            // The card shows the new save; PLAY enters it.
            Ok(()) => {
                self.to_menu();
                self.show_load_page();
            }
            Err(why) => self.fail_to_menu(why),
        }
    }

    pub fn load_game(&mut self, option: i64) {
        if let Some(slot) = slot_of(option) {
            self.enter(slot);
        }
    }

    fn enter(&mut self, slot: i64) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.drop_backdrop();
        match snapshot::restore(&mut session, slot) {
            Ok(()) => self.play(),
            Err(why) => self.fail_to_menu(why),
        }
    }

    /// The place behind the menus, from the scene the main scene gives.
    pub fn show_backdrop(&mut self) {
        if self.backdrop.is_none() {
            match self.backdrop_scene.as_ref().and_then(|held| held.instantiate()) {
                Some(node) => {
                    self.base_mut().add_child(&node);
                    self.backdrop = Some(node);
                }
                None => godot_error!("flow: no menu backdrop scene"),
            }
        }
        self.dress_backdrop();
    }

    /// Before a level is loaded: the backdrop has its own environment.
    pub fn drop_backdrop(&mut self) {
        let Some(mut node) = self.backdrop.take() else {
            return;
        };
        self.base_mut().remove_child(&node);
        node.queue_free();
    }

    pub fn load_page(&self) -> Option<Gd<Control>> {
        self.screens
            .as_ref()?
            .menu
            .find_child_ex("LoadPage")
            .owned(false)
            .done()
            .and_then(|node| node.try_cast::<Control>().ok())
    }

    /// The loading menu shows the place without Aura and her magic.
    pub fn dress_backdrop(&mut self) {
        let Some(backdrop) = self.backdrop.as_ref() else {
            return;
        };
        let loading = self.load_page().is_some_and(|page| page.is_visible());
        for name in ["Aura", "MagicCircle", "HandOrb"] {
            match backdrop
                .find_child_ex(name)
                .owned(false)
                .done()
                .and_then(|node| node.try_cast::<Node3D>().ok())
            {
                Some(mut part) => part.set_visible(!loading),
                None => godot_error!("flow: the backdrop has no node {name}"),
            }
        }
    }

    /// The menu already asked for confirmation.
    pub fn delete_slot(&mut self, option: i64) {
        let (Some(slot), Some(session)) = (slot_of(option), self.session.clone()) else {
            return;
        };
        if !snapshot::delete(&session, slot) {
            self.menu_error("SAVE_FAILED");
            return;
        }
        godot_print!("save: slot {slot} deleted");
        self.show_menu();
        self.show_load_page();
    }

    /// Entering a checkpoint saves at once: no key and no refill.
    pub(super) fn touch_checkpoint(&mut self) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let anchor = session.bind().checkpoint_here();
        let here = anchor.as_ref().map(|anchor| anchor.name().to_owned());
        if here == self.checkpoint {
            return;
        }
        self.checkpoint = here;
        let Some(anchor) = anchor else {
            return;
        };
        match snapshot::save(&session, anchor, false) {
            Ok(()) => self.saved_at_checkpoint(),
            Err(why) => godot_error!("flow: checkpoint not saved: {why}"),
        }
    }

    /// The checkpoint is heard only once its save is written.
    pub fn saved_at_checkpoint(&mut self) {
        if let Some(asc) = self
            .actor()
            .and_then(|(body, _)| body.get_node_or_null("ASC"))
        {
            Asc(asc).cue("Cue.Checkpoint");
        }
        self.status("SAVE_DONE");
    }

    /// Respawn: the last good save of the slot being played.
    pub fn retry(&mut self) {
        let slot = self
            .session
            .as_ref()
            .and_then(|session| session.bind().run.as_ref().map(|run| run.slot));
        if let Some(slot) = slot {
            self.enter(slot);
        }
    }
}
