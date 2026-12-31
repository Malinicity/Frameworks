//! Orbs that go out from the caster and come back, and burst beside it when
//! the spell says so.

use godot::classes::{INode3D, Node3D, PackedScene};
use godot::prelude::*;

use super::super::damage::Blow;
use super::super::world;
use super::{layers, show, strike_area, touching};

/// Orbs that go out and come back; a tween drives how far they are.
#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct RingStrike {
    pub(super) blow: Option<Blow>,
    /// The radial blow of an orb that bursts, and how near the caster it does.
    pub(super) bursting: Option<(Blow, f64)>,
    pub(super) orbs: Vec<Option<Gd<Node3D>>>,
    /// Metres from the centre.
    #[var]
    reach: f64,
    returning: bool,
    /// Shown where an orb bursts, else where the orbs come back to.
    pub(super) burst: Option<Gd<PackedScene>>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for RingStrike {
    fn physics_process(&mut self, _delta: f64) {
        let mut center = self.base().get_global_position();
        let (reach, phase) = (self.reach as f32, u16::from(self.returning));
        let Some(blow) = self.blow.as_mut() else {
            return;
        };
        if !blow.source.body.is_instance_valid() {
            return;
        }
        let Some(mut space) = blow.source.body.get_world_3d() else {
            return;
        };
        let home = blow.source.body.get_global_position() + blow.source.lift();
        // As Unreal, orbs that burst come back to where the caster is now.
        let apex = blow.motion.radius() as f32;
        if self.returning && self.bursting.is_some() && apex > 0.0 {
            center = center.lerp(home, 1.0 - reach / apex);
        }
        let near = self
            .bursting
            .as_ref()
            .filter(|_| self.returning)
            .map(|(_, near)| *near);
        let (mask, _) = layers(&blow.source);
        let sweep = blow.motion.row.sweep_radius;
        let count = self.orbs.len().max(1) as f32;
        let mut spent = Vec::new();
        for (index, orb) in self.orbs.iter_mut().enumerate() {
            let angle = std::f32::consts::TAU * index as f32 / count;
            let at = center + Vector3::new(angle.cos(), 0.0, angle.sin()) * reach;
            if !world::sees(&mut space, center, at)
                && let Some(mut gone) = orb.take()
            {
                gone.queue_free();
            }
            let Some(node) = orb.as_mut() else {
                continue;
            };
            node.set_global_position(at);
            for other in touching(&mut space, at, sweep, mask) {
                // Once for each phase, whichever orb touches.
                blow.land(&other, phase, None, 1.0);
            }
            if near.is_some_and(|near| f64::from((at - home).length()) <= near) {
                spent.push((index, at));
            }
        }
        for (index, at) in spent {
            self.burst_orb(index, at);
        }
    }
}

#[godot_api]
impl RingStrike {
    #[func]
    fn turn(&mut self) {
        self.returning = true;
    }

    #[func]
    fn finish(&mut self) {
        let at = self.base().get_global_position();
        if self.bursting.is_some() {
            // Orbs still out have come back to the caster.
            let home = self
                .bursting
                .as_ref()
                .filter(|(blow, _)| blow.source.body.is_instance_valid())
                .map(|(blow, _)| blow.source.body.get_global_position() + blow.source.lift());
            if let Some(home) = home {
                for index in 0..self.orbs.len() {
                    self.burst_orb(index, home);
                }
            }
        } else if let Some(under) = self.base().get_parent() {
            show(&self.burst, &under, at);
        }
        self.base_mut().queue_free();
    }

    /// The explosion of one orb, which is gone with it.
    fn burst_orb(&mut self, index: usize, at: Vector3) {
        let Some(mut orb) = self.orbs.get_mut(index).and_then(Option::take) else {
            return;
        };
        orb.queue_free();
        if let Some(under) = self.base().get_parent() {
            show(&self.burst, &under, at);
        }
        if let Some((blow, _)) = self.bursting.as_mut() {
            let ground = at - blow.source.lift();
            blow.origin = Some(ground);
            // Each orb is an explosion of its own.
            strike_area(blow, ground, index as u16);
        }
    }
}
