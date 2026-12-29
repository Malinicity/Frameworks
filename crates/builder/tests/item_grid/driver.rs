//! Acts on the grids of the generated widget and says what came of it.
use godot::classes::{
    ClassDb, Control, GradientTexture2D, INode, InputEvent, InputEventJoypadButton, InputEventKey,
    InputEventMouseButton, InputEventMouseMotion, ResourceSaver, SubViewport,
};
use godot::global::{JoyButton, Key, MouseButton, MouseButtonMask};
use godot::prelude::*;
use rpg_godot::{ItemBag, ItemGrid};

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct GridDriver {
    base: Base<Node>,
    frame: i64,
    /// A viewport of its own: without a display, the window of the engine follows no mouse.
    screen: Option<Gd<SubViewport>>,
    shown: Option<Gd<Control>>,
    /// Both grids, kept so that a counted frame looks for nothing.
    pub(crate) drawn: Vec<Gd<ItemGrid>>,
    pub(crate) before: u64,
    pub(crate) counted: Vec<u64>,
}

pub(crate) fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

pub(crate) fn left(x: u8, y: u8) -> Vector2 {
    Vector2::new(f32::from(x) * 64.0 + 32.0, f32::from(y) * 64.0 + 32.0)
}

fn right(x: u8, y: u8) -> Vector2 {
    Vector2::new(f32::from(x) * 48.0 + 324.0, f32::from(y) * 48.0 + 24.0)
}

/// Where the item called `name` is in the bag: cell, size and whether it is turned.
fn at(bag: &Gd<ItemBag>, name: &str) -> String {
    let held = bag.bind();
    let index = held.find_item(name.into());
    if index < 0 {
        return String::from("gone");
    }
    let (cell, size) = (held.item_cell(index), held.item_size(index));
    let parts = [cell.x, cell.y, size.x, size.y].map(|part| part.to_string());
    [
        parts.join(" "),
        held.item_turned(index).to_string(),
        held.item_units(index).to_string(),
    ]
    .join(" ")
}

fn listen(grid: Gd<ItemGrid>, side: &'static str) {
    let seen = grid.clone();
    grid.signals().item_moved().connect(move |index| {
        // A listener may ask the grid that tells it.
        let under = seen.bind().focused_item();
        say(&["MOVED", side, &(under == index).to_string()]);
    });
    grid.signals()
        .move_refused()
        .connect(move |_| say(&["REFUSED", side]));
    grid.signals()
        .item_activated()
        .connect(move |_| say(&["ACTIVATED", side]));
}

impl GridDriver {
    pub(crate) fn send<T: Inherits<InputEvent>>(&self, event: Gd<T>) {
        if let Some(mut viewport) = self.screen.clone() {
            viewport.push_input(&event.upcast::<InputEvent>());
        }
    }

    pub(crate) fn button(&self, at: Vector2, button: MouseButton, pressed: bool, double: bool) {
        let mut event = InputEventMouseButton::new_gd();
        event.set_button_index(button);
        event.set_pressed(pressed);
        event.set_double_click(double);
        event.set_position(at);
        event.set_global_position(at);
        if pressed {
            event.set_button_mask(MouseButtonMask::LEFT);
        }
        self.send(event);
    }

    pub(crate) fn motion(&self, at: Vector2, held: bool) {
        let mut event = InputEventMouseMotion::new_gd();
        event.set_position(at);
        event.set_global_position(at);
        event.set_relative(Vector2::new(20.0, 0.0));
        if held {
            event.set_button_mask(MouseButtonMask::LEFT);
        }
        self.send(event);
    }

    /// Drags from `from` to `to`, pressing `turn` on the way.
    fn drag(&self, from: Vector2, to: Vector2, turn: Option<Turn>) {
        self.motion(from, false);
        self.button(from, MouseButton::LEFT, true, false);
        self.motion(from + Vector2::new(20.0, 0.0), true);
        match turn {
            Some(Turn::Key) => self.key(Key::R),
            Some(Turn::Mouse) => {
                self.button(from, MouseButton::RIGHT, true, false);
                self.button(from, MouseButton::RIGHT, false, false);
            }
            None => {}
        }
        self.motion(to, true);
        self.button(to, MouseButton::LEFT, false, false);
    }

    fn key(&self, key: Key) {
        for pressed in [true, false] {
            let mut event = InputEventKey::new_gd();
            event.set_keycode(key);
            event.set_physical_keycode(key);
            event.set_pressed(pressed);
            self.send(event);
        }
    }

    fn pad(&self, button: JoyButton) {
        for pressed in [true, false] {
            let mut event = InputEventJoypadButton::new_gd();
            event.set_button_index(button);
            event.set_pressed(pressed);
            self.send(event);
        }
    }

