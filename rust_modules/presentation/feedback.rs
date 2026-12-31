//! `CombatFeedback`, a child of the player, as Unreal answers the player: the
//! outline of what is under the cursor, the floating damage numbers and the
//! level-up effect. Colours, scenes and materials are properties of the node.
//!
//! The outline is the one of Unreal's post process: the visible pixels of the
//! meshes are marked in the stencil, and the same meshes moved by the line
//! width to their eight neighbours colour only the pixels left unmarked.

use godot::classes::{
    Camera3D, CanvasLayer, CharacterBody3D, Control, INode, Label, Material, MeshInstance3D, Node,
    Node3D, PackedScene, PhysicsRayQueryParameters3D, ShaderMaterial,
};
use godot::global::godot_error;
use godot::prelude::*;

use crate::modules::combat::actor::CombatActor;
use crate::modules::combat::player::PlayerControl;
use crate::modules::combat::world;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct CombatFeedback {
    /// Marks the pixels of the highlighted meshes; draws nothing.
    #[export]
    outline_mark: Option<Gd<ShaderMaterial>>,
    /// Draws one of the eight moved copies; its `line_width` is in pixels.
    #[export]
    outline_line: Option<Gd<ShaderMaterial>>,
    /// Linear colour of the outline of an enemy.
    #[export]
    enemy_line: Vector3,
    /// Linear colour of the outline of a checkpoint or a stair.
    #[export]
    interactable_line: Vector3,
    /// Metres the ray through the mouse reaches.
    #[export]
    ray_length: f64,
    #[export]
    damage_text: Option<Gd<PackedScene>>,
    #[export]
    level_up: Option<Gd<PackedScene>>,
    /// Metres from the feet to the middle of a body.
    #[export]
    center_height: f64,
    #[export]
    number_color: Color,
    #[export]
    critical_color: Color,
    #[export]
    critical_text: GString,
    lines: Vec<Gd<ShaderMaterial>>,
    lit: Option<Gd<Node>>,
    numbers: Vec<(Gd<CanvasLayer>, Vector3)>,
    listening: bool,
    base: Base<Node>,
}

#[godot_api]
impl INode for CombatFeedback {
    fn ready(&mut self) {
        self.build_outline();
    }

    fn process(&mut self, _delta: f64) {
        self.listen();
        self.hover();
        self.place_numbers();
    }
}

#[godot_api]
impl CombatFeedback {
    #[func]
    fn on_hit(
        &mut self,
        position: Vector3,
        amount: f64,
        critical: bool,
        blocked: bool,
        heal: bool,
    ) {
        // Heals show no number.
        if heal {
            return;
        }
        let Some(text) = self
            .damage_text
            .as_ref()
            .and_then(|scene| scene.instantiate())
            .and_then(|node| node.try_cast::<CanvasLayer>().ok())
        else {
            godot_error!("feedback: damage_text is not a CanvasLayer scene");
            return;
        };
        let color = if critical {
            self.critical_color
        } else {
            self.number_color
        };
        // The words of Unreal's `WBP_DamageText`.
        let message = match (blocked, critical) {
            (true, true) => GString::from("Block! Crit!"),
            (true, false) => GString::from("Block!"),
            (false, true) => self.critical_text.clone(),
            (false, false) => GString::new(),
        };
        let number = GString::from(format!("{}", amount.round_ties_even()).as_str());
        for (path, words) in [
            ("Point/Damage/Text", number),
            ("Point/Message/Text", message),
        ] {
            if let Some(mut label) = text.try_get_node_as::<Label>(path) {
                label.set_text(&words);
                label.set_modulate(color);
            }
        }
        self.base_mut().add_child(&text);
        let at = position + Vector3::new(0.0, self.center_height as f32, 0.0);
        self.numbers.push((text, at));
        self.place_numbers();
    }

    /// The effect stands on the body and turns toward the camera.
    #[func]
    fn on_level(&mut self, _level: i64) {
        let Some(mut body) = self.body() else {
            return;
        };
        let Some(mut effect) = self
            .level_up
            .as_ref()
            .and_then(|scene| scene.instantiate())
            .and_then(|node| node.try_cast::<Node3D>().ok())
        else {
            godot_error!("feedback: level_up is not a Node3D scene");
            return;
        };
        body.add_child(&effect);
        effect.set_position(Vector3::new(0.0, self.center_height as f32, 0.0));
        if let Some(camera) = self.camera() {
            effect
                .look_at_ex(camera.get_global_position())
                .use_model_front(true)
                .done();
        }
    }
}

impl CombatFeedback {
    fn body(&self) -> Option<Gd<CharacterBody3D>> {
        self.base().get_parent()?.try_cast().ok()
    }

