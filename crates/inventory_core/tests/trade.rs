//! Trades over several inventories: all of it or a refusal, and no allocation once warm.

use allocation_counter::measure;
use inventory_core::{
    CatalogBuilder, Grid, Inventory, InventoryError, ItemId, ItemProtoId, ItemPrototype, Mass,
    Need, Rules, SlotSet, StateSchema, TradeError, TradeLine, trade,
};
use std::rc::Rc;

const HERB: usize = 0;
const POTION: usize = 1;
const SWORD: usize = 2;

struct Made {
    protos: [ItemProtoId; 3],
    /// A bag of `width` by 1 cells and another of 4 by 2, both empty.
    bags: [Inventory; 2],
}

fn made(width: u8, capacity: Option<Mass>) -> Option<Made> {
    let mut builder = CatalogBuilder::new();
    let mut add = |max_stack, state: &[i64]| {
        builder
            .add(ItemPrototype {
                size: (1, 1),
                mass: Mass(1),
                max_stack,
                slots: SlotSet::default(),
                fills: 0,
                state: StateSchema::new(state)?,
            })
            .ok()
    };
    let protos = [add(5, &[])?, add(5, &[])?, add(1, &[100])?];
    let catalog = Rc::new(builder.build());
    let bag = |width, height, capacity| {
        let grid = Grid {
            width,
            height,
            may_turn: false,
        };
        let rules = Rules {
            grid: Some(grid),
            capacity,
            max_items: 8,
        };
        Inventory::new(Rc::clone(&catalog), rules)
    };
    Some(Made {
        protos,
        bags: [bag(width, 1, capacity)?, bag(4, 2, None)?],
    })
}

impl Made {
    fn put(&mut self, bag: usize, item: usize, count: u32) -> Option<()> {
        let offer = self.bags[bag].offer(self.protos[item], count)?;
        self.bags[bag].add_units(offer).ok()
    }

    fn need(&self, item: usize, count: u32) -> TradeLine {
        TradeLine::Take(Need {
            proto: self.protos[item],
            count,
        })
    }

    fn give(&self, into: usize, item: usize, count: u32) -> Option<TradeLine> {
        let offer = self.bags[into].offer(self.protos[item], count)?;
        Some(TradeLine::Give { into, offer })
    }

    fn held(&self, bags: &[Inventory], item: usize) -> Vec<u32> {
        bags.iter()
            .map(|bag| bag.count_of(self.protos[item]))
            .collect()
    }

    fn first_of(&self, bag: usize, item: usize) -> Option<ItemId> {
        let mut found = self.bags[bag].iter();
        found
            .find(|(_, held)| held.proto == self.protos[item])
            .map(|(id, _)| id)
    }

    /// The trade on copies, which is what a caller does.
    fn tried(&self, lines: &[TradeLine]) -> Result<[Inventory; 2], TradeError> {
        let mut work = self.bags.clone();
        trade(&mut work, lines).map(|()| work)
    }
}

fn items(error: InventoryError) -> Option<TradeError> {
    Some(TradeError::Items(error))
}

#[test]
fn materials_come_from_the_bags_in_their_order() -> Result<(), &'static str> {
    let body = || {
        let mut made = made(4, None)?;
        made.put(0, HERB, 2)?;
        made.put(1, HERB, 4)?;
        let lines = [made.need(HERB, 5), made.give(0, POTION, 1)?];
        let after = made.tried(&lines).ok()?;
        assert_eq!(made.held(&after, HERB), [0, 1]);
        assert_eq!(made.held(&after, POTION), [1, 0]);
        let short = [made.need(HERB, 7), made.give(0, POTION, 1)?];
        assert_eq!(made.tried(&short).err(), items(InventoryError::NotEnough));
        // Two lines of one prototype ask for both amounts.
        let twice = [made.need(HERB, 4), made.need(HERB, 3)];
        assert_eq!(made.tried(&twice).err(), items(InventoryError::NotEnough));
        Some(())
    };
    body().ok_or("a step found nothing")
}

