//! `CastClip`, a child of a character visual: when a cast starts it gives the
//! machine of its parent the number of the clip to play, from the `SpellClip`
//! table. A row with several numbers is played in turn.

use godot::classes::{INode, Node};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct CastClip {
    /// Whether the parent was casting on the frame before.
    casting: bool,
    /// How many casts of a row with several numbers have started.
    turn: usize,
    base: Base<Node>,
}

#[godot_api]
impl INode for CastClip {
    fn ready(&mut self) {
        // The machine of the parent reads the number on the same frame.
        self.base_mut().set_process_priority(-1);
    }

    fn process(&mut self, _delta: f64) {
        let Some(mut visual) = self.base().get_parent() else {
            return;
        };
        let casting = visual.get("cast").try_to::<bool>().unwrap_or(false);
        if casting && !self.casting {
            let spell = visual.get("spell").try_to::<GString>().unwrap_or_default();
            let number = self.pick(&spell.to_string());
            visual.set("variant", &number.to_variant());
        }
        self.casting = casting;
    }
}

impl CastClip {
    fn pick(&mut self, spell: &str) -> f64 {
        let Some(row) = crate::data::spell_clip::row(spell) else {
            return 0.0;
        };
        let Some(at) = self.turn.checked_rem(row.variants.len()) else {
            return 0.0;
        };
        if row.variants.len() > 1 {
            self.turn = self.turn.wrapping_add(1);
        }
        let number = row.variants.get(at).copied().unwrap_or(0);
        i32::try_from(number).map_or(0.0, f64::from)
    }
}
