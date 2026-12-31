//! `GameFlow`, a child of the main node that always processes: which screen is
//! up, whether the game is paused, and the keys that are not of the actor. Its
//! siblings are `Session`, `OptionsLayer` and `Screens`.

use godot::classes::{
    BaseButton, CanvasItem, CharacterBody3D, Control, INode, Input, PackedScene, Timer,
};
use godot::global::godot_error;
use godot::prelude::*;

use super::snapshot;
use crate::modules::combat::actor::CombatActor;
use crate::modules::combat::data::play_rule;
use crate::modules::combat::player::PlayerControl;
use crate::modules::combat::session::CombatSession;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Menu,
    Playing,
    /// A panel is up; the game keeps running.
    Panel,
    /// The player fell; the last save is reloaded when the timer ends.
    Dead,
}

/// The screens of `scenes/ui`, as instanced by the main scene.
#[derive(Clone)]
pub struct Screens {
    pub hud: Gd<Control>,
    pub menu: Gd<Control>,
    pub spells: Gd<Control>,
    pub attributes: Gd<Control>,
    pub options: Gd<Control>,
}

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct GameFlow {
    pub state: State,
    pub screens: Option<Screens>,
    pub session: Option<Gd<CombatSession>>,
    /// The 3D place behind the menus, set in the main scene.
    #[export]
    pub backdrop_scene: Option<Gd<PackedScene>>,
    pub backdrop: Option<Gd<Node>>,
    /// Runs from the player's death to the reload.
    death_timer: Option<Gd<Timer>>,
    /// Runs while the message of a level reached is up.
    pub level_timer: Option<Gd<Timer>>,
    /// The checkpoint the player stands on, so that entering one saves once.
    pub(super) checkpoint: Option<String>,
    pub base: Base<Node>,
}

#[godot_api]
impl INode for GameFlow {
    fn ready(&mut self) {
        match self.wire() {
            Ok(()) => self.to_menu(),
            Err(why) => godot_error!("flow: {why}"),
        }
    }

    fn process(&mut self, _delta: f64) {
        self.keys();
        if !matches!(self.state, State::Playing | State::Panel) {
            return;
        }
        self.watch_death();
        self.walk_portal();
        self.touch_checkpoint();
    }
}

#[godot_api]
impl GameFlow {
    #[func]
    fn on_hud_period(&mut self) {
        if matches!(self.state, State::Playing | State::Panel | State::Dead) {
            self.refresh_hud();
        }
    }

    #[func]
    fn on_death_over(&mut self) {
        if self.state == State::Dead {
            self.retry();
        }
    }

    #[func]
    fn on_level_gained(&mut self, level: i64) {
        self.show_level(level);
    }

    #[func]
    fn on_level_over(&mut self) {
        self.show_level_message(false);
    }

    /// The HUD already asked: leave for the loading menu without saving.
    #[func]
    fn on_exit(&mut self) {
        self.to_menu();
        self.show_load_page();
    }

    #[func]
    fn on_new(&mut self, slot: i64) {
        self.new_game(slot);
    }

    #[func]
    fn on_load(&mut self, slot: i64) {
        self.load_game(slot);
    }

    #[func]
    fn on_delete(&mut self, slot: i64) {
        self.delete_slot(slot);
    }

    #[func]
    fn on_options_closed(&mut self) {
        self.pause_tree(false);
    }

    #[func]
    fn on_quit(&mut self) {
        self.base().get_tree().quit();
    }

    /// The signal fires while the flow is at work, so the answer waits: taking
    /// the flow here would borrow it twice.
    #[func(gd_self)]
    fn on_load_page(mut this: Gd<Self>) {
        this.call_deferred("on_dress_backdrop", &[]);
    }

    #[func]
    fn on_dress_backdrop(&mut self) {
        self.dress_backdrop();
    }

    #[func]
    fn on_spells_closed(&mut self) {
        self.close_panel(true);
    }

    #[func]
    fn on_attributes_closed(&mut self) {
        self.close_panel(false);
    }

    #[func]
    fn on_learn(&mut self, skill: i64) {
        self.learn(skill);
    }

    #[func]
    fn on_pick(&mut self, skill: i64) {
        self.pick(skill);
    }

    #[func]
    fn on_place(&mut self, slot: i64, passive: bool) {
        self.place(slot, passive);
    }

    #[func]
    fn on_spend(&mut self, attribute: i64) {
        self.spend(attribute);
    }

    #[func]
    fn on_refused(&mut self, key: GString) {
        self.status(&key.to_string());
    }
}