    pub(crate) fn held(&self) -> Option<(Gd<ItemGrid>, Gd<ItemGrid>, Gd<ItemBag>, Gd<ItemBag>)> {
        let shown = self.shown.as_ref()?;
        let base = self.base();
        Some((
            shown.try_get_node_as::<ItemGrid>("Left")?,
            shown.try_get_node_as::<ItemGrid>("Right")?,
            base.try_get_node_as::<ItemBag>("Hero/Bag")?,
            base.try_get_node_as::<ItemBag>("Chest/Bag")?,
        ))
    }

    fn set_up(&mut self) {
        let gradient = GradientTexture2D::new_gd();
        ResourceSaver::singleton()
            .save_ex(&gradient)
            .path("res://sword.tres")
            .done();
        let made = ClassDb::singleton().instantiate("Screen");
        let Ok(shown) = made.try_to::<Gd<Control>>() else {
            say(&["MISSING the class"]);
            return;
        };
        let mut screen = SubViewport::new_alloc();
        screen.set_size(Vector2i::new(800, 600));
        screen.add_child(&shown);
        self.base_mut().add_child(&screen);
        screen.notify_mouse_entered();
        self.screen = Some(screen);
        self.shown = Some(shown);
        let Some((mut grid, mut other, mut hero, chest)) = self.held() else {
            say(&["MISSING a node"]);
            return;
        };
        ItemBag::add_item_at(hero.clone(), "sword".into(), 1, 0, 0);
        ItemBag::add_item_at(hero.clone(), "potion".into(), 1, 3, 0);
        ItemBag::add_item_at(hero.clone(), "potion".into(), 1, 3, 2);
        ItemBag::add_item_at(chest.clone(), "gem".into(), 1, 0, 0);
        grid.bind_mut().set_bag(Some(hero.clone()));
        other.bind_mut().set_bag(Some(chest));
        listen(grid.clone(), "left");
        listen(other, "right");
        let index = hero.bind_mut().find_item("sword".into());
        let held = hero.bind();
        say(&[
            "READS",
            &held.grid_size().to_string(),
            &held.item_size(index).to_string(),
            &held.item_icon(index).to_string(),
            &grid.bind().item_rect(index).to_string(),
            &grid.bind().item_rect(-1).to_string(),
        ]);
    }

    fn mouse(&mut self) {
        let Some((grid, mut other, hero, chest)) = self.held() else {
            return;
        };
        say(&[
            "SIZES",
            &grid.get_size().to_string(),
            &other.get_size().to_string(),
        ]);
        self.drag(left(0, 0), right(1, 1), None);
        say(&["CROSSED", &at(&hero, "sword"), "|", &at(&chest, "sword")]);
        self.drag(right(1, 1), left(3, 0), Some(Turn::Key));
        say(&["BLOCKED", &at(&chest, "sword")]);
        self.drag(right(1, 1), left(0, 0), Some(Turn::Mouse));
        say(&["TURNED", &at(&hero, "sword"), "|", &at(&chest, "sword")]);
        // Picked by its second cell, it goes one cell above where it is dropped.
        self.drag(left(0, 1), left(1, 2), None);
        say(&["WITHIN", &at(&hero, "sword")]);
        self.drag(left(3, 0), left(3, 2), None);
        say(&["MERGED", &at(&hero, "potion")]);
        let index = hero.bind().find_item("sword".into());
        let moved = ItemBag::move_item(hero.clone(), index, 0, 0);
        say(&["KEPT", &moved.to_string(), &at(&hero, "sword")]);
        self.button(left(0, 0), MouseButton::LEFT, true, true);
        self.button(left(0, 0), MouseButton::LEFT, false, false);
        self.drag(left(0, 0), Vector2::new(700.0, 500.0), None);
        say(&["OUTSIDE", &at(&hero, "sword")]);
        other.bind_mut().set_editable(false);
        self.drag(right(0, 0), left(2, 0), None);
        self.drag(left(0, 0), right(2, 0), None);
        say(&["LOCKED", &at(&hero, "sword"), "|", &at(&chest, "gem")]);
        other.bind_mut().set_editable(true);
    }

