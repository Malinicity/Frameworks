//! Who is playing on a mixer. One claim at a time: a later one takes the
//! mixer, and the earlier finds out that it no longer holds it.

use godot::classes::AnimationMixer;
use godot::prelude::*;
use std::cell::Cell;

const META: &str = "gas_core_animation_owner";

thread_local! {
    static NEXT: Cell<i64> = const { Cell::new(1) };
}

pub struct Claim {
    mixer: Gd<AnimationMixer>,
    token: i64,
}

impl Claim {
    pub fn take(mixer: &Gd<AnimationMixer>) -> Self {
        let token = NEXT.replace(NEXT.get().wrapping_add(1));
        mixer.clone().set_meta(META, &token.to_variant());
        Self {
            mixer: mixer.clone(),
            token,
        }
    }

    pub fn holds(&self) -> bool {
        self.mixer.is_instance_valid()
            && self.mixer.has_meta(META)
            && self.mixer.get_meta(META).try_to::<i64>().ok() == Some(self.token)
    }

    pub fn release(&self) {
        if self.holds() {
            self.mixer.clone().remove_meta(META);
        }
    }
}
