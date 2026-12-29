//! The node that the tools of Frameworks run in a temporary project. It reads one operation from
//! the user arguments of the engine, runs the Rust function of that name once, writes what it
//! found and quits. It is never part of a game and is never loaded together with the editor.

use crate::bridge::FrameworksBridge;
use godot::classes::{INode, Node, Os};
use godot::prelude::*;

/// The closed set of operations. Anything else is refused.
mod catalog;
mod contract;
mod dict;
mod input;
mod preview;
mod proof;
mod sandbox;
mod tool;

/// The classes of this library: they are not the game's.
pub(super) const OURS: [&str; 7] = [
    "FrameworksRun",
    "FrameworksBridge",
    "FrameworksControl",
    "FrameworksEditor",
    "FrameworksSandbox",
    "FrameworksPreview",
    "FrameworksInput",
];

enum Operation {
    Native,
    Contract,
    Proof,
    Tool,
    Catalog { answer: String, listed: String },
}

impl Operation {
    fn named(arguments: &[String]) -> Option<Self> {
        match arguments {
            [name] if name == "native" => Some(Self::Native),
            [name] if name == "contract" => Some(Self::Contract),
            [name] if name == "proof" => Some(Self::Proof),
            [name] if name == "tool" => Some(Self::Tool),
            [name, answer, listed] if name == "catalog" => Some(Self::Catalog {
                answer: answer.clone(),
                listed: listed.clone(),
            }),
            _ => None,
        }
    }

    fn run(&self) -> Result<String, String> {
        match self {
            Self::Native => native(),
            Self::Contract => contract::run(),
            Self::Proof => proof::run(),
            Self::Tool => tool::run(),
            Self::Catalog { answer, listed } => catalog::run(answer, listed),
        }
    }
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct FrameworksRun {
    base: Base<Node>,
}

#[godot_api]
impl INode for FrameworksRun {
    fn ready(&mut self) {
        let arguments: Vec<String> = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(ToString::to_string)
            .collect();
        let status = match Operation::named(&arguments).map(|operation| operation.run()) {
            Some(Ok(marker)) => {
                godot::global::print(&[marker.to_variant()]);
                0
            }
            Some(Err(why)) => {
                godot::global::printerr(&[why.to_variant()]);
                1
            }
            None => {
                godot::global::printerr(&[
                    "FrameworksRun: unknown or incomplete operation".to_variant()
                ]);
                2
            }
        };
        self.base().get_tree().quit_ex().exit_code(status).done();
    }
}

/// The bridge dispatches to a resolver that re-enters it, two instances do not share state, and
/// the object is owned by reference counting.
fn native() -> Result<String, String> {
    let original = FrameworksBridge::new_gd();
    let mut overridden = FrameworksBridge::new_gd();
    original.clone().bind_mut().set_value(9);
    let id = overridden.instance_id();
    // The resolver finds its bridge again by identity, so that the two do not keep each other alive.
    let resolver = Callable::from_fn("resolve", move |_| -> i64 {
        match Gd::<FrameworksBridge>::try_from_instance_id(id) {
            Ok(mut again) => {
                again.bind_mut().set_value(41);
                again.bind().get_value() + 1
            }
            Err(_) => -1,
        }
    });
    overridden.bind_mut().set_resolver(resolver);
    if FrameworksBridge::evaluate(original.clone()) != 9
        || FrameworksBridge::evaluate(overridden.clone()) != 42
    {
        return Err(String::from("Native dispatch failed"));
    }
    if original.bind().get_value() != 9 || overridden.bind().get_value() != 41 {
        return Err(String::from("Native instance isolation failed"));
    }
    let owned: Gd<RefCounted> = original.upcast();
    if owned.get_reference_count() < 1 {
        return Err(String::from("Native ownership contract failed"));
    }
    Ok(String::from("FRAMEWORKS_NATIVE_PASS"))
}

/// A class with one method of each kind of result, so that the check of the contract can be
/// shown to tell a method that gives nothing from one that gives any value.
#[derive(GodotClass)]
#[class(init, base=RefCounted)]
struct FrameworksControl {
    base: Base<RefCounted>,
}

#[godot_api]
impl FrameworksControl {
    #[func]
    fn variant_result(&self) -> Variant {
        Variant::nil()
    }

    #[func]
    fn void_result(&self) {}
}
