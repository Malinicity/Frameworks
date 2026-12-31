#![allow(dead_code, reason = "helpers wait for the cases that use them")]
#![allow(
    clippy::map_or_identity,
    clippy::unnecessary_option_map_or_else,
    clippy::unnecessary_result_map_or_else,
    reason = "the workspace forbids the unwrap_or family that these lints ask for"
)]
//! Native consumers of generated games, for the tests only. A scene names one node of this
//! library; the node does what the game would do, says it with the engine's own print, and quits.
//! It is built once per test session, never packaged with Frameworks and never part of a product.

mod cases;
mod delivery;
mod export;
mod exported;
mod ops;
mod plan;

use godot::classes::{ClassDb, ISceneTree, Node, ProjectSettings, SceneTree};
use godot::prelude::*;

struct Fixtures;

#[gdextension]
unsafe impl ExtensionLibrary for Fixtures {}

/// Say `parts` as the engine's `print` does: each one as text, with nothing between them.
pub(crate) fn say(parts: &[Variant]) {
    godot::global::print(parts);
}

/// `value` rounded to `places` decimals, at least one of them, as the tests read it.
pub(crate) fn fixed(value: f32, places: u32) -> String {
    let unit = 10_u32.pow(places);
    let scaled = (f64::from(value) * f64::from(unit)).round();
    let sign = if scaled < 0.0 { "-" } else { "" };
    let (unit, scaled) = (u64::from(unit), scaled.abs() as u64);
    let tail = (unit + scaled % unit).to_string();
    [sign, &(scaled / unit).to_string(), ".", &tail[1..]].concat()
}

/// Say a label and then the values, as `print("LABEL ", a, " ", b)` does.
pub(crate) fn tell(label: &str, values: &[Variant]) {
    let mut parts = vec![label.to_variant(), " ".to_variant()];
    for (at, value) in values.iter().enumerate() {
        if at > 0 {
            parts.push(" ".to_variant());
        }
        parts.push(value.clone());
    }
    say(&parts);
}

/// Call a static function of a generated class.
pub(crate) fn call(class: &str, function: &str, arguments: &[Variant]) -> Variant {
    let (class, function) = (StringName::from(class), StringName::from(function));
    ClassDb::singleton().class_call_static(&class, &function, arguments)
}

/// A new object of a registered class, or nothing when the engine does not know it.
pub(crate) fn make(class: &str) -> Option<Gd<Node>> {
    ClassDb::singleton()
        .instantiate(class)
        .try_to::<Gd<Node>>()
        .ok()
}

/// A new object of a class that is not a node.
pub(crate) fn make_object(class: &str) -> Option<Gd<Object>> {
    ClassDb::singleton()
        .instantiate(class)
        .try_to::<Gd<Object>>()
        .ok()
}

/// What a case does after it has begun: once for each processing step, until it says it is done.
pub(crate) trait Scenario {
    fn step(&mut self, host: &mut Gd<Node>, delta: f64) -> bool;

    /// What it does at each physics step.
    /// What it says when the engine closes.
    fn finish(&mut self) {}

    fn physics(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        false
    }
}

/// A case that has nothing more to do after it began.
pub(crate) struct Done;

impl Scenario for Done {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        true
    }
}

fn setting(name: &str) -> String {
    ProjectSettings::singleton()
        .get_setting(name)
        .stringify()
        .to_string()
}

/// The main loop of the project that runs the case it is told by name: the tree of a script that
/// extends `SceneTree`, with the nodes of the case added to its root.
#[derive(GodotClass)]
#[class(base = SceneTree, init)]
struct CaseLoop {
    base: Base<SceneTree>,
    scenario: Option<Box<dyn Scenario>>,
}

impl CaseLoop {
    fn root(&self) -> Option<Gd<Node>> {
        Some(self.base().get_root().upcast())
    }
}

#[godot_api]
impl ISceneTree for CaseLoop {
    fn initialize(&mut self) {
        let (name, argument) = (setting("frameworks/case"), setting("frameworks/argument"));
        let Some(mut root) = self.root() else {
            return;
        };
        match cases::begin(&name, &argument, &mut root) {
            Some(scenario) => self.scenario = Some(scenario),
            None => {
                say(&["UNKNOWN CASE ".to_variant(), name.to_variant()]);
                self.base_mut().quit();
            }
        }
    }

    fn process(&mut self, delta: f64) -> bool {
        let Some(mut root) = self.root() else {
            return true;
        };
        self.scenario
            .as_mut()
            .is_some_and(|scenario| scenario.step(&mut root, delta))
    }

    fn finalize(&mut self) {
        if let Some(scenario) = self.scenario.as_mut() {
            scenario.finish();
        }
    }

    fn physics_process(&mut self, delta: f64) -> bool {
        let Some(mut root) = self.root() else {
            return true;
        };
        self.scenario
            .as_mut()
            .is_some_and(|scenario| scenario.physics(&mut root, delta))
    }
}