impl GameFlow {
    /// The HUD's readings and the delay before a reload.
    fn timers(&mut self) -> Result<(), &'static str> {
        let play = play_rule().ok_or("no PlayRule row")?;
        let me = self.to_gd();
        let mut period = Timer::new_alloc();
        period.set_wait_time(play.hud_period);
        period.set_autostart(true);
        period.connect("timeout", &me.callable("on_hud_period"));
        self.base_mut().add_child(&period);
        let mut death = Timer::new_alloc();
        death.set_one_shot(true);
        death.set_wait_time(play.death_seconds);
        death.connect("timeout", &me.callable("on_death_over"));
        self.base_mut().add_child(&death);
        self.death_timer = Some(death);
        let mut level = Timer::new_alloc();
        level.set_one_shot(true);
        level.set_wait_time(play.status_seconds);
        level.connect("timeout", &me.callable("on_level_over"));
        self.base_mut().add_child(&level);
        self.level_timer = Some(level);
        Ok(())
    }

    fn wire(&mut self) -> Result<(), &'static str> {
        self.timers()?;
        let main = self.base().get_parent().ok_or("no main node")?;
        let screen = |path: &str| {
            main.try_get_node_as::<Control>(path)
                .ok_or("a screen of the main scene is missing")
        };
        let screens = Screens {
            hud: screen("Screens/Hud")?,
            menu: screen("Screens/MainMenu")?,
            spells: screen("Screens/Spells")?,
            attributes: screen("Screens/Attributes")?,
            options: screen("OptionsLayer/Options")?,
        };
        let session = main
            .try_get_node_as::<CombatSession>("Session")
            .ok_or("no node Session")?;
        let links: [(Gd<Node>, &str, &str); 12] = [
            (screens.hud.clone().upcast(), "exit_requested", "on_exit"),
            (session.clone().upcast(), "level_gained", "on_level_gained"),
            (screens.menu.clone().upcast(), "new_requested", "on_new"),
            (screens.menu.clone().upcast(), "load_requested", "on_load"),
            (screens.menu.clone().upcast(), "delete_requested", "on_delete"),
            (screens.menu.clone().upcast(), "quit_requested", "on_quit"),
            (screens.spells.clone().upcast(), "learn_requested", "on_learn"),
            (screens.spells.clone().upcast(), "closed", "on_spells_closed"),
            (screens.attributes.clone().upcast(), "spend_requested", "on_spend"),
            (screens.attributes.clone().upcast(), "closed", "on_attributes_closed"),
            (screens.options.clone().upcast(), "closed", "on_options_closed"),
            (session.clone().upcast(), "refused", "on_refused"),
        ];
        let me = self.to_gd();
        for (mut from, signal, method) in links {
            from.connect(signal, &me.callable(method));
        }
        // The circles and equipped slots of the trees: as many as the screen has.
        let presses = |name: String, method: &str, args: &[Variant]| {
            let button = screens.spells.find_child_ex(&name).owned(false).done();
            if let Some(mut button) = button {
                button.connect("pressed", &me.callable(method).bind(args));
            }
        };
        let (actives, passives) = super::hud::slot_counts().ok_or("no slot counts")?;
        for option in 0..crate::modules::loadout::skills().count() as i64 {
            presses(format!("Pick{option}"), "on_pick", &[option.to_variant()]);
        }
        for (kind, count, passive) in [("Slot", actives, false), ("PSlot", passives, true)] {
            for slot in 0..count as i64 {
                let args = [slot.to_variant(), passive.to_variant()];
                presses(format!("{kind}{}", slot + 1), "on_place", &args);
            }
        }
        super::hud::centre_captions(&screens.hud);
        self.screens = Some(screens);
        self.session = Some(session);
        let mut page = self.load_page().ok_or("the menu has no LoadPage")?;
        page.connect("visibility_changed", &me.callable("on_load_page"));
        Ok(())
    }

    fn pause_tree(&self, paused: bool) {
        self.base().get_tree().set_pause(paused);
    }

    /// Hide every menu and panel.
    fn hide_menus(&mut self) {
        let Some(screens) = self.screens.as_mut() else {
            return;
        };
        for screen in [
            &mut screens.menu,
            &mut screens.spells,
            &mut screens.attributes,
            &mut screens.options,
        ] {
            screen.set_visible(false);
        }
        self.grey_button(true, false);
        self.grey_button(false, false);
    }

    /// The HUD button of an open panel is greyed.
    pub fn grey_button(&self, spells: bool, grey: bool) {
        let name = if spells {
            "SpellsButton"
        } else {
            "AttributesButton"
        };
        let button = self
            .screens
            .as_ref()
            .and_then(|screens| screens.hud.find_child_ex(name).owned(false).done())
            .and_then(|node| node.try_cast::<BaseButton>().ok());
        match button {
            Some(mut button) => button.set_disabled(grey),
            None => godot_error!("flow: the HUD has no button {name}"),
        }
    }

    pub fn show_load_page(&mut self) {
        if let Some(screens) = self.screens.as_mut() {
            screens.menu.call("on_play", &[]);
        }
    }

    pub fn to_menu(&mut self) {
        self.hide_menus();
        if let Some(screens) = self.screens.as_mut() {
            screens.hud.set_visible(false);
        }
        if let Some(timer) = self.death_timer.as_mut() {
            timer.stop();
        }
        if let Some(timer) = self.level_timer.as_mut() {
            timer.stop();
        }
        self.show_level_message(false);
        if let Some(session) = self.session.as_mut() {
            snapshot::close_world(session);
        }
        self.pause_tree(false);
        self.state = State::Menu;
        self.show_backdrop();
        self.show_menu();
    }

    /// The player of the session and its actor node.
    pub fn actor(&self) -> Option<(Gd<CharacterBody3D>, Gd<CombatActor>)> {
        let player = self.session.as_ref()?.bind().player()?;
        let actor = player.try_get_node_as::<CombatActor>("Combat")?;
        Some((player, actor))
    }

    pub fn control(&self) -> Option<Gd<PlayerControl>> {
        self.actor()?.0.try_get_node_as::<PlayerControl>("Rig")
    }

    /// A loaded world starts being played.
    pub fn play(&mut self) {
        self.drop_backdrop();
        self.hide_menus();
        self.state = State::Playing;
        self.pause_tree(false);
        if let Some(screens) = self.screens.as_mut() {
            screens.hud.set_visible(true);
        }
        if let Some((_, mut actor)) = self.actor() {
            actor.bind_mut().move_toward(Vector3::ZERO);
        }
        if let Some(mut control) = self.control() {
            control.bind_mut().require_release();
        }
        self.refresh_hud();
    }

    fn close_panel(&mut self, spells: bool) {
        let Some(screens) = self.screens.as_mut() else {
            return;
        };
        let (closed, other) = if spells {
            (&mut screens.spells, &screens.attributes)
        } else {
            (&mut screens.attributes, &screens.spells)
        };
        closed.set_visible(false);
        let alone = !other.is_visible();
        self.grey_button(spells, false);
        if alone && self.state == State::Panel {
            self.state = State::Playing;
        }
    }

    /// Escape: the options, the one screen the game adds to the original.
    fn keys(&mut self) {
        let input = Input::singleton();
        let just = |action: &str| input.is_action_just_pressed(action);
        if just("cancel") {
            let Some(screens) = self.screens.as_mut() else {
                return;
            };
            if screens.options.clone().upcast::<CanvasItem>().is_visible() {
                screens.options.set_visible(false);
                self.pause_tree(false);
            } else {
                screens.options.call("open", &[]);
                self.pause_tree(true);
            }
            return;
        }
        let playing = matches!(self.state, State::Playing | State::Panel);
        if !playing || self.base().get_tree().is_paused() {
            return;
        }
        if just("open_spells") {
            self.open_panel(true);
        }
        if just("open_attributes") {
            self.open_panel(false);
        }
    }

    /// No screen: the last save is reloaded after the delay of the `PlayRule`.
    fn watch_death(&mut self) {
        if !self
            .actor()
            .is_some_and(|(_, actor)| !actor.bind().alive())
        {
            return;
        }
        snapshot::died(self.session.as_ref());
        self.state = State::Dead;
        if let Some(timer) = self.death_timer.as_mut() {
            timer.start();
        }
    }

    fn walk_portal(&mut self) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        let Some(anchor) = session.bind_mut().take_portal() else {
            return;
        };
        if !matches!(self.state, State::Playing | State::Panel) {
            return;
        }
        let slot = session.bind().run.as_ref().map(|run| run.slot);
        let done = slot.map_or(Err("SAVE_FAILED"), |slot| {
            snapshot::travel(&mut session, anchor, slot)
        });
        match done {
            Ok(()) => self.play(),
            Err(why) if session.bind().player().is_some() => self.status(why),
            Err(why) => self.fail_to_menu(why),
        }
    }
}