    fn camera(&self) -> Option<Gd<Camera3D>> {
        self.base().get_viewport()?.get_camera_3d()
    }

    /// The session tells of hits and levels; the player may be ready before it.
    fn listen(&mut self) {
        if self.listening {
            return;
        }
        let Some(mut session) = self.base().get_tree().get_first_node_in_group("session") else {
            return;
        };
        let me = self.to_gd();
        session.connect("hit", &me.callable("on_hit"));
        session.connect("level_gained", &me.callable("on_level"));
        self.listening = true;
    }

    fn build_outline(&mut self) {
        let (Some(mark), Some(line)) = (self.outline_mark.clone(), self.outline_line.clone()) else {
            godot_error!("feedback: the outline materials are missing");
            return;
        };
        let width = line.get_shader_parameter("line_width");
        let shader = line.get_shader();
        let priority = line.get_render_priority();
        let mut last = mark;
        for (x, y) in [
            (1.0, 0.0),
            (-1.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (1.0, -1.0),
            (-1.0, -1.0),
        ] {
            let mut copy = ShaderMaterial::new_gd();
            copy.set_shader(shader.as_ref());
            copy.set_render_priority(priority);
            copy.set_shader_parameter("line_width", &width);
            copy.set_shader_parameter("direction", &Vector2::new(x, y).to_variant());
            last.set_next_pass(&copy);
            self.lines.push(copy.clone());
            last = copy;
        }
    }

    /// The living enemy under the cursor, else the checkpoint or stair there.
    fn under_cursor(&self) -> Option<(Gd<Node>, Vector3)> {
        let body = self.body()?;
        // As Unreal, a stun blocks the cursor trace: nothing is highlighted.
        let own = body.try_get_node_as::<CombatActor>("Combat");
        if own.is_some_and(|actor| actor.bind().stunned()) {
            return None;
        }
        let rig = body.try_get_node_as::<PlayerControl>("Rig")?;
        let enemy = rig.bind().target().filter(|enemy| {
            enemy
                .try_get_node_as::<CombatActor>("Combat")
                .is_some_and(|actor| actor.bind().alive())
        });
        if let Some(enemy) = enemy {
            return Some((enemy.upcast(), self.enemy_line));
        }
        let camera = self.camera()?;
        let mouse = self.base().get_viewport()?.get_mouse_position();
        let from = camera.project_ray_origin(mouse);
        let to = from + camera.project_ray_normal(mouse) * self.ray_length as f32;
        let mut space = camera.get_world_3d()?.get_direct_space_state()?;
        let mut query = PhysicsRayQueryParameters3D::create(from, to)?;
        query.set_collision_mask(world::layer("Interactable"));
        query.set_collide_with_areas(true);
        let hit = space.intersect_ray(&query);
        let node = hit.get("collider")?.try_to::<Gd<Node>>().ok()?;
        Some((node, self.interactable_line))
    }

    fn hover(&mut self) {
        let wanted = self.under_cursor();
        let old = self
            .lit
            .as_ref()
            .filter(|node| node.is_instance_valid())
            .map(|node| node.instance_id());
        let new = wanted.as_ref().map(|(node, _)| node.instance_id());
        if old == new {
            return;
        }
        if let Some(node) = self.lit.take().filter(|node| node.is_instance_valid()) {
            paint(&node, None);
        }
        let Some((node, color)) = wanted else {
            return;
        };
        for line in &mut self.lines {
            line.set_shader_parameter("line_color", &color.to_variant());
        }
        let overlay = self
            .outline_mark
            .clone()
            .map(|mark| mark.upcast::<Material>());
        paint(&node, overlay.as_ref());
        self.lit = Some(node);
    }

    /// A number stays over the point of the world where the hit was.
    fn place_numbers(&mut self) {
        self.numbers.retain(|(text, _)| text.is_instance_valid());
        let Some(camera) = self.camera() else {
            return;
        };
        for (text, at) in &self.numbers {
            let Some(mut point) = text.try_get_node_as::<Control>("Point") else {
                continue;
            };
            point.set_visible(!camera.is_position_behind(*at));
            point.set_position(camera.unproject_position(*at));
        }
    }
}

/// Gives every mesh under `node` the overlay, or takes it away.
fn paint(node: &Gd<Node>, overlay: Option<&Gd<Material>>) {
    if let Ok(mut mesh) = node.clone().try_cast::<MeshInstance3D>() {
        mesh.set_material_overlay(overlay);
    }
    for child in node.get_children().iter_shared() {
        paint(&child, overlay);
    }
}
