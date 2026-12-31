//! `CombatSession`, a child of the main node, in the group `session`: holds the
//! run being played and loads its sector with the one player. Its parent holds
//! the functions that read the tables. It loads nothing until told to.

use godot::classes::{Area3D, CharacterBody3D, INode, Node3D, PackedScene};
use godot::global::{godot_error, godot_print};
use godot::prelude::*;

use super::actor::{CombatActor, turn};
use crate::modules::domain_ids::{AnchorId, Sector};
use crate::modules::flow::run::Run;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct CombatSession {
    #[export]
    player_scene: Option<Gd<PackedScene>>,
    #[export]
    refuge_scene: Option<Gd<PackedScene>>,
    #[export]
    sector_a_scene: Option<Gd<PackedScene>>,
    /// Where a new game starts.
    #[export]
    start_anchor: GString,
    /// Seed of a new game; 0 takes the clock.
    #[export]
    seed: i64,
    pub run: Option<Run>,
    sector: Option<Gd<Node3D>>,
    player: Option<Gd<CharacterBody3D>>,
    portal: Option<AnchorId>,
    pub(crate) base: Base<Node>,
}

#[godot_api]
impl INode for CombatSession {
    fn enter_tree(&mut self) {
        self.base_mut().add_to_group("session");
    }
}

#[godot_api]
impl CombatSession {
    /// A hit or a heal to show as a floating number.
    #[signal]
    fn hit(position: Vector3, amount: f64, critical: bool, blocked: bool, heal: bool);
    /// Why a command of the player was refused, as a translation key.
    #[signal]
    fn refused(key: GString);
    #[signal]
    fn sector_entered(anchor: GString);
    /// The player reached a new level.
    #[signal]
    fn level_gained(level: i64);

    #[func]
    fn portal_entered(&mut self, body: Gd<Node3D>, anchor: GString) {
        let ours = self
            .player
            .as_ref()
            .is_some_and(|player| player.instance_id() == body.instance_id());
        if ours {
            self.portal = AnchorId::from_name(&anchor.to_string());
        }
    }
}

impl CombatSession {
    pub fn start_anchor(&self) -> Option<AnchorId> {
        AnchorId::from_name(&self.start_anchor.to_string())
    }

    pub fn new_seed(&self) -> u64 {
        if self.seed != 0 {
            return self.seed as u64;
        }
        godot::classes::Time::singleton().get_ticks_usec()
    }

    pub fn player(&self) -> Option<Gd<CharacterBody3D>> {
        self.player
            .clone()
            .filter(|player| player.is_instance_valid())
    }

    /// The portal the player walked into since the last call.
    pub fn take_portal(&mut self) -> Option<AnchorId> {
        self.portal.take()
    }

    /// The checkpoint the player stands in; its name is its anchor id.
    pub fn checkpoint_here(&self) -> Option<AnchorId> {
        let player = self.player()?;
        let checkpoints = self.sector.as_ref()?.get_node_or_null("Checkpoints")?;
        for child in checkpoints.get_children().iter_shared() {
            let name = child.get_name().to_string();
            let Ok(area) = child.try_cast::<Area3D>() else {
                continue;
            };
            let inside = area
                .get_overlapping_bodies()
                .iter_shared()
                .any(|body| body.instance_id() == player.instance_id());
            if inside {
                return AnchorId::from_name(&name);
            }
        }
        None
    }

    /// Remove the sector and the player; no actor of them survives the call.
    pub fn unload(&mut self) {
        let (sector, player) = (self.sector.take(), self.player.take());
        self.portal = None;
        let Some(mut main) = self.base().get_parent() else {
            return;
        };
        let _open = self.base_mut();
        let old = sector.into_iter().map(|node| node.upcast::<Node>());
        for mut node in old.chain(player.map(|node| node.upcast::<Node>())) {
            if node.is_instance_valid() {
                main.remove_child(&node);
                node.queue_free();
            }
        }
    }

    /// Load the sector of `anchor` with a fresh player: set up from its
    /// archetype row, or from the GAS record `gas` of a save.
    pub fn load(
        &mut self,
        run: Run,
        anchor: AnchorId,
        gas: Option<Vec<u8>>,
    ) -> Result<(), &'static str> {
        self.unload();
        self.run = Some(run);
        let scene = match anchor.sector() {
            Sector::Refuge => self.refuge_scene.clone(),
            Sector::SectorA => self.sector_a_scene.clone(),
        };
        let sector = scene
            .and_then(|scene| scene.try_instantiate_as::<Node3D>())
            .ok_or("no scene for the sector")?;
        let mut player = self
            .player_scene
            .as_ref()
            .and_then(|scene| scene.try_instantiate_as::<CharacterBody3D>())
            .ok_or("no player scene")?;
        let mut actor = player
            .try_get_node_as::<CombatActor>("Combat")
            .ok_or("the player scene has no Combat node")?;
        actor.bind_mut().restore = gas;
        let mut main = self.base().get_parent().ok_or("no main node")?;
        {
            // The actors and encounters call this node while they become ready.
            let _open = self.base_mut();
            main.add_child(&sector);
            main.add_child(&player);
        }
        // A checkpoint is its own place: it needs no marker under `Anchors`.
        let place = ["Anchors", "Checkpoints"].iter().find_map(|parent| {
            sector.try_get_node_as::<Node3D>(format!("{parent}/{}", anchor.name()).as_str())
        });
        match place {
            Some(marker) => {
                player.set_global_position(marker.get_global_position());
                // As an Unreal player start, a place looks along its +X.
                let forward = marker.get_global_basis() * Vector3::RIGHT;
                turn(&player, forward, 360.0);
            }
            None => godot_error!("combat: the sector has no anchor {}", anchor.name()),
        }
        player.set_velocity(Vector3::ZERO);
        if let Some(portals) = sector.get_node_or_null("Portals") {
            for child in portals.get_children().iter_shared() {
                let name = child.get_name().to_string();
                if let Ok(mut portal) = child.try_cast::<Area3D>() {
                    let call = self
                        .to_gd()
                        .callable("portal_entered")
                        .bind(&[GString::from(name.as_str()).to_variant()]);
                    portal.connect("body_entered", &call);
                }
            }
        }
        self.player = Some(player);
        self.sector = Some(sector);
        if !actor.bind().alive() {
            self.unload();
            return Err("the player could not be set up");
        }
        godot_print!("combat: entered {}", anchor.name());
        let name = [GString::from(anchor.name()).to_variant()];
        self.base_mut().emit_signal("sector_entered", &name);
        Ok(())
    }
}
