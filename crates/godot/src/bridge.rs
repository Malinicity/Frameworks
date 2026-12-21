use godot::prelude::*;

/// A value and what answers for it. The answer is a callable the consumer hands over, in Rust or
/// as a native Godot callable: the bridge keeps no other language's override.
#[derive(GodotClass)]
#[class(init, base=RefCounted)]
pub struct FrameworksBridge {
    value: i64,
    resolver: Option<Callable>,
    base: Base<RefCounted>,
}

#[godot_api]
impl FrameworksBridge {
    #[func]
    pub(crate) fn set_value(&mut self, value: i64) {
        self.value = value;
    }

    #[func]
    pub(crate) fn get_value(&self) -> i64 {
        self.value
    }

    /// What answers for the bridge from now on; the held value answers until one is set.
    #[func]
    pub(crate) fn set_resolver(&mut self, resolver: Callable) {
        self.resolver = Some(resolver);
    }

    /// The answer of the resolver, or the held value. The resolver may call back into the
    /// bridge, so no borrow of it is alive while the resolver runs.
    #[func(gd_self)]
    pub(crate) fn evaluate(this: Gd<Self>) -> i64 {
        let resolver = this.bind().resolver.clone();
        let Some(resolver) = resolver else {
            return this.bind().value;
        };
        match resolver.call(&[]).try_to::<i64>() {
            Ok(answer) => answer,
            Err(_) => this.bind().value,
        }
    }
}
