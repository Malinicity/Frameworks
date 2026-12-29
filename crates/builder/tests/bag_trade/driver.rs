//! Trades over the bags of a hero, a stash and a shop against the hero's gold, and says
//! which behaved as asked. Everything said after a case is what it saw.
use gas_core::identity::AttributeId;
use gas_godot::{AbilitySystemComponent, library, with_world};
use godot::classes::INode;
use godot::prelude::*;
use rpg_godot::{ItemBag, Need, Trade, TradeLine, TradeRefusal, trade};
use std::cell::RefCell;
use std::rc::Rc;

/// The largest balance.
const MAX: i64 = (1 << 53) - 1;

type Log = Rc<RefCell<Vec<String>>>;
type Bag = Gd<ItemBag>;

#[path = "trade_cases.rs"]
mod cases;
#[path = "trade_graph.rs"]
mod graph;

use cases::{balances, buying, crafting, leaving, reentering, worn};
use graph::{counted, wired};

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct TradeDriver {
    base: Base<Node>,
    done: bool,
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.concat().to_variant()]);
}

fn check(case: &str, held: bool, saw: &str) {
    say(&[if held { "PASS " } else { "FAIL " }, case, ": ", saw]);
}

fn code(done: Result<(), TradeRefusal>) -> i64 {
    done.err().map_or(0, TradeRefusal::code)
}

fn text(value: Option<i64>) -> String {
    value.map_or(String::from("?"), |value| value.to_string())
}

/// Every stack of a bag in the order of the bag, with the first number of its state.
fn items(bag: &Bag) -> String {
    let held = bag.bind();
    let found: Vec<String> = (0..held.item_total())
        .map(|n| {
            let index = held.item_index_at(n);
            let name = held.item_name(index).to_string();
            let units = held.item_units(index).to_string();
            if name == "sword" {
                [name, "@".into(), held.item_state(index, 0).to_string()].concat()
            } else {
                [name, "x".into(), units].concat()
            }
        })
        .collect();
    ["[", &found.join(" "), "]"].concat()
}

#[derive(Clone)]
struct World {
    owner: Gd<AbilitySystemComponent>,
    bag: Bag,
    stash: Bag,
    shop: Bag,
    gold: AttributeId,
    log: Log,
}

impl World {
    fn gold(&self) -> i64 {
        self.owner.bind().get_base_attribute("Gold".into()) as i64
    }

    fn set_gold(&self, value: i64) {
        let (Some(entity), gold) = (self.owner.bind().entity(), self.gold) else {
            return;
        };
        let set = with_world(|world| world.set_base(entity, gold, value as f64).is_ok());
        if set != Ok(true) || self.gold() != value {
            say(&["FAIL setup: the gold was not set"]);
        }
    }

    /// What a refusal must leave as it was.
    fn snapshot(&self) -> String {
        let bags = [&self.bag, &self.stash, &self.shop].map(|bag| {
            let revision = bag.bind().revision().to_string();
            [items(bag), "r".into(), revision].concat()
        });
        [self.gold().to_string(), bags.join(" ")].join(" ")
    }

    fn told(&self) -> String {
        let told = self.log.borrow().join(" ");
        self.log.borrow_mut().clear();
        told
    }

    /// Empties the three bags, sets the gold and forgets what was told.
    fn reset(&self, gold: i64) {
        for bag in [&self.bag, &self.stash, &self.shop] {
            while bag.bind().item_total() > 0 {
                let index = bag.bind().item_index_at(0);
                if !ItemBag::remove_item(bag.clone(), index) {
                    say(&["FAIL setup: an item was not removed"]);
                    return;
                }
            }
        }
        self.set_gold(gold);
        self.log.borrow_mut().clear();
    }

    fn put(&self, bag: &Bag, name: &str, count: i64) {
        if !ItemBag::add_item(bag.clone(), name.into(), count) {
            say(&["FAIL setup: not put ", name]);
        }
    }

    fn take(&self, name: &str, count: u32) -> Option<TradeLine> {
        let offer = self.bag.bind().offer_of(name, 1)?;
        Some(TradeLine::Take(Need {
            proto: offer.proto,
            count,
        }))
    }

