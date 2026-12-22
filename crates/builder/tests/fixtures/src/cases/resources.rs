//! Cases of properties the engine shows and keeps, and of bodies the physics moves.

use crate::ops::{ask, get, int, new_node, new_object, put, real, text, v2};
use crate::plan::Plan;
use crate::{Done, Scenario, say};
use godot::classes::resource_loader::CacheMode;
use godot::classes::{
    Animation, AnimationLibrary, AnimationPlayer, CollisionShape2D, FileAccess, Node, PackedScene,
    RectangleShape2D, Resource, ResourceLoader, ResourceSaver, animation::TrackType,
};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

fn missing(name: &str) -> Box<dyn Scenario> {
    say(&[text("MISSING "), text(name)]);
    Box::new(Done)
}

fn told(of: &Gd<Node>, name: &str) -> Variant {
    let listed = of.clone().upcast::<Object>().get_property_list();
    for item in listed.iter_shared() {
        let field = |key: &str| item.get(key).map_or_else(Variant::nil, |held| held);
        if field("name").stringify() == name {
            let usage = field("usage").try_to::<i64>().map_or(0, |held| held) & 6;
            return text(
                &[
                    field("type").stringify().to_string(),
                    "|".into(),
                    field("hint").stringify().to_string(),
                    "|".into(),
                    field("hint_string").stringify().to_string(),
                    "|".into(),
                    usage.to_string(),
                ]
                .concat(),
            );
        }
    }
    text("missing")
}

fn save(resource: &Gd<Resource>, path: &str) -> i64 {
    i64::from(
        ResourceSaver::singleton()
            .save_ex(resource)
            .path(path)
            .done()
            .ord(),
    )
}

fn pack(node: &Gd<Node>, path: &str) {
    let mut scene = PackedScene::new_gd();
    scene.pack(node);
    ResourceSaver::singleton().save_ex(&scene).path(path).done();
}

pub(super) fn properties(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(mut hero) = new_node("Hero") else {
        return missing("Hero");
    };
    for name in [
        "speed", "title", "icon", "mask", "stance", "target", "hits", "stances", "offset", "level",
    ] {
        say(&[text("SHOWN "), text(name), text(" "), told(&hero, name)]);
    }
    let order: Array<GString> = hero
        .clone()
        .upcast::<Object>()
        .get_property_list()
        .iter_shared()
        .filter_map(|item| item.get("name").map(|held| held.stringify()))
        .filter(|name| {
            ["Movement", "speed", "offset", "title"].contains(&name.to_string().as_str())
        })
        .collect();
    say(&[text("ORDER "), order.to_variant()]);
    let field = |name: &str| get(&hero, name);
    say(&[
        text("STARTS "),
        field("speed"),
        text(" "),
        field("title"),
        text(" "),
        field("stance"),
        text(" "),
        field("hits"),
        text(" "),
        field("target"),
    ]);
    put(&hero, "speed", real(320.0));
    put(&hero, "speed", real(f64::NAN));
    put(&hero, "stance", int(1));
    put(&hero, "stance", int(7));
    put(&hero, "hits", Array::<i64>::from(&[1, 2]).to_variant());
    put(&hero, "target", hero.to_variant());
    put(&hero, "offset", v2(3.0, 4.0).to_variant());
    say(&[
        text("HELD "),
        get(&hero, "speed"),
        text(" "),
        get(&hero, "stance"),
        text(" "),
        get(&hero, "hits"),
        text(" "),
        (get(&hero, "target") == hero.to_variant()).to_variant(),
        text(" "),
        get(&hero, "offset"),
    ]);
    let Some(other) = new_node("Hero") else {
        return missing("Hero");
    };
    say(&[
        text("APART "),
        get(&other, "hits"),
        text(" "),
        get(&other, "speed"),
    ]);
    put(&hero, "level", int(4));
    say(&[text("LEVEL "), get(&hero, "level")]);
    put(&other, "target", Variant::nil());
    put(&other, "speed", real(320.0));
    pack(&other, "res://hero.tscn");
    let kept = FileAccess::get_file_as_string("res://hero.tscn").to_string();
    say(&[
        text("KEPT "),
        kept.contains("speed = 320.0").to_variant(),
        text(" "),
        kept.contains("title").to_variant(),
        text(" "),
        kept.contains("stance").to_variant(),
    ]);
    let again = godot::tools::load::<PackedScene>("res://hero.tscn").instantiate();
    let Some(again) = again else {
        return missing("res://hero.tscn");
    };
    say(&[
        text("AGAIN "),
        get(&again, "speed"),
        text(" "),
        get(&again, "title"),
    ]);
    let Some(sharp) = new_object("Sharp").and_then(|held| held.try_cast::<Resource>().ok()) else {
        return missing("Sharp");
    };
    say(&[
        text("PERK "),
        get(&sharp, "power"),
        text(" "),
        sharp.is_class("Resource").to_variant(),
    ]);
    put(&sharp, "power", int(21));
    put(&hero, "perk", sharp.to_variant());
    say(&[text("SAVED "), int(save(&sharp, "res://sharp.tres"))]);
    pack(&hero, "res://armed.tscn");
    let load = |path: &str| {
        ResourceLoader::singleton()
            .load_ex(path)
            .cache_mode(CacheMode::IGNORE_DEEP)
            .done()
    };
    let Some(loaded) = load("res://sharp.tres") else {
        return missing("res://sharp.tres");
    };
    say(&[
        text("LOADED "),
        loaded.is_class("Sharp").to_variant(),
        text(" "),
        get(&loaded, "power"),
        text(" "),
        (loaded.instance_id() != sharp.instance_id()).to_variant(),
    ]);
    let armed = load("res://armed.tscn")
        .and_then(|held| held.try_cast::<PackedScene>().ok())
        .and_then(|held| held.instantiate());
    let Some(armed) = armed else {
        return missing("res://armed.tscn");
    };
    let perk = get(&armed, "perk");
    say(&[
        text("ARMED "),
        perk.call("get", &[text("power")]),
        text(" "),
        perk.call("get", &[text("resource_path")]),
    ]);
    // A cinematic drives an exported property as any other of the engine.
    let mut player = AnimationPlayer::new_alloc();
    let mut library = AnimationLibrary::new_gd();
    let mut clip = Animation::new_gd();
    let track = clip.add_track(TrackType::VALUE);
    clip.track_set_path(track, ".:speed");
    clip.track_insert_key(track, 0.0, &real(100.0));
    clip.track_insert_key(track, 1.0, &real(300.0));
    library.add_animation("run", &clip);
    player.add_animation_library("", &library);
    hero.add_child(&player);
    host.add_child(&hero);
    player.play_ex().name("run").done();
    player.advance(0.5);
    say(&[text("ANIMATED "), get(&hero, "speed")]);
    armed.free();
    hero.free();
    other.free();
    again.free();
    Box::new(Done)
}

