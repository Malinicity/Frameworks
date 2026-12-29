//! Changes the definition of two bags and says what they hold afterwards.
use godot::classes::INode;
use godot::prelude::*;
use rpg_godot::ItemBag;
use std::cell::Cell;
use std::rc::Rc;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct BagDriver {
    base: Base<Node>,
    done: bool,
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

fn shape(bag: &Gd<ItemBag>) -> String {
    let held = bag.bind();
    let size = held.grid_size();
    [
        held.get_definition().to_string(),
        [size.x.to_string(), size.y.to_string()].join("x"),
    ]
    .join(" ")
}

/// Every item in the order of the bag, and the cell it starts on.
fn items(bag: &Gd<ItemBag>) -> String {
    let held = bag.bind();
    let found: Vec<String> = (0..held.item_total())
        .map(|n| {
            let index = held.item_index_at(n);
            let cell = held.item_cell(index);
            let at = [cell.x.to_string(), cell.y.to_string()].join(",");
            [held.item_name(index).to_string(), at].join("@")
        })
        .collect();
    ["[", &found.join(" "), "]"].concat()
}

fn put(bag: &Gd<ItemBag>, name: &str, x: i64, y: i64) {
    if !ItemBag::add_item_at(bag.clone(), name.into(), 1, x, y) {
        say(&["NOT PUT", name]);
    }
}

fn change(bag: &Gd<ItemBag>, name: &str) -> String {
    ItemBag::set_definition(bag.clone(), name.into()).to_string()
}

impl BagDriver {
    fn act(&mut self) {
        let root = self.base().clone();
        let hero = root.get_node_as::<ItemBag>("Hero/Bag");
        let chest = root.get_node_as::<ItemBag>("Chest/Bag");
        say(&["READS", &shape(&hero), "|", &shape(&chest)]);

        let told = Rc::new(Cell::new(0_u32));
        let heard = Rc::clone(&told);
        hero.signals()
            .items_changed()
            .connect(move || heard.set(heard.get() + 1));
        put(&hero, "sword", 0, 1);
        put(&hero, "potion", 2, 0);
        let start = hero.bind().save_bytes();

        let answer = change(&hero, "nope");
        let (now, held, count) = (shape(&hero), items(&hero), told.get().to_string());
        say(&["UNKNOWN", &answer, &now, &held, "told", &count]);

        let answer = change(&hero, "big");
        let (now, held, count) = (shape(&hero), items(&hero), told.get().to_string());
        say(&["BIG", &answer, &now, &held, "told", &count]);

        put(&hero, "sword", 3, 3);
        let big = hero.bind().save_bytes();
        // The second sword has no cell in the backpack: it takes a free one.
        let answer = change(&hero, "backpack");
        let (now, held, count) = (shape(&hero), items(&hero), told.get().to_string());
        say(&["SMALL", &answer, &now, &held, "told", &count]);

        for x in 0..5 {
            put(&chest, "potion", x, 0);
        }
        let answer = change(&chest, "backpack");
        let count = chest.bind().item_total().to_string();
        say(&["FULL", &answer, &shape(&chest), &count]);

        let answer = ItemBag::load_bytes(hero.clone(), big).to_string();
        say(&["LOADED", &answer, &shape(&hero), &items(&hero)]);
        // A record of a bag that was never changed is the bag its node declares.
        let answer = ItemBag::load_bytes(hero.clone(), start).to_string();
        say(&["DECLARED", &answer, &shape(&hero), &items(&hero)]);

        let mut property = chest.clone().upcast::<Node>();
        for name in ["big", "backpack"] {
            property.set("definition", &StringName::from(name).to_variant());
            let word = if name == "big" { "PROPERTY" } else { "KEPT" };
            let count = chest.bind().item_total().to_string();
            say(&[word, &shape(&chest), &count]);
        }
        say(&["DONE"]);
    }
}

#[godot_api]
impl INode for BagDriver {
    fn process(&mut self, _: f64) {
        if !self.done {
            self.done = true;
            self.act();
            self.base().get_tree().quit();
        }
    }
}
