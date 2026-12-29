//! What warmed redraws and warmed events of a grid ask of the Rust allocator. The Debug
//! library counts what each thread asks; what the engine allocates on its side is not seen.
use crate::grid_driver::{GridDriver, left, say};
use godot::classes::{InputEvent, InputEventKey, InputEventMouseMotion};
use godot::global::{Key, MouseButton, MouseButtonMask};
use godot::prelude::*;

fn made() -> u64 {
    crate::native::heap::asked().0
}

impl GridDriver {
    /// Both grids draw again in each of these frames; the first ones warm them.
    pub(crate) fn redraws(&mut self, frame: i64) {
        if frame == 4 {
            self.before = made();
        }
        if frame == 12 {
            let spent = made() - self.before;
            self.counted.push(spent);
            return;
        }
        for grid in &mut self.drawn {
            grid.queue_redraw();
        }
    }

    /// The blocks asked for while `events` are sent again, after they were sent twice.
    fn events<T: Inherits<InputEvent>>(&self, events: &[Gd<T>]) -> u64 {
        let send = || {
            for event in events {
                self.send(event.clone());
            }
        };
        send();
        send();
        let before = made();
        send();
        send();
        made() - before
    }

    fn pointer(at: Vector2, held: bool) -> Gd<InputEventMouseMotion> {
        let mut event = InputEventMouseMotion::new_gd();
        event.set_position(at);
        event.set_global_position(at);
        if held {
            event.set_button_mask(MouseButtonMask::LEFT);
        }
        event
    }

    pub(crate) fn pointed(&mut self) {
        let Some((mut grid, ..)) = self.held() else {
            return;
        };
        let over = [left(0, 0), left(1, 0), left(2, 1), left(3, 2), left(1, 2)];
        let motions = over.map(|at| Self::pointer(at, false));
        say(&["MOTION", &self.events(&motions).to_string()]);
        grid.grab_focus();
        let keys = [Key::RIGHT, Key::DOWN, Key::LEFT, Key::UP].map(|key| {
            let mut event = InputEventKey::new_gd();
            event.set_keycode(key);
            event.set_physical_keycode(key);
            event.set_pressed(true);
            event
        });
        say(&["KEYS", &self.events(&keys).to_string()]);
        // The sword is dragged over the grid.
        self.motion(left(0, 0), false);
        self.button(left(0, 0), MouseButton::LEFT, true, false);
        self.motion(left(0, 0) + Vector2::new(20.0, 0.0), true);
        let dragged = over.map(|at| Self::pointer(at, true));
        say(&["DRAGGING", &self.events(&dragged).to_string()]);
        let outside = Vector2::new(700.0, 500.0);
        self.motion(outside, true);
        self.button(outside, MouseButton::LEFT, false, false);
    }
}
