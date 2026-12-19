//! The classes of the measurement as a careful person writes them.

use godot::classes::{Area2D, CharacterBody2D, IArea2D, ICharacterBody2D, Input};
use godot::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicI64, Ordering};

static MADE: AtomicI64 = AtomicI64::new(0);
static HELD: AtomicI64 = AtomicI64::new(0);

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        HELD.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        HELD.fetch_sub(1, Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

#[derive(GodotClass)]
#[class(init, base=RefCounted)]
pub struct HandCount {}

#[godot_api]
impl HandCount {
    /// How many blocks this library asked for so far.
    #[func]
    fn made() -> i64 {
        MADE.load(Ordering::Relaxed)
    }

    /// How many of them it has not given back.
    #[func]
    fn held() -> i64 {
        HELD.load(Ordering::Relaxed)
    }
}

#[derive(GodotClass)]
#[class(init, base=CharacterBody2D)]
pub struct HandHero {
    #[export]
    #[init(val = 200.0)]
    speed: f64,
    #[init(val = ["left", "right", "up", "down"].map(StringName::from))]
    actions: [StringName; 4],
    base: Base<CharacterBody2D>,
}

#[godot_api]
impl HandHero {
    #[signal]
    fn moved(speed: f64);
}

#[godot_api]
impl ICharacterBody2D for HandHero {
    fn physics_process(&mut self, _delta: f64) {
        let [left, right, up, down] = &self.actions;
        let axis = Input::singleton().get_vector(left, right, up, down);
        let velocity = axis * self.speed as f32;
        if !velocity.is_finite() {
            godot::global::push_error(&["not finite".to_variant()]);
            return;
        }
        self.base_mut().set_velocity(velocity);
        self.base_mut().move_and_slide();
        let speed = self.speed;
        self.signals().moved().emit(speed);
    }
}

#[derive(GodotClass)]
#[class(init, base=Area2D)]
pub struct HandBullet {
    base: Base<Area2D>,
}

#[godot_api]
impl IArea2D for HandBullet {
    fn physics_process(&mut self, delta: f64) {
        let way = delta * 200.0;
        if !way.is_finite() {
            godot::global::push_error(&["not finite".to_variant()]);
            return;
        }
        self.base_mut().translate(Vector2::new(way as f32, 0.0));
    }
}

#[derive(GodotClass)]
#[class(init, base=Node2D)]
pub struct HandWorker {
    base: Base<Node2D>,
}

#[godot_api]
impl HandWorker {
    #[func]
    fn mix(&mut self, times: i64) -> i64 {
        match mixed(times) {
            Some(sum) => sum,
            None => {
                godot::global::push_error(&["overflow".to_variant()]);
                0
            }
        }
    }

    #[func]
    fn walk(&mut self, times: i64) -> f64 {
        for _ in 0..times {
            self.base_mut().translate(Vector2::new(0.5, 0.0));
        }
        f64::from(self.base().get_position().x)
    }

    #[func]
    fn label(&mut self, times: i64) -> i64 {
        for _ in 0..times {
            self.base_mut()
                .set_editor_description("a label that stays the same");
        }
        1
    }
}

fn mixed(times: i64) -> Option<i64> {
    let mut items: Vec<i64> = Vec::new();
    for index in 0..100 {
        items.push(index);
    }
    let mut sum = 0_i64;
    for index in 0..times {
        let at = usize::try_from(index.checked_rem(100)?).ok()?;
        let item = items.get(at).copied();
        sum = sum.checked_add(item.map_or(0, |held| held))?;
        if let Some(held) = items.get_mut(at) {
            *held = held.checked_add(1)?;
        }
    }
    Some(sum)
}
