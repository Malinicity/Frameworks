//! Whether a navigation map holds its regions yet. Godot makes maps and regions
//! over the first frames, on threads of its own, and until then a map answers
//! as if there were nowhere to walk.

use godot::classes::{NavigationServer2D, NavigationServer3D};
use godot::obj::Singleton;
use godot::prelude::*;

/// Maps found whole, each at the iteration it was: asked again when it changes.
#[derive(Default)]
pub(crate) struct Maps {
    whole: Vec<(Rid, u32)>,
}

impl Maps {
    /// Whether `map` was made and holds every enabled region given to it. A
    /// map with no region is made as it is: there is nowhere to walk.
    pub(crate) fn made_3d(&mut self, map: Rid, aside: f32) -> bool {
        let server = NavigationServer3D::singleton();
        self.made(map, server.map_get_iteration_id(map), || {
            server.map_get_regions(map).iter_shared().all(|region| {
                if !server.region_get_enabled(region) {
                    return true;
                }
                if server.region_get_iteration_id(region) == 0 {
                    return false;
                }
                let bounds = server.region_get_bounds(region);
                if bounds.size == Vector3::ZERO {
                    return true;
                }
                let on = server.region_get_closest_point(region, bounds.center());
                // An empty map answers the origin, so it must name a region too.
                server.map_get_closest_point_owner(map, on) != Rid::Invalid
                    && server.map_get_closest_point(map, on).distance_to(on) <= aside
            })
        })
    }

    /// The same for a flat world.
    pub(crate) fn made_2d(&mut self, map: Rid, aside: f32) -> bool {
        let server = NavigationServer2D::singleton();
        self.made(map, server.map_get_iteration_id(map), || {
            server.map_get_regions(map).iter_shared().all(|region| {
                if !server.region_get_enabled(region) {
                    return true;
                }
                if server.region_get_iteration_id(region) == 0 {
                    return false;
                }
                let bounds = server.region_get_bounds(region);
                if bounds.size == Vector2::ZERO {
                    return true;
                }
                let on = server.region_get_closest_point(region, bounds.center());
                // An empty map answers the origin, so it must name a region too.
                server.map_get_closest_point_owner(map, on) != Rid::Invalid
                    && server.map_get_closest_point(map, on).distance_to(on) <= aside
            })
        })
    }

    fn made(&mut self, map: Rid, iteration: u32, holds: impl FnOnce() -> bool) -> bool {
        // A map at no iteration has not been made at all.
        if iteration == 0 {
            return false;
        }
        if self.whole.contains(&(map, iteration)) {
            return true;
        }
        let whole = holds();
        if whole {
            self.whole.retain(|held| held.0 != map);
            self.whole.push((map, iteration));
        }
        whole
    }
}
