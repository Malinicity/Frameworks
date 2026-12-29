//! The trade as a graph asks for it: items by name, stacks by index, the balance by its
//! attribute's name, and the answer as a number.

use super::ItemBag;
use super::trade::{Trade, TradeRefusal, trade};
use crate::content::{Content, current};
use gas_core::attributes::WholeRefusal;
use gas_core::identity::AttributeId;
use gas_godot::AbilitySystemComponent;
use godot::prelude::*;
use inventory_core::{MAX_TRADE_BAGS, MAX_TRADE_LINES, Need, TradeLine};
use std::cell::Cell;
use std::rc::Rc;

/// Numbers of one moved stack in `moves`.
const MOVE: usize = 4;

/// The lists and texts a graph's request is read into, kept from one to the next.
#[derive(Default)]
struct Read {
    bags: Vec<Gd<ItemBag>>,
    revisions: Vec<u64>,
    lines: Vec<TradeLine>,
    name: String,
}

thread_local! {
    static READ: Cell<Read> = const {
        Cell::new(Read {
            bags: Vec::new(),
            revisions: Vec::new(),
            lines: Vec::new(),
            name: String::new(),
        })
    };
}

/// The names and counts of one side, paired by position.
type Side<'a> = (&'a PackedStringArray, &'a PackedInt64Array);

/// The request as it came from the graph.
struct Asked<'a> {
    take: Side<'a>,
    give: Side<'a>,
    give_into: i64,
    moves: &'a PackedInt64Array,
}

fn count(value: i64) -> Result<u32, TradeRefusal> {
    let value = u32::try_from(value).ok().filter(|count| *count > 0);
    value.ok_or(TradeRefusal::InvalidCount)
}

fn bag_at(value: i64) -> Result<usize, TradeRefusal> {
    usize::try_from(value).map_err(|_| TradeRefusal::NoSuchBag)
}

/// Each name of a side with its count, the name written into `text`.
fn each(
    (names, counts): Side<'_>,
    text: &mut String,
    mut line: impl FnMut(&str, u32) -> Result<(), TradeRefusal>,
) -> Result<(), TradeRefusal> {
    let (names, counts) = (names.as_slice(), counts.as_slice());
    if names.len() != counts.len() {
        return Err(TradeRefusal::Mismatched);
    }
    for (name, &units) in names.iter().zip(counts) {
        text.clear();
        text.extend(name.chars());
        line(text, count(units)?)?;
    }
    Ok(())
}

impl Read {
    fn lines(&mut self, asked: &Asked<'_>, content: &Content) -> Result<(), TradeRefusal> {
        let moves = asked.moves.as_slice();
        if !moves.len().is_multiple_of(MOVE) {
            return Err(TradeRefusal::Mismatched);
        }
        let asked_lines = asked.take.0.len() + asked.give.0.len() + moves.len() / MOVE;
        if asked_lines > MAX_TRADE_LINES {
            return Err(TradeRefusal::TooMany);
        }
        let item = |name: &str| content.item(name).ok_or(TradeRefusal::UnknownItem);
        let Self {
            bags, lines, name, ..
        } = self;
        each(asked.take, name, |name, count| {
            let proto = item(name)?;
            lines.push(TradeLine::Take(Need { proto, count }));
            Ok(())
        })?;
        let into = bag_at(asked.give_into)?;
        each(asked.give, name, |name, count| {
            let proto = item(name)?;
            let bag = bags.get(into).ok_or(TradeRefusal::NoSuchBag)?;
            let held = bag.bind();
            let inventory = held.inventory.as_ref().ok_or(TradeRefusal::NotReady)?;
            let offer = inventory.offer(proto, count);
            let offer = offer.ok_or(TradeRefusal::UnknownItem)?;
            lines.push(TradeLine::Give { into, offer });
            Ok(())
        })?;
        for &[from, index, units, into] in moves.as_chunks::<MOVE>().0 {
            let from = bag_at(from)?;
            let bag = bags.get(from).ok_or(TradeRefusal::NoSuchBag)?;
            let found = bag.bind().id_of(index);
            lines.push(TradeLine::Move {
                from,
                item: found.ok_or(TradeRefusal::Items(
                    inventory_core::InventoryError::NoSuchItem,
                ))?,
                count: count(units)?,
                // -1 leaves the trade: sold, or dropped.
                into: (into != -1).then(|| bag_at(into)).transpose()?,
            });
        }
        Ok(())
    }

