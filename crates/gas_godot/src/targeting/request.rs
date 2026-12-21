//! What is asked of the physics of a world: a line, or a ball.

use gas_core::targeting::TargetFilter;

/// Every layer.
pub const ALL_LAYERS: u32 = u32::MAX;

/// A line from one point to another.
#[derive(Clone, Debug)]
pub struct Ray<V> {
    pub from: V,
    pub to: V,
    pub mask: u32,
    pub bodies: bool,
    pub areas: bool,
    pub filter: Option<TargetFilter>,
}

impl<V: Default> Default for Ray<V> {
    fn default() -> Self {
        Self {
            from: V::default(),
            to: V::default(),
            mask: ALL_LAYERS,
            bodies: true,
            areas: false,
            filter: None,
        }
    }
}

/// A circle or a sphere, by its centre and radius.
#[derive(Clone, Debug)]
pub struct Sweep<V> {
    pub center: V,
    pub radius: f32,
    pub mask: u32,
    pub bodies: bool,
    pub areas: bool,
    pub filter: Option<TargetFilter>,
    pub most: usize,
}

impl<V: Default> Default for Sweep<V> {
    fn default() -> Self {
        Self {
            center: V::default(),
            radius: 0.0,
            mask: ALL_LAYERS,
            bodies: true,
            areas: false,
            filter: None,
            most: 256,
        }
    }
}