#[test]
fn room_freed_by_what_is_consumed_or_moved_out_counts() -> Result<(), &'static str> {
    let body = || {
        let mut made = made(1, None)?;
        made.put(0, HERB, 5)?;
        let alone = [made.give(0, POTION, 1)?];
        assert_eq!(made.tried(&alone).err(), items(InventoryError::NoRoom));
        // The given is listed first and still goes in after the consumption.
        let craft = [made.give(0, POTION, 1)?, made.need(HERB, 5)];
        let after = made.tried(&craft).ok()?;
        assert_eq!(made.held(&after, POTION), [1, 0]);
        // Part of the stack stays, so the cell is not free.
        let part = [made.need(HERB, 4), made.give(0, POTION, 1)?];
        assert_eq!(made.tried(&part).err(), items(InventoryError::NoRoom));
        // Two stacks change places through a full cell.
        made.put(1, SWORD, 1)?;
        let swap = [
            TradeLine::Move {
                from: 1,
                item: made.first_of(1, SWORD)?,
                count: 1,
                into: Some(0),
            },
            TradeLine::Move {
                from: 0,
                item: made.first_of(0, HERB)?,
                count: 5,
                into: Some(1),
            },
        ];
        let after = made.tried(&swap).ok()?;
        assert_eq!(made.held(&after, SWORD), [1, 0]);
        assert_eq!(made.held(&after, HERB), [0, 5]);
        Some(())
    };
    body().ok_or("a step found nothing")
}

#[test]
fn a_moved_stack_keeps_its_state_and_joins_no_other() -> Result<(), &'static str> {
    let body = || {
        let mut made = made(4, None)?;
        made.put(0, SWORD, 1)?;
        let item = made.first_of(0, SWORD)?;
        made.bags[0].set_state(item, 0, 7).ok()?;
        made.put(1, SWORD, 1)?;
        let into = |into| TradeLine::Move {
            from: 0,
            item,
            count: 1,
            into,
        };
        let after = made.tried(&[into(Some(1))]).ok()?;
        let mut wear: Vec<i64> = after[1].iter().map(|(_, item)| item.state[0]).collect();
        wear.sort_unstable();
        assert_eq!(wear, [7, 100]);
        assert!(after[0].is_empty());
        let sold = made.tried(&[into(None)]).ok()?;
        assert_eq!(made.held(&sold, SWORD), [0, 1]);
        // The same stack cannot leave twice, nor go to its own bag or to none.
        let twice = [into(None), into(Some(1))];
        assert_eq!(made.tried(&twice).err(), items(InventoryError::NoSuchItem));
        for bad in [into(Some(0)), into(Some(2))] {
            assert_eq!(made.tried(&[bad]).err(), Some(TradeError::NoSuchBag));
        }
        Some(())
    };
    body().ok_or("a step found nothing")
}

#[test]
fn weight_and_places_refuse_and_the_originals_are_untouched() -> Result<(), &'static str> {
    let body = || {
        let mut made = made(4, Some(Mass(3)))?;
        made.put(1, HERB, 5)?;
        let item = made.first_of(1, HERB)?;
        let heavy = [TradeLine::Move {
            from: 1,
            item,
            count: 4,
            into: Some(0),
        }];
        assert_eq!(made.tried(&heavy).err(), items(InventoryError::TooHeavy));
        let none = [made.need(HERB, 0)];
        assert_eq!(made.tried(&none).err(), items(InventoryError::BadCount));
        assert_eq!(made.held(&made.bags, HERB), [0, 5]);
        Some(())
    };
    body().ok_or("a step found nothing")
}

#[test]
fn a_warmed_trade_allocates_nothing() -> Result<(), &'static str> {
    let body = || {
        let mut made = made(4, None)?;
        made.put(0, HERB, 2)?;
        made.put(1, HERB, 4)?;
        made.put(1, SWORD, 1)?;
        let lines = [
            made.need(HERB, 5),
            made.give(0, POTION, 2)?,
            TradeLine::Move {
                from: 1,
                item: made.first_of(1, SWORD)?,
                count: 1,
                into: Some(0),
            },
        ];
        let mut work = made.bags.clone();
        let mut failures = 0;
        let used = measure(|| {
            for _ in 0..16 {
                for (work, bag) in work.iter_mut().zip(&made.bags) {
                    work.clone_from(bag);
                }
                failures += u32::from(trade(&mut work, &lines).is_err());
            }
        });
        assert_eq!((failures, used.count_total), (0, 0));
        Some(())
    };
    body().ok_or("a step found nothing")
}
