//! Loot as Unreal: a death rolls every `Pickup` row, what comes out pops evenly
//! around the body, bobs and turns, and is taken by walking over it, whether or
//! not it restores anything. Nothing of it is saved.

use gas_core::values::RandomSource;
use godot::classes::{Area3D, Node3D, PackedScene};
use godot::global::godot_error;
use godot::prelude::*;
use godot::tools::try_load;

use super::director::{Context, EncounterDirector};
use super::rules;
use crate::data::{self, PickupRow};
use crate::modules::loot::{self, Tier};

/// A pickup of the floor.
pub struct Loose {
    node: Gd<Node3D>,
    row: PickupRow,
    /// The level of the enemy that left it.
    level: f64,
    from: Vector3,
    rest: Vector3,
    age: f64,
}

/// A draw of the stream GAS rolls its own effects with.
pub(super) fn draw() -> Option<f64> {
    let drawn = gas_godot::with_world(|world| world.random_stream().map(|stream| stream.randf()));
    drawn.ok().flatten().map(f64::from)
}

/// A row that names no effect is not in the game yet, so it never drops.
fn tiers() -> impl Iterator<Item = Tier<'static>> {
    data::pickup::names().iter().filter_map(|name| {
        let row = data::pickup::row(name)?;
        (!row.effect.is_empty()).then_some(Tier {
            name,
            chance: row.drop_chance,
            max: row.drop_max,
        })
    })
}

/// What the effect of `row` restores: its curve at `level`, or its number.
fn amount(row: &PickupRow, level: f64) -> Option<f64> {
    if row.amount_curve.is_empty() {
        return Some(row.amount);
    }
    let curve = data::curve::row(&row.amount_curve)?;
    let at = curve.values.get(level.max(0.0) as usize);
    at.or_else(|| curve.values.last()).copied()
}

impl EncounterDirector {
    /// The loot of one body that stood at `at`, looking along `ahead`.
    pub(super) fn drop_loot(&mut self, context: &Context, level: f64, at: Vector3, ahead: Vector3) {
        let Some(items) = loot::roll(tiers(), draw) else {
            godot_error!("encounters: the loot was not rolled");
            return;
        };
        let Some(distance) = rules::constant("LootPopDistance") else {
            return;
        };
        let count = items.len();
        let ahead = Vector3::new(ahead.x, 0.0, ahead.z).try_normalized();
        let ahead = ahead.unwrap_or(Vector3::FORWARD);
        for (index, name) in items.into_iter().enumerate() {
            let turn = std::f32::consts::TAU * index as f32 / count as f32;
            let aside = ahead.rotated(Vector3::UP, turn) * distance as f32;
            let rest = context.floor(at + aside);
            let Some(row) = data::pickup::row(name) else {
                continue;
            };
            let scene = try_load::<PackedScene>(&GString::from(row.scene.as_str()));
            let Some(mut node) = scene
                .ok()
                .and_then(|scene| scene.try_instantiate_as::<Node3D>())
            else {
                godot_error!("encounters: no scene for {name}");
                continue;
            };
            node.set_position(context.sector.to_local(at));
            let mut sector = context.sector.clone();
            {
                let _open = self.base_mut();
                sector.add_child(&node);
            }
            self.loose.push(Loose {
                node,
                row,
                level,
                from: at,
                rest,
                age: 0.0,
            });
        }
    }

    /// Moves what lies on the floor and gives the player what it walks over.
    pub(super) fn step_pickups(&mut self, context: &Context, delta: f64) {
        if self.loose.is_empty() {
            return;
        }
        let Some(seconds) = rules::constant("LootPopSeconds") else {
            return;
        };
        let player = context.living_player();
        self.loose.retain_mut(|held| {
            if !held.node.is_instance_valid() {
                return false;
            }
            held.age += delta;
            let part = (held.age / seconds.max(delta)).min(1.0);
            let mut at = held.from.lerp(held.rest, part as f32);
            if part >= 1.0 {
                let swing = (held.age * held.row.bob_rate).sin();
                at.y += (held.row.bob_amplitude * swing) as f32;
            }
            held.node.set_position(context.sector.to_local(at));
            let turn = held.row.rotation_degrees_per_second.to_radians() * delta;
            held.node.rotate_y(turn as f32);
            // As Unreal, it is taken only once it has landed.
            let Some(player) = player.filter(|_| part >= 1.0) else {
                return true;
            };
            let body = player.body.instance_id();
            let over = held.node.try_get_node_as::<Area3D>("Area").is_some_and(|area| {
                area.get_overlapping_bodies()
                    .iter_shared()
                    .any(|other| other.instance_id() == body)
            });
            if !over {
                return true;
            }
            let Some(amount) = amount(&held.row, held.level) else {
                godot_error!("encounters: no Curve row {}", held.row.amount_curve);
                return true;
            };
            let effect = held.row.effect.as_str();
            let caller = Some(("Caller.Heal", amount));
            if !player.asc.apply_to(&player.asc, effect, caller) {
                godot_error!("encounters: {effect} was refused");
                return true;
            }
            player.asc.cue("Cue.Pickup");
            held.node.queue_free();
            false
        });
    }
}