    fn keys(&mut self) {
        let Some((mut grid, mut other, hero, chest)) = self.held() else {
            return;
        };
        grid.grab_focus();
        for _ in 0..3 {
            self.key(Key::LEFT);
            self.key(Key::UP);
        }
        say(&["CURSOR", &(grid.bind().focused_item() >= 0).to_string()]);
        self.key(Key::SPACE);
        self.key(Key::R);
        self.key(Key::RIGHT);
        say(&["CARRIED", &at(&hero, "sword")]);
        self.key(Key::ENTER);
        say(&["PLACED", &at(&hero, "sword")]);
        self.key(Key::SPACE);
        self.key(Key::DOWN);
        self.key(Key::ESCAPE);
        self.key(Key::UP);
        say(&["CANCELLED", &at(&hero, "sword")]);
        // Closing the grid it was taken from lets go of it.
        self.key(Key::SPACE);
        grid.hide();
        grid.show();
        grid.grab_focus();
        self.key(Key::DOWN);
        self.key(Key::ENTER);
        say(&["HIDDEN", &at(&hero, "sword")]);
        self.key(Key::UP);
        // Carried past the edge, the focus takes it to the grid beside, whose cursor is where
        // the mouse left it.
        self.key(Key::SPACE);
        for _ in 0..3 {
            self.key(Key::RIGHT);
        }
        say(&["FOCUS", &other.has_focus().to_string()]);
        self.key(Key::DOWN);
        self.key(Key::SPACE);
        say(&["ACROSS", &at(&hero, "sword"), "|", &at(&chest, "sword")]);
        // A change of the bag under the item in hand refuses it.
        self.key(Key::SPACE);
        ItemBag::add_item(chest.clone(), "potion".into(), 1);
        self.key(Key::DOWN);
        self.key(Key::SPACE);
        say(&["CHANGED", &at(&chest, "sword")]);
        self.key(Key::ESCAPE);
        self.key(Key::UP);
        // A gamepad: Y picks up, X turns, A puts down, and then A chooses.
        self.pad(JoyButton::Y);
        self.pad(JoyButton::DPAD_DOWN);
        self.pad(JoyButton::X);
        self.pad(JoyButton::A);
        say(&["OUT", &at(&chest, "sword")]);
        self.pad(JoyButton::X);
        self.pad(JoyButton::A);
        say(&["PAD", &at(&chest, "sword")]);
        self.pad(JoyButton::A);
        other.bind_mut().set_cell_size(4);
        say(&["CELL", &other.bind().get_cell_size().to_string()]);
    }

    /// The item under the cursor goes and another takes its slot: it is told again.
    fn retold(&mut self) {
        let Some((_, other, _, chest)) = self.held() else {
            return;
        };
        self.motion(right(0, 0), false);
        let told = other
            .signals()
            .item_focused()
            .connect(|index| say(&["FOCUSED", &(index >= 0).to_string()]));
        ItemBag::take_items(chest.clone(), "gem".into(), 1);
        ItemBag::add_item_at(chest, "potion".into(), 1, 0, 0);
        told.disconnect();
    }

    /// A record loaded while an item is carried says the revision the hand was taken at, and
    /// names another item in its place: the hand does not move it.
    fn loaded(&mut self) {
        let Some((_, mut other, _, chest)) = self.held() else {
            return;
        };
        let record = chest.bind().save_bytes();
        ItemBag::add_item_at(chest.clone(), "gem".into(), 1, 3, 1);
        let later = chest.bind().save_bytes();
        ItemBag::load_bytes(chest.clone(), record);
        ItemBag::add_item_at(chest.clone(), "potion".into(), 1, 3, 1);
        other.grab_focus();
        self.motion(right(3, 1), false);
        self.key(Key::SPACE);
        ItemBag::load_bytes(chest.clone(), later);
        self.key(Key::LEFT);
        self.key(Key::SPACE);
        say(&["LOADED", &at(&chest, "gem")]);
        self.key(Key::ESCAPE);
    }
}

#[derive(Clone, Copy)]
enum Turn {
    Key,
    Mouse,
}

#[godot_api]
impl INode for GridDriver {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        match self.frame {
            1 => self.set_up(),
            4 => self.mouse(),
            7 => self.keys(),
            10 => self.retold(),
            11 => self.loaded(),
            12 => {
                let Some((grid, other, hero, _)) = self.held() else {
                    return;
                };
                ItemBag::add_item_at(hero, "sword".into(), 1, 0, 0);
                self.drawn = vec![grid, other];
            }
            13..=25 => self.redraws(self.frame - 13),
            26 => {
                // The same again with an item carried by keys, so that its target is drawn.
                if let Some(grid) = self.drawn.first_mut() {
                    grid.grab_focus();
                }
                for _ in 0..3 {
                    self.key(Key::LEFT);
                    self.key(Key::UP);
                }
                self.key(Key::SPACE);
            }
            27..=39 => self.redraws(self.frame - 27),
            40 => {
                self.key(Key::ESCAPE);
                let drawn: Vec<String> = self.counted.iter().map(u64::to_string).collect();
                say(&["DRAWN", &drawn.join(" ")]);
                self.pointed();
            }
            43 => {
                // A bag that is gone leaves an empty grid.
                let Some((mut grid, _, _, mut chest)) = self.held() else {
                    return;
                };
                chest.queue_free();
                grid.bind_mut().set_bag(None);
            }
            46 => {
                let Some(shown) = self.shown.clone() else {
                    return;
                };
                let grid = shown.try_get_node_as::<ItemGrid>("Right");
                let focused = grid.map(|grid| grid.bind().focused_item());
                say(&["EMPTY", &format!("{focused:?}")]);
                say(&["DONE"]);
                self.base().get_tree().quit();
            }
            _ => {}
        }
    }
}
