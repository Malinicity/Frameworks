//! A control that shows the items of one bag on its cells and lets them be moved
//! by the mouse, the keyboard or a gamepad.
//!
//! It holds no items. It reads its bag to draw and asks it for every change, so
//! the bag stays the only writer of what it holds.

use crate::ItemBag;
use crate::content::{fail, whole};
use gas_godot::Tell;
use godot::builtin::VarDictionary;
use godot::classes::control::FocusMode;
use godot::classes::notify::ControlNotification;
use godot::classes::{Control, IControl, InputEvent};
use godot::prelude::*;
use inventory_core::{Grid, ItemId};
use keys::Keys;
use std::cell::Cell;

mod cells;
mod draw;
mod hand;
mod input;
mod keys;

/// What `item_rect` answers for no item.
const NO_FRAME: Rect2 = Rect2::new(Vector2::ZERO, Vector2::ZERO);

#[derive(GodotClass)]
#[class(base=Control)]
pub struct ItemGrid {
    base: Base<Control>,
    /// The bag whose items it shows.
    #[var(get = get_bag, set = set_bag)]
    bag: Option<Gd<ItemBag>>,
    /// The side of a cell, in pixels.
    #[export]
    #[var(get = get_cell_size, set = set_cell_size)]
    cell_size: i32,
    /// Whether items can be picked up here and dropped here.
    #[export]
    #[var(pub)]
    editable: bool,
    /// The input action that turns the item in hand. Without one of this name it is the key R,
    /// the button X of a gamepad and, while dragging, the right mouse button.
    #[export]
    #[var(pub)]
    rotate_action: StringName,
    cursor: (u8, u8),
    /// Whether the mouse rests on it.
    hovered: bool,
    /// The cell an item dragged by the mouse is over; told by the engine's question.
    over: Cell<Option<(u8, u8)>>,
    /// The item last told as focused.
    told: Option<ItemId>,
    /// What follows the pointer while an item of this grid is dragged.
    preview: Option<Gd<Control>>,
    keys: Keys,
    /// The picture and the name of each kind of item drawn so far.
    looks: Vec<draw::Look>,
    /// The count drawn last in each slot of the bag, as the engine writes it.
    counts: Vec<(u32, GString)>,
}

#[godot_api]
impl ItemGrid {
    /// The cursor moved to another item, or to an empty cell (-1).
    #[signal]
    pub fn item_focused(index: i64);

    /// The item was chosen: accept on it, or a double click.
    #[signal]
    pub fn item_activated(index: i64);

    /// An item was put somewhere else on this grid; its index in this grid's bag.
    #[signal]
    pub fn item_moved(index: i64);

    /// The item in hand could not be put here; its index where it was.
    #[signal]
    pub fn move_refused(index: i64);

    #[func]
    pub fn get_bag(&self) -> Option<Gd<ItemBag>> {
        self.live_bag()
    }

    #[func]
    pub fn set_bag(&mut self, bag: Option<Gd<ItemBag>>) {
        if let Some(mut old) = self.live_bag() {
            self.watch(&mut old, false);
        }
        let new = bag.as_ref().filter(|bag| bag.is_instance_valid());
        if let Some(mut new) = new.cloned() {
            self.watch(&mut new, true);
        }
        self.bag = bag;
        self.looks.clear();
        self.counts.clear();
        self.told = None;
        self.base_mut().update_minimum_size();
        self.base_mut().queue_redraw();
    }

    #[func]
    pub fn get_cell_size(&self) -> i32 {
        self.cell_size
    }

    /// From 8 to 512 pixels.
    #[func]
    pub fn set_cell_size(&mut self, size: i32) {
        if !u16::try_from(size).is_ok_and(|size| cells::CELLS.contains(&size)) {
            fail(&[cells::CELL_REFUSED]);
            return;
        }
        self.cell_size = size;
        self.base_mut().update_minimum_size();
        self.base_mut().queue_redraw();
    }

    /// The item under the cursor, or -1.
    #[func]
    pub fn focused_item(&self) -> i64 {
        self.index_at(self.cursor)
    }

    /// The frame the item of that index is drawn in, in the grid's own pixels, or an empty
    /// one when no item on the grid has it. For a game that draws over an item.
    #[func]
    pub fn item_rect(&self, index: i64) -> Rect2 {
        let Some(bag) = self.live_bag() else {
            return NO_FRAME;
        };
        let held = bag.bind();
        let found = held.id_of(index).and_then(|id| {
            let inventory = held.inventory.as_ref()?;
            let at = inventory.get(id)?.at?;
            let size = inventory.footprint(id)?;
            Some(draw::frame(self.cell_size as f32, (at.x, at.y), size))
        });
        match found {
            Some(rect) => rect,
            None => NO_FRAME,
        }
    }

    /// The bag changed: another item may be under the cursor that is shown.
    #[func]
    fn retell(&mut self) {
        if self.hovered || self.base().has_focus() {
            self.tell_focus();
        } else {
            self.told = None;
        }
    }
}

impl ItemGrid {
    fn live_bag(&self) -> Option<Gd<ItemBag>> {
        // Asked before it is copied: a copy of what was freed is a fault of the engine binding.
        let live = self.bag.as_ref().filter(|bag| bag.is_instance_valid());
        live.cloned()
    }

    /// The grid of the bag it shows.
    fn grid(&self) -> Option<Grid> {
        let bag = self.live_bag()?;
        let held = bag.bind();
        held.inventory.as_ref()?.rules().grid
    }

