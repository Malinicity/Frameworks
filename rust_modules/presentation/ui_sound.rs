//! `InterfaceSounds`, the sounds of the menus, as the original has them: a
//! button clicks as a wide button unless its name makes it a small one or a
//! spell globe, hovering any of them sounds, and learning where a spell goes has
//! its own sound. Its players are its children `Wide`, `Click`, `Globe`,
//! `Hover` and `Equip`.

use godot::classes::{AudioStreamPlayer, BaseButton, INode, Node};
use godot::global::godot_error;
use godot::prelude::*;

const WIDE: &str = "Wide";
const CLICK: &str = "Click";
const GLOBE: &str = "Globe";
const HOVER: &str = "Hover";
const EQUIP: &str = "Equip";
/// Marks a node already listened to: a node may enter the tree more than once.
const HEARD: &str = "interface_sounds";

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct InterfaceSounds {
    /// The audio bus of the players.
    #[export]
    mix_bus: StringName,
    #[export]
    small_buttons: PackedStringArray,
    #[export]
    globe_button_prefixes: PackedStringArray,
    #[export]
    equip_buttons: PackedStringArray,
    base: Base<Node>,
}

#[godot_api]
impl INode for InterfaceSounds {
    fn ready(&mut self) {
        let bus = self.mix_bus.clone();
        for name in [WIDE, CLICK, GLOBE, HOVER, EQUIP] {
            if let Some(mut player) = self.player(name) {
                player.set_bus(&bus);
            }
        }
        let me = self.to_gd();
        self.base()
            .get_tree()
            .connect("node_added", &me.callable("watch"));
        // The screens built before this node are found once all are ready.
        me.callable("watch_tree").call_deferred(&[]);
    }
}

#[godot_api]
impl InterfaceSounds {
    #[func]
    fn watch_tree(&mut self) {
        let root = self.base().get_tree().get_root();
        let mut left: Vec<Gd<Node>> = vec![root.upcast()];
        while let Some(node) = left.pop() {
            left.extend(node.get_children().iter_shared());
            self.watch(node);
        }
    }

    #[func]
    fn watch(&mut self, node: Gd<Node>) {
        if node.has_meta(HEARD) {
            return;
        }
        let Ok(mut button) = node.try_cast::<BaseButton>() else {
            return;
        };
        let name = GString::from(&button.get_name());
        let me = self.to_gd();
        let pressed = me.callable("on_pressed").bind(&[name.to_variant()]);
        button.connect("pressed", &pressed);
        let entered = me.callable("on_hovered").bind(&[button.to_variant()]);
        button.connect("mouse_entered", &entered);
        button.set_meta(HEARD, &true.to_variant());
    }

    #[func]
    fn on_pressed(&mut self, button: GString) {
        let name = button.to_string();
        let sound = if self.equip_buttons.as_slice().contains(&button) {
            EQUIP
        } else if self.small_buttons.as_slice().contains(&button) {
            CLICK
        } else if self
            .globe_button_prefixes
            .as_slice()
            .iter()
            .any(|prefix| name.starts_with(&prefix.to_string()))
        {
            GLOBE
        } else {
            WIDE
        };
        self.play(sound);
    }

    #[func]
    fn on_hovered(&mut self, button: Gd<BaseButton>) {
        if !button.is_disabled() {
            self.play(HOVER);
        }
    }
}

impl InterfaceSounds {
    fn player(&self, name: &str) -> Option<Gd<AudioStreamPlayer>> {
        let found = self.base().try_get_node_as::<AudioStreamPlayer>(name);
        if found.is_none() {
            godot_error!("presentation: the interface sounds have no {name} player");
        }
        found
    }

    fn play(&mut self, name: &str) {
        if let Some(mut player) = self.player(name) {
            player.play();
        }
    }
}
