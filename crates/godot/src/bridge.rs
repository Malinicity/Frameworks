use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=RefCounted)]
struct FrameworksBridge {
    value: i64,
    base: Base<RefCounted>,
}

#[godot_api]
impl FrameworksBridge {
    #[func]
    fn set_value(&mut self, value: i64) {
        self.value = value;
    }

    #[func]
    fn get_value(&self) -> i64 {
        self.value
    }

    #[func(virtual, gd_self)]
    fn resolve(this: Gd<Self>) -> i64 {
        this.bind().value
    }

    // Dispatch without holding a Rust object guard across the script call.
    #[func(gd_self)]
    fn evaluate(this: Gd<Self>) -> i64 {
        Self::resolve(this)
    }
}