    /// The item that covers `cell`.
    fn item_under(&self, (x, y): (u8, u8)) -> Option<ItemId> {
        let bag = self.live_bag()?;
        let held = bag.bind();
        held.inventory.as_ref()?.item_at(x, y)
    }

    /// The index of the item that covers `cell`, or -1.
    fn index_at(&self, cell: (u8, u8)) -> i64 {
        self.item_under(cell).map_or(-1, |id| whole(id.index()))
    }

    /// Tells the item under the cursor when it is another than the one told last.
    fn tell_focus(&mut self) {
        let under = self.item_under(self.cursor);
        if under == self.told {
            return;
        }
        self.told = under;
        let index = under.map_or(-1, |id| whole(id.index()));
        self.tell(self.keys.focused.clone(), |_| [index.to_variant()]);
    }

    /// The cell at a point of this control.
    fn cell_at(&self, at: Vector2) -> Option<(u8, u8)> {
        let grid = self.grid()?;
        let side = self.cell_size as f32;
        if at.x < 0.0 || at.y < 0.0 {
            return None;
        }
        let (x, y) = ((at.x / side).floor(), (at.y / side).floor());
        (x < f32::from(grid.width) && y < f32::from(grid.height)).then_some((x as u8, y as u8))
    }

    /// Redraws this grid when its bag changes, or stops doing so.
    fn watch(&mut self, bag: &mut Gd<ItemBag>, on: bool) {
        let this = self.to_gd();
        let redraw = Callable::from_object_method(&this, "queue_redraw");
        let resize = Callable::from_object_method(&this, "update_minimum_size");
        let retell = Callable::from_object_method(&this, "retell");
        for (signal, call) in [
            ("items_changed", &redraw),
            ("items_changed", &resize),
            ("items_changed", &retell),
            ("ready", &redraw),
            ("ready", &resize),
            ("tree_exited", &redraw),
        ] {
            if bag.is_connected(signal, call) == on {
                continue;
            }
            if !on {
                bag.disconnect(signal, call);
            } else if bag.connect(signal, call) != godot::global::Error::OK {
                fail(&["RPG: an item grid cannot follow its bag."]);
            }
        }
    }

    /// Lets go of the item in hand when it was taken from this grid.
    fn drop_own(&mut self) {
        let me = self.base().instance_id();
        if hand::held().is_some_and(|held| held.grid == me) {
            self.let_go();
        }
    }

    /// Every grid of the scene draws again: the item in hand changed.
    fn redraw_all(&mut self) {
        if self.base().is_inside_tree() {
            let mut tree = self.base().get_tree();
            tree.call_group(&self.keys.grids, &self.keys.redraw, &[]);
        } else {
            self.base_mut().queue_redraw();
        }
    }
}

#[godot_api]
impl IControl for ItemGrid {
    fn init(base: Base<Control>) -> Self {
        Self {
            base,
            bag: None,
            cell_size: i32::from(cells::CELL),
            editable: true,
            rotate_action: StringName::default(),
            cursor: (0, 0),
            hovered: false,
            over: Cell::new(None),
            told: None,
            preview: None,
            keys: Keys::new(),
            looks: Vec::new(),
            counts: Vec::new(),
        }
    }

    fn on_notification(&mut self, what: ControlNotification) {
        match what {
            // Before whoever makes one can say otherwise.
            ControlNotification::POSTINITIALIZE => {
                self.base_mut().set_focus_mode(FocusMode::ALL);
            }
            ControlNotification::READY => {
                let grids = self.keys.grids.clone();
                self.base_mut().add_to_group(&grids);
                self.base_mut().update_minimum_size();
            }
            ControlNotification::FOCUS_ENTER => {
                self.told = None;
                self.point(self.cursor);
            }
            ControlNotification::FOCUS_EXIT => self.base_mut().queue_redraw(),
            ControlNotification::MOUSE_EXIT => {
                self.hovered = false;
                self.over.set(None);
                self.base_mut().queue_redraw();
            }
            ControlNotification::DRAG_END => self.drag_ended(),
            // An item taken from a grid that is closed is let go.
            ControlNotification::EXIT_TREE => self.drop_own(),
            ControlNotification::VISIBILITY_CHANGED if !self.base().is_visible_in_tree() => {
                self.drop_own();
            }
            _ => {}
        }
    }

    fn get_minimum_size(&self) -> Vector2 {
        let side = self.cell_size as f32;
        self.grid().map_or(Vector2::ZERO, |grid| {
            Vector2::new(f32::from(grid.width), f32::from(grid.height)) * side
        })
    }

    fn draw(&mut self) {
        self.paint();
    }

    fn gui_input(&mut self, event: Gd<InputEvent>) {
        self.pointed(event);
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        self.turned_in_hand(&event);
    }

    fn get_drag_data(&mut self, at_position: Vector2) -> Variant {
        self.dragged_from(at_position)
            .map_or_else(Variant::nil, |serial| {
                let mut data = VarDictionary::new();
                data.set(&self.keys.dragged, serial);
                data.to_variant()
            })
    }

    fn can_drop_data(&self, at_position: Vector2, data: Variant) -> bool {
        let cell = self.cell_at(at_position);
        let carried = hand::carried(&data, &self.keys.dragged);
        let taken = self.editable && cell.is_some() && carried.is_some();
        self.over.set(cell.filter(|_| taken));
        self.to_gd().upcast::<Control>().queue_redraw();
        taken
    }

    fn drop_data(&mut self, at_position: Vector2, data: Variant) {
        let cell = self.cell_at(at_position);
        if let (Some(cell), Some(_)) = (cell, hand::carried(&data, &self.keys.dragged)) {
            self.cursor = cell;
            self.put();
        }
    }
}
