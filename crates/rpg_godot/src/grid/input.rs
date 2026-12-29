//! What the mouse, the keyboard and a gamepad do on a grid.

use super::{ItemGrid, hand};
use gas_godot::Tell;
use godot::classes::{
    InputEvent, InputEventJoypadButton, InputEventKey, InputEventMouseButton,
    InputEventMouseMotion, InputMap,
};
use godot::global::{JoyButton, Key, MouseButton};
use godot::prelude::*;

impl ItemGrid {
    /// Puts the cursor on `cell` and tells when another item is under it.
    pub(super) fn point(&mut self, cell: (u8, u8)) {
        self.cursor = cell;
        self.base_mut().queue_redraw();
        self.tell_focus();
    }

    fn activate(&mut self) {
        let index = self.index_at(self.cursor);
        if index >= 0 {
            self.tell(self.keys.activated.clone(), |_| [index.to_variant()]);
        }
    }

    /// The cell one step from the cursor, when the grid has it.
    fn step(&self, across: i16, down: i16) -> Option<(u8, u8)> {
        let grid = self.grid()?;
        let x = u8::try_from(i16::from(self.cursor.0) + across).ok()?;
        let y = u8::try_from(i16::from(self.cursor.1) + down).ok()?;
        (x < grid.width && y < grid.height).then_some((x, y))
    }

    pub(super) fn pointed(&mut self, event: Gd<InputEvent>) {
        if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>() {
            let cell = self.cell_at(motion.get_position());
            // Drawn again only when the pointer reaches another cell.
            if let Some(cell) = cell.filter(|cell| !self.hovered || *cell != self.cursor) {
                self.hovered = true;
                self.point(cell);
            }
            return;
        }
        if let Ok(button) = event.clone().try_cast::<InputEventMouseButton>() {
            let left = button.get_button_index() == MouseButton::LEFT && button.is_pressed();
            if let Some(cell) = self.cell_at(button.get_position()).filter(|_| left) {
                // The mouse takes over from an item carried with keys.
                if hand::held().is_some_and(|held| !held.dragged) {
                    self.let_go();
                }
                self.point(cell);
                if button.is_double_click() {
                    self.activate();
                }
            }
            return;
        }
        // While the mouse has an item, keys and buttons can only turn it.
        if hand::held().is_some_and(|held| held.dragged) {
            return;
        }
        let pressed = self.keys.steps.iter().find(|(action, ..)| {
            let pressed = event.is_action_pressed_ex(action);
            pressed.allow_echo(true).done()
        });
        if let Some((across, down)) = pressed.map(|(_, across, down)| (*across, *down)) {
            // At an edge the event goes on, so that the focus can leave.
            if let Some(cell) = self.step(across, down) {
                self.point(cell);
                self.base_mut().accept_event();
            }
            return;
        }
        // The engine gives the accept and cancel actions no button of a gamepad.
        let pad = event.clone().try_cast::<InputEventJoypadButton>();
        let pad = pad.ok().filter(|button| button.is_pressed());
        let pad = pad.map(|button| button.get_button_index());
        let accepts = event.is_action_pressed(&self.keys.accept) || pad == Some(JoyButton::A);
        let cancels = event.is_action_pressed(&self.keys.cancel) || pad == Some(JoyButton::B);
        if event.is_action_pressed(&self.keys.select) && self.toggle_hand() {
            self.base_mut().accept_event();
        } else if accepts {
            if hand::held().is_some() {
                self.put();
            } else {
                self.activate();
            }
            self.base_mut().accept_event();
        } else if cancels && hand::held().is_some() {
            self.let_go();
            self.base_mut().accept_event();
        }
    }

    /// Whether `event` asks to turn the item in hand.
    fn asks_to_turn(&self, event: &Gd<InputEvent>, dragged: bool) -> bool {
        let action = &self.rotate_action;
        if !action.is_empty() && InputMap::singleton().has_action(action) {
            return event.is_action_pressed(action);
        }
        if let Ok(key) = event.clone().try_cast::<InputEventKey>() {
            return key.is_pressed() && !key.is_echo() && key.get_keycode() == Key::R;
        }
        if let Ok(button) = event.clone().try_cast::<InputEventJoypadButton>() {
            return button.is_pressed() && button.get_button_index() == JoyButton::X;
        }
        let mouse = event.clone().try_cast::<InputEventMouseButton>();
        dragged
            && mouse.is_ok_and(|button| {
                button.is_pressed() && button.get_button_index() == MouseButton::RIGHT
            })
    }

    /// Turns the item in hand. It is seen before the controls are, so that a button held
    /// during a drag does not end it. A drag is turned by the grid it came from, keys by the
    /// grid with the focus.
    pub(super) fn turned_in_hand(&mut self, event: &Gd<InputEvent>) {
        let Some(mut held) = hand::held() else {
            return;
        };
        let mine = if held.dragged {
            held.grid == self.base().instance_id()
        } else {
            self.base().has_focus()
        };
        if !mine || !self.asks_to_turn(event, held.dragged) {
            return;
        }
        let may_turn = self.grid().is_some_and(|grid| grid.may_turn);
        if may_turn && held.size.0 != held.size.1 {
            held.turn();
            hand::hold(Some(held));
            if let Some(mut preview) = self.preview.clone().filter(Gd::is_instance_valid) {
                self.dress_preview(&mut preview, &held);
            }
            self.redraw_all();
        }
        if let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_input_as_handled();
        }
    }
}
