//! The handwritten half of the equivalence game: two sets of actors, one given
//! the graphs of the document and the other the same abilities in Rust, put
//! through the same things on the same frames. What each actor is told and
//! reads must be the same, line by line.

mod net;
mod ops;
mod record;
mod rust;
mod scout;
mod script;

use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::library::Library;
use gas_core::world::{AbilityDefinition, World};
use gas_godot::{AbilitySystemComponent, library, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use record::{Lines, Recorder, tag_name};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

const SIDES: [&str; 2] = ["Graph", "Code"];
const ROLES: [&str; 3] = ["Hero", "Foe", "Far"];
const HERO: usize = 0;
const FOE: usize = 1;
const FAR: usize = 2;
/// The input the sentry waits for.
const INPUT: u32 = 3;

fn say(line: &str) {
    godot::global::print(&[GString::from(line).to_variant()]);
}

struct Side {
    entities: Vec<EntityId>,
    definitions: BTreeMap<&'static str, Rc<AbilityDefinition>>,
    handles: BTreeMap<&'static str, AbilityHandle>,
    /// What each actor was told, in the order of the roles.
    lines: Vec<Lines>,
}

impl Side {
    fn entity(&self, role: usize) -> Option<EntityId> {
        self.entities.get(role).copied()
    }

    fn told(&self, role: usize, line: String) {
        if let Some(lines) = self.lines.get(role) {
            lines.borrow_mut().push(line);
        }
    }
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct Twin {
    base: Base<Node>,
    /// 0 for the local game, 1 for the authority and 2 for the replica.
    #[export]
    mode: i64,
    frame: u32,
    clock: Rc<Cell<u32>>,
    sides: Vec<Side>,
    /// Where each actor's lines stood when the last part was compared.
    marks: [[usize; 3]; 2],
    failed: bool,
    net: net::Net,
}

#[godot_api]
impl INode for Twin {
    fn ready(&mut self) {
        if !self.seated() {
            self.note("setup", false);
        } else if self.mode != 0 {
            self.open();
        }
    }

    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.mode == 0 {
            self.clock.set(self.frame);
            self.script(self.frame);
        } else {
            self.carried();
        }
    }
}

impl Twin {
    fn note(&mut self, name: &str, holds: bool) {
        self.failed |= !holds;
        say(&[if holds { "ok " } else { "FAIL " }, name].concat());
    }

    /// The entity of each actor, the definitions of each side and who hears.
    fn seated(&mut self) -> bool {
        let Some(library) = library() else {
            return false;
        };
        for (at, side) in SIDES.iter().enumerate() {
            let mut entities = Vec::new();
            for role in ROLES {
                let path = format!("{side}/{role}/AbilitySystemComponent");
                let found = self.base().try_get_node_as::<AbilitySystemComponent>(&path);
                let Some(entity) = found.and_then(|held| held.bind().entity()) else {
                    return false;
                };
                entities.push(entity);
            }
            let Some(definitions) = defined(at, &library) else {
                return false;
            };
            let roles = Rc::new(entities.clone());
            let lines: Vec<Lines> = ROLES.iter().map(|_| Lines::default()).collect();
            for (entity, lines) in entities.iter().zip(&lines) {
                let heard = Recorder {
                    lines: Rc::clone(lines),
                    frame: Rc::clone(&self.clock),
                    library: Rc::clone(&library),
                    roles: Rc::clone(&roles),
                };
                let listened = with_world(|world| world.listen(*entity, Rc::new(heard)));
                if !matches!(listened, Ok(Some(_))) {
                    return false;
                }
            }
            self.sides.push(Side {
                entities,
                definitions,
                handles: BTreeMap::new(),
                lines,
            });
        }
        true
    }
}

/// The abilities of a side: the graphs of the table, or their twins in Rust.
fn defined(
    at: usize,
    library: &Rc<Library>,
) -> Option<BTreeMap<&'static str, Rc<AbilityDefinition>>> {
    if at == 0 {
        let each = rust::NAMES.iter();
        each.map(|name| Some((*name, Rc::clone(library.find_ability(name)?))))
            .collect()
    } else {
        let made = with_world(|world| rust::abilities(library, world)).ok()?;
        (made.len() == rust::NAMES.len()).then(|| made.into_iter().collect())
    }
}

/// Every attribute, its base and current values, and every tag held.
fn read(world: &mut World, who: EntityId) -> String {
    let mut out = String::from("read");
    if let Some(library) = library() {
        for name in ["Health", "Mana", "Power"] {
            let values = library.attribute_id(name).and_then(|id| {
                let held = world.attributes(who)?;
                Some((held.base(id)?, held.current(id)?))
            });
            out.push_str(&format!(" {name} {values:?}"));
        }
    }
    let mut tags: Vec<String> = match world.tags(who) {
        Some(held) => held
            .tags()
            .map(|(tag, count)| format!("{}x{count}", tag_name(world, tag)))
            .collect(),
        None => Vec::new(),
    };
    tags.sort();
    out.push_str(&format!(" tags {tags:?}"));
    out
}
