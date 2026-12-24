//! Cases of classes that extend classes of the engine, saved scenes and the tree a node is in.

use crate::ops::{ask, get, hear, int, listen, new_node, new_object, put, text, tree};
use crate::plan::Plan;
use crate::{Scenario, say};
use godot::classes::{FileAccess, Node, PackedScene, ResourceSaver};
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

fn missing(name: &str) -> Box<dyn Scenario> {
    say(&[text("MISSING "), text(name)]);
    Box::new(crate::Done)
}

fn class_of(object: &Gd<Node>) -> Variant {
    ask(object, "get_class", &[])
}

pub(super) fn heirs(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(cat), Some(dog), Some(puppy), Some(zoo)) = (
        new_node("Cat"),
        new_node("Dog"),
        new_node("Puppy"),
        new_node("Zoo"),
    ) else {
        return missing("Cat, Dog, Puppy or Zoo");
    };
    let classes = godot::classes::ClassDb::singleton();
    say(&[
        text("ABSTRACT "),
        classes.class_exists("Creature").to_variant(),
        text(" "),
        classes.class_exists("Dog").to_variant(),
    ]);
    let listed = zoo.clone().upcast::<Object>().get_property_list();
    for held in listed.iter_shared() {
        for (property, label) in [("pet", "PET "), ("pack", "PACK ")] {
            if held
                .get("name")
                .is_some_and(|name| name.stringify() == property)
            {
                let hint = held.get("hint").map_or_else(Variant::nil, |value| value);
                let hint_string = held
                    .get("hint_string")
                    .map_or_else(Variant::nil, |value| value);
                say(&[text(label), hint, text(" "), hint_string]);
            }
        }
    }
    put(&zoo, "pet", dog.to_variant());
    say(&[
        text("KEPT "),
        (get(&zoo, "pet") == dog.to_variant()).to_variant(),
    ]);
    // Two slots of which one is filled, as the inspector leaves a list.
    let pack = get(&zoo, "pack");
    pack.call("resize", &[2.to_variant()]);
    pack.call("set", &[0.to_variant(), dog.to_variant()]);
    put(&zoo, "pack", pack);
    let pack = get(&zoo, "pack");
    let at = |place: i64| pack.clone().call("get", &[place.to_variant()]);
    say(&[
        text("SLOTS "),
        pack.clone().call("size", &[]),
        text(" "),
        (at(0) == dog.to_variant()).to_variant(),
        text(" "),
        at(1).is_nil().to_variant(),
    ]);
    host.add_child(&zoo);
    let all = [cat.clone(), dog.clone(), puppy.clone()];
    for held in &all {
        host.add_child(held);
        let seen = held.clone();
        let heard = hear("hurt", move |arguments| {
            let amount = arguments
                .first()
                .map_or_else(Variant::nil, |value| (*value).clone());
            say(&[text("HURT "), class_of(&seen), text(" "), amount]);
        });
        listen(held, "hurt", &heard);
    }
    let (zoo_after, cat_after) = (zoo.clone(), cat.clone());
    Plan::new()
        .frames(1)
        .run(move |host| {
            let _ = &host;
            for held in &all {
                say(&[
                    text("EACH "),
                    class_of(held),
                    text(" rank "),
                    ask(held, "rank", &[]),
                    text(" health "),
                    get(held, "health"),
                    text(" woken "),
                    get(held, "woken"),
                ]);
                say(&[
                    text("ZOO "),
                    ask(&zoo, "ask", &[held.to_variant()]),
                    text(" "),
                    ask(&zoo, "harm", &[held.to_variant()]),
                    text(" "),
                    get(held, "health"),
                    text(" "),
                    ask(&zoo, "barks", &[held.to_variant()]),
                    text(" "),
                    ask(&zoo, "tail", &[held.to_variant()]),
                ]);
            }
            let nothing = Variant::nil();
            say(&[
                text("NOTHING "),
                ask(&zoo, "barks", std::slice::from_ref(&nothing)),
                text(" "),
                ask(&zoo, "tail", std::slice::from_ref(&nothing)),
                text(" "),
                ask(&zoo, "valid", &[nothing]),
                text(" "),
                ask(&zoo, "valid", &[cat.to_variant()]),
            ]);
            if let Some(other) = new_node("Node") {
                say(&[text("OTHER "), ask(&zoo, "ask", &[other.to_variant()])]);
                other.free();
            }
            puppy.clone().free();
            say(&[
                text("FREED "),
                ask(&zoo_after, "valid", &[cat_after.to_variant()]),
            ]);
        })
        .begin(host)
}

