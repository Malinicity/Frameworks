//! The nodes that drive the machines of the speed tests.

/// The head of both inspectors: the clips and the player.
pub(super) const HEAD: &str = r#"//! Sets the variables of the generated class and says where its tree is.
use godot::classes::animation::{LoopMode, TrackType};
use godot::classes::{
    Animation, AnimationLibrary, AnimationNodeStateMachinePlayback, AnimationPlayer,
    AnimationTree, ClassDb, INode, Node, Node2D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct SpeedInspector {
    base: Base<Node>,
    frame: i64,
    hero: Option<Gd<Node>>,
    state: GString,
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

fn clip(length: f64, mode: LoopMode) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.add_track(TrackType::VALUE);
    held.track_set_path(0, "Body:position");
    held.track_insert_key(0, 0.0, &Vector2::ZERO.to_variant());
    held.set_length(length);
    held.set_loop_mode(mode);
    held
}

#[godot_api]
impl SpeedInspector {
    #[func]
    fn stepped(&mut self) {
        say(&["TOLD", &self.frame.to_string()]);
    }

    fn make(&mut self) -> Option<()> {
        let held = ClassDb::singleton().instantiate("Hero");
        let mut hero = held.try_to::<Gd<Node>>().ok()?;
        let mut body = Node2D::new_alloc();
        body.set_name("Body");
        hero.add_child(&body);
        let mut library = AnimationLibrary::new_gd();
        for (name, length, mode) in [
            ("idle", 1.0, LoopMode::LINEAR),
            ("walk", 0.5, LoopMode::NONE),
            ("stroll", 0.5, LoopMode::LINEAR),
        ] {
            library.add_animation(name, &clip(length, mode));
        }
        let mut player = AnimationPlayer::new_alloc();
        player.set_name("Player");
        player.add_animation_library("", &library);
        hero.add_child(&player);
        let heard = self.base().callable("stepped");
        hero.connect("stepped", &heard);
        self.base_mut().add_child(&hero);
        self.hero = Some(hero);
        Some(())
    }

    /// Note a change of state, read at `path`.
    fn watch(&mut self, tree: &Gd<AnimationTree>, path: &str) {
        let playback = tree.get(path);
        let playback = playback.to::<Gd<AnimationNodeStateMachinePlayback>>();
        let now = GString::from(&playback.get_current_node());
        if now != self.state {
            let frame = self.frame.to_string();
            say(&["SWITCH", &frame, &self.state.to_string(), &now.to_string()]);
            self.state = now;
        }
    }
}
"#;

/// Sets each flag in turn and reads the scale of a parameter below zero.
pub(super) const SPEEDS: &str = r#"
#[godot_api]
impl INode for SpeedInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            if self.make().is_none() {
                say(&["MISSING the class"]);
            }
            return;
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        let tree = hero.get_node_as::<AnimationTree>("AnimationTree");
        self.watch(&tree, "parameters/playback");
        let mut set = |name: &str, value: Variant| hero.set(name, &value);
        match self.frame {
            10 => set("quick", true.to_variant()),
            11 => set("quick", false.to_variant()),
            60 => set("slow", true.to_variant()),
            61 => set("slow", false.to_variant()),
            140 => set("still", true.to_variant()),
            200 => set("still", false.to_variant()),
            215 => set("rate", 4.0.to_variant()),
            220 => set("rated", true.to_variant()),
            221 => set("rated", false.to_variant()),
            260 => set("armed", true.to_variant()),
            280 => set("loaded", true.to_variant()),
            330 => set("armed", false.to_variant()),
            332 => set("loaded", false.to_variant()),
            340 => {
                set("rate", (-2.0).to_variant());
                set("rated", true.to_variant());
            }
            400 => {
                let scale = tree.get("parameters/Rated/speed/scale");
                say(&["SCALE", &scale.to::<f64>().to_string()]);
                self.base().get_tree().quit();
            }
            _ => {}
        }
    }
}
"#;

/// Sets the speed of the whole machine and reads what its tree is given.
pub(super) const WHOLE: &str = r#"
#[godot_api]
impl INode for SpeedInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            if self.make().is_none() {
                say(&["MISSING the class"]);
            }
            return;
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        let tree = hero.get_node_as::<AnimationTree>("AnimationTree");
        self.watch(&tree, "parameters/states/playback");
        let number = |path: &str| tree.get(path).to::<f64>().to_string();
        match self.frame {
            5 => {
                hero.set("pace", &2.0.to_variant());
                hero.set("along", &1.0.to_variant());
            }
            10 => hero.set("quick", &true.to_variant()),
            11 => {
                hero.set("quick", &false.to_variant());
                say(&[
                    "GIVEN",
                    &number("parameters/states/Idle/motion/blend_position"),
                    &number("parameters/states/Idle/speed/scale"),
                    &number("parameters/speed/scale"),
                ]);
            }
            40 => hero.set("pace", &0.0.to_variant()),
            50 => hero.set("quick", &true.to_variant()),
            120 => {
                say(&["FROZEN", &number("parameters/states/Walk/current_position")]);
                hero.set("pace", &1.0.to_variant());
            }
            200 => self.base().get_tree().quit(),
            _ => {}
        }
    }
}
"#;