    fn give(&self, into: usize, name: &str, count: u32) -> Option<TradeLine> {
        let offer = self.bag.bind().offer_of(name, count)?;
        Some(TradeLine::Give { into, offer })
    }

    /// Moves units of the stack of `name` in `bag`, listed at `from`.
    fn moved(
        &self,
        bag: &Bag,
        from: usize,
        name: &str,
        count: u32,
        into: usize,
    ) -> Option<TradeLine> {
        let held = bag.bind();
        Some(TradeLine::Move {
            from,
            item: held.stack_id(held.find_item(name.into()))?,
            count,
            into: Some(into),
        })
    }

    fn run(&self, bags: &[Bag], revisions: &[u64], lines: &[TradeLine], delta: i64) -> i64 {
        let asked = Trade {
            owner: &self.owner,
            bags,
            revisions,
            lines,
            price: Some((self.gold, delta)),
        };
        code(trade(&asked))
    }

    /// The case is refused with `code`, changes nothing and tells nothing.
    fn refuses(&self, case: &str, code: i64, bags: &[Bag], lines: &[TradeLine], delta: i64) {
        let before = self.snapshot();
        self.log.borrow_mut().clear();
        let answer = self.run(bags, &[], lines, delta);
        let told = self.told();
        let after = self.snapshot();
        let saw = [
            answer.to_string(),
            after.clone(),
            "told".into(),
            told.clone(),
        ]
        .join(" ");
        check(
            case,
            answer == code && before == after && told.is_empty(),
            &saw,
        );
    }
}

fn revisions(bags: &[Bag]) -> Vec<u64> {
    let each = bags.iter().map(|bag| bag.bind().revision());
    each.filter_map(|revision| u64::try_from(revision).ok())
        .collect()
}

/// Each notification as it came, with what could be read then.
fn listen(world: &World) {
    for (name, bag) in [
        ("bag", &world.bag),
        ("stash", &world.stash),
        ("shop", &world.shop),
    ] {
        let seen = world.clone();
        bag.signals().items_changed().connect(move || {
            let line = [name.into(), "(".into(), seen.gold().to_string(), ")".into()].concat();
            seen.log.borrow_mut().push(line);
        });
    }
    let seen = world.clone();
    let heard = Callable::from_fn("gold_heard", move |said| {
        let old = said.get(1).and_then(|value| value.try_to::<f64>().ok());
        let new = said.get(2).and_then(|value| value.try_to::<f64>().ok());
        let (old, new) = (old.map(|v| v as i64), new.map(|v| v as i64));
        let line = [
            "gold ".into(),
            text(old),
            ">".into(),
            text(new),
            items(&seen.bag),
            items(&seen.shop),
        ]
        .concat();
        seen.log.borrow_mut().push(line);
    });
    let mut owner = world.owner.clone();
    owner.connect("attribute_changed", &heard);
}

impl TradeDriver {
    fn act(&mut self) -> Option<()> {
        let root: Gd<Node> = self.base().clone();
        let owner: Gd<AbilitySystemComponent> = root.get_node_as("Hero/AbilitySystemComponent");
        let world = World {
            owner,
            bag: root.get_node_as("Hero/Bag"),
            stash: root.get_node_as("Hero/Stash"),
            shop: root.get_node_as("Merchant/Shop"),
            gold: library()?.attribute_id("Gold")?,
            log: Log::default(),
        };
        // Counted before anyone listens: a listener's own work is not the trade's.
        counted(&world)?;
        listen(&world);
        buying(&world)?;
        balances(&world)?;
        crafting(&world)?;
        wired(&world)?;
        worn(&world)?;
        reentering(&world)?;
        leaving(&world, &root)?;
        say(&["DONE"]);
        Some(())
    }
}

#[godot_api]
impl INode for TradeDriver {
    fn process(&mut self, _: f64) {
        if !self.done {
            self.done = true;
            if self.act().is_none() {
                say(&["FAIL setup: a step found nothing"]);
            }
            self.base().get_tree().quit();
        }
    }
}