    /// The bags of the request, `first` before the others.
    fn bags(&mut self, first: Gd<ItemBag>, others: &VarArray) -> Result<Rc<Content>, TradeRefusal> {
        if others.len() >= MAX_TRADE_BAGS {
            return Err(TradeRefusal::TooMany);
        }
        let content = current(&first.bind().content);
        self.bags.push(first);
        for other in others.iter_shared() {
            let bag = other.try_to().map_err(|_| TradeRefusal::NoSuchBag)?;
            self.bags.push(bag);
        }
        let ready = self.bags.iter().all(Gd::is_instance_valid);
        content.filter(|_| ready).ok_or(TradeRefusal::NotReady)
    }

    fn balance(
        &mut self,
        attribute: &StringName,
        delta: i64,
    ) -> Result<Option<(AttributeId, i64)>, TradeRefusal> {
        const UNKNOWN: TradeRefusal = TradeRefusal::Balance(WholeRefusal::NoAttribute);
        if delta == 0 {
            return Ok(None);
        }
        self.name.clear();
        self.name.extend(GString::from(attribute).chars());
        let library = gas_godot::library().ok_or(TradeRefusal::NotReady)?;
        let id = library.attribute_id(&self.name).ok_or(UNKNOWN)?;
        Ok(Some((id, delta)))
    }
}

#[godot_api(secondary)]
impl ItemBag {
    /// Buys, sells, crafts, stores or picks up in one step over this bag and `others`, with
    /// one balance of `owner`: all of it or nothing. Bags are numbered from this one, 0.
    ///
    /// `others` is a plain array of bags: a graph passes no typed one.
    /// `take_names` are consumed from the bags in order; `give_names` go into the bag
    /// `give_into`; `moves` holds four numbers for each stack that moves with its state:
    /// from which bag, its index there, how many units, and into which bag (-1: out).
    /// `revisions` is empty or what each listed bag's `revision` answered. `delta` moves
    /// the whole-number base of `attribute`, negative to pay. Answers 0, or why not.
    #[func(gd_self)]
    #[allow(
        clippy::too_many_arguments,
        reason = "a graph wires each part of a request"
    )]
    pub fn trade(
        this: Gd<Self>,
        owner: Gd<AbilitySystemComponent>,
        attribute: StringName,
        delta: i64,
        others: VarArray,
        revisions: PackedInt64Array,
        take_names: PackedStringArray,
        take_counts: PackedInt64Array,
        give_names: PackedStringArray,
        give_counts: PackedInt64Array,
        give_into: i64,
        moves: PackedInt64Array,
    ) -> i64 {
        let asked = Asked {
            take: (&take_names, &take_counts),
            give: (&give_names, &give_counts),
            give_into,
            moves: &moves,
        };
        let mut read = READ.take();
        let done = read.bags(this, &others).and_then(|content| {
            for revision in revisions.as_slice() {
                // A negative number was never a revision of a bag.
                let revision = u64::try_from(*revision).map_err(|_| TradeRefusal::Stale)?;
                read.revisions.push(revision);
            }
            read.lines(&asked, &content)?;
            let price = read.balance(&attribute, delta)?;
            trade(&Trade {
                owner: &owner,
                bags: &read.bags,
                revisions: &read.revisions,
                lines: &read.lines,
                price,
            })
        });
        read.bags.clear();
        read.revisions.clear();
        read.lines.clear();
        READ.set(read);
        match done {
            Ok(()) => 0,
            Err(refused) => refused.code(),
        }
    }
}