pub(super) fn projectile(host: &mut Gd<Node>) -> Box<dyn Scenario> {
    let Some(gun) = new_node("Gun") else {
        return missing("Gun");
    };
    host.add_child(&gun);
    let targets: Rc<RefCell<Vec<Gd<Node>>>> = Rc::new(RefCell::new(Vec::new()));
    for (at, health) in [(v2(60.0, 0.0), 3), (v2(60.0, 400.0), 1)] {
        let Some(held) = new_node("Target") else {
            return missing("Target");
        };
        put(&held, "health", int(health));
        let mut shape = CollisionShape2D::new_alloc();
        let mut rectangle = RectangleShape2D::new_gd();
        rectangle.set_size(v2(20.0, 60.0));
        shape.set_shape(&rectangle);
        held.clone().add_child(&shape);
        put(&held, "position", at.to_variant());
        host.add_child(&held);
        targets.borrow_mut().push(held);
    }
    let count = {
        let gun = gun.clone();
        move || {
            let bullets = gun
                .get_children()
                .iter_shared()
                .filter(|held| held.is_class("Bullet"))
                .count();
            int(i64::try_from(bullets).map_or(-1, |held| held))
        }
    };
    ask(&gun, "fire", &[]);
    say(&[text("UNSET "), count()]);
    put(&gun, "ammo", text("res://wrong.tscn"));
    ask(&gun, "fire", &[]);
    say(&[text("WRONG "), count()]);
    put(&gun, "ammo", text("uid://bullet1"));
    ask(&gun, "fire", &[]);
    say(&[text("FIRED "), count()]);
    Plan::new()
        .frames(60)
        .run({
            let (gun, targets, count) = (gun.clone(), Rc::clone(&targets), count.clone());
            move |_| {
                let health = targets
                    .borrow()
                    .first()
                    .map_or_else(Variant::nil, |held| get(held, "health"));
                say(&[text("HIT "), health, text(" "), count()]);
                put(&gun, "position", v2(0.0, 400.0).to_variant());
                ask(&gun, "fire", &[]);
                ask(&gun, "fire", &[]);
            }
        })
        .frames(60)
        .run({
            let (gun, targets, count) = (gun.clone(), Rc::clone(&targets), count.clone());
            move |_| {
                let alive = targets
                    .borrow()
                    .get(1)
                    .is_some_and(|held| held.is_instance_valid());
                say(&[text("DEAD "), alive.to_variant(), text(" "), count()]);
                put(&gun, "position", v2(0.0, 0.0).to_variant());
                ask(&gun, "fire", &[]);
                if let Some(first) = targets.borrow().first() {
                    first.clone().free();
                }
            }
        })
        .frames(10)
        .run(move |_| say(&[text("GONE "), count()]))
        .over()
        .begin_physics(host)
}