pub(super) fn members(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let (Some(skin), Some(tally)) = (new_object("Swatch"), new_object("Tally")) else {
        return missing("Swatch or Tally");
    };
    say(&[
        text("SKIN "),
        ask(&skin, "get_width", &[]),
        text(" "),
        ask(&skin, "get_height", &[]),
        text(" "),
        ask(&skin, "get_size", &[]),
    ]);
    ask(&tally, "emit_changed", &[]);
    ask(&tally, "emit_changed", &[]);
    say(&[text("TALLY "), ask(&tally, "count", &[])]);
    let id = tally.instance_id();
    drop(tally);
    Plan::new()
        .frames(2)
        .run(move |_| {
            let gone = Gd::<Object>::try_from_instance_id(id).is_err();
            say(&[text("GONE "), gone.to_variant()]);
        })
        .begin(host)
}

pub(super) fn save() -> Box<dyn Scenario> {
    let mut top = Node::new_alloc();
    for (name, held) in [("Kept", None), ("Same", Some(10)), ("Chosen", Some(14))] {
        let Some(mut one) = new_node("Crate") else {
            return missing("Crate");
        };
        one.set_name(name);
        if let Some(held) = held {
            put(&one, "hits", int(held));
        }
        top.add_child(&one);
        one.set_owner(&top);
    }
    let mut scene = PackedScene::new_gd();
    scene.pack(&top);
    let saved = ResourceSaver::singleton()
        .save_ex(&scene)
        .path("res://crates.tscn")
        .done();
    say(&[text("SAVED "), int(i64::from(saved.ord()))]);
    let stored = FileAccess::get_file_as_string("res://crates.tscn")
        .to_string()
        .matches("hits =")
        .count();
    say(&[
        text("STORED "),
        int(i64::try_from(stored).map_or(-1, |held| held)),
    ]);
    top.free();
    Box::new(crate::Done)
}

pub(super) fn load() -> Box<dyn Scenario> {
    let scene = godot::tools::load::<PackedScene>("res://crates.tscn");
    let Some(top) = scene.instantiate() else {
        return missing("res://crates.tscn");
    };
    let held: Array<Variant> = top
        .get_children()
        .iter_shared()
        .map(|one| get(&one, "hits"))
        .collect();
    say(&[text("HELD "), held.to_variant()]);
    top.free();
    Box::new(crate::Done)
}

struct Visit {
    door: Gd<Node>,
    steps: Rc<Cell<u32>>,
}

impl Scenario for Visit {
    fn step(&mut self, host: &mut Gd<Node>, _delta: f64) -> bool {
        self.steps.set(self.steps.get() + 1);
        if self.steps.get() == 1 {
            ask(&self.door, "enter", &[]);
        }
        if self.steps.get() == 600 {
            say(&[text("STUCK")]);
            host.get_tree().quit();
        }
        false
    }

    fn finish(&mut self) {
        say(&[text("CLOSED "), (self.steps.get() < 600).to_variant()]);
    }
}

pub(super) fn travel(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(door) = new_node("Door") else {
        return missing("Door");
    };
    ask(&door, "enter", &[]);
    let Some(mut tree) = tree() else {
        return missing("tree");
    };
    say(&[
        text("OUTSIDE "),
        tree.get_current_scene()
            .map_or_else(Variant::nil, |held| held.to_variant()),
    ]);
    host.add_child(&door);
    let (inner, seen) = (door.clone(), tree.clone());
    let entered = hear("entered", move |_| {
        let name = seen
            .get_current_scene()
            .map_or_else(Variant::nil, |held| get(&held, "name"));
        say(&[text("INSIDE "), name]);
        ask(&inner, "leave", &[]);
    });
    tree.connect("scene_changed", &entered);
    Box::new(Visit {
        door,
        steps: Rc::new(Cell::new(0)),
    })
}

pub(super) fn quiet(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(gun) = new_node("Gun") else {
        return missing("Gun");
    };
    host.add_child(&gun);
    ask(&gun, "fire", &[]);
    say(&[text("AFTER "), int(i64::from(gun.get_child_count()))]);
    Box::new(crate::Done)
}
