//! One trade over several bags and one balance of an actor, committed whole.
//!
//! The bags are lent and their copies worked on by `inventory_core`; the balance is
//! staged by `gas_core`. Then, with nothing left that can fail, both are written and
//! only then told: the balance's `attribute_changed`, and `items_changed` of each bag
//! that moved. A refusal leaves every bag and the balance as they were, and tells nothing.

use super::ItemBag;
use super::bundle::BundleStatus;
use gas_core::identity::{AttributeId, EntityId};
use gas_core::world::{WholeWritten, World};
use gas_godot::{AbilitySystemComponent, with_world};
use godot::prelude::*;
use inventory_core::{
    Inventory, ItemId, MAX_TRADE_BAGS, MAX_TRADE_LINES, Offer, TradeError, TradeLine,
};
use std::cell::Cell;

/// What one trade asks for.
pub struct Trade<'a> {
    /// Whose balance moves; a trade is refused while it is leaving.
    pub owner: &'a Gd<AbilitySystemComponent>,
    /// The bags, in the order materials are consumed. One listed twice counts once.
    pub bags: &'a [Gd<ItemBag>],
    /// What `revision` answered for each listed bag, so a request made of an older bag is
    /// refused; empty to ask for none.
    pub revisions: &'a [u64],
    /// What to do; bags are named by their place in `bags`.
    pub lines: &'a [TradeLine],
    /// The balance to move and by how much: negative pays, positive is paid.
    pub price: Option<(AttributeId, i64)>,
}

/// Why a trade changed nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TradeRefusal {
    /// The owner, a bag or the world is not ready.
    NotReady,
    /// Lists that go in step differ in length.
    Mismatched,
    /// Nothing is asked for.
    Empty,
    /// More bags or lines than a trade holds.
    TooMany,
    /// A count of zero or less.
    InvalidCount,
    /// No item of the content has that name.
    UnknownItem,
    /// A line names no bag of the trade, or moves a stack into its own bag.
    NoSuchBag,
    /// A bag changed since the revision given.
    Stale,
    /// A bag or the world is at work.
    Busy,
    /// A bag, the owner or what holds them was asked to be freed.
    Leaving,
    /// The items refused.
    Items(inventory_core::InventoryError),
    /// The balance refused.
    Balance(gas_core::attributes::WholeRefusal),
}

impl TradeRefusal {
    /// The number a graph reads; 0 is success. 1 to 15 mean what they do for a bundle.
    #[must_use]
    pub fn code(self) -> i64 {
        use gas_core::attributes::WholeRefusal as Whole;
        match self {
            Self::NotReady => 1,
            Self::Mismatched => 2,
            Self::Empty => 3,
            Self::TooMany => 4,
            Self::InvalidCount => 5,
            Self::UnknownItem => 6,
            Self::Items(error) => BundleStatus::from(error).code(),
            Self::Stale => 16,
            Self::Busy => 17,
            Self::Leaving => 18,
            Self::NoSuchBag => 19,
            Self::Balance(Whole::NoAttribute) => 20,
            Self::Balance(Whole::NotWhole) => 21,
            Self::Balance(Whole::Insufficient) => 22,
            Self::Balance(Whole::Overflow) => 23,
            Self::Balance(Whole::Limited) => 24,
        }
    }
}

impl From<TradeError> for TradeRefusal {
    fn from(error: TradeError) -> Self {
        match error {
            TradeError::TooMany => Self::TooMany,
            TradeError::NoSuchBag => Self::NoSuchBag,
            // Bags lent under one installation are of its content.
            TradeError::Foreign => Self::NotReady,
            TradeError::Items(error) => Self::Items(error),
        }
    }
}

impl ItemBag {
    /// New units of an item of the content, with the state they start with.
    #[must_use]
    pub fn offer_of(&self, name: &str, count: u32) -> Option<Offer> {
        let content = crate::content::current(&self.content)?;
        self.inventory.as_ref()?.offer(content.item(name)?, count)
    }

    /// The stack a graph names by `index`, for a line of a trade.
    #[must_use]
    pub fn stack_id(&self, index: i64) -> Option<ItemId> {
        self.id_of(index)
    }
}

/// One bag lent to the trade.
struct Held {
    node: Gd<ItemBag>,
    working: Inventory,
    revision: u64,
}

impl AsMut<Inventory> for Held {
    fn as_mut(&mut self) -> &mut Inventory {
        &mut self.working
    }
}

thread_local! {
    /// The room a trade works in, kept so that a warmed one allocates nothing.
    static ROOM: Cell<(Vec<Held>, Vec<TradeLine>)> = const { Cell::new((Vec::new(), Vec::new())) };
}

/// The distinct bags of a request, and which of them each listed one is.
struct Listed<'a> {
    bags: [Option<&'a Gd<ItemBag>>; MAX_TRADE_BAGS],
    distinct: usize,
    place: [usize; MAX_TRADE_BAGS],
}

/// Whether the node, or anything that holds it, was asked to be freed.
fn leaving(node: Gd<Node>) -> bool {
    let mut at = Some(node);
    while let Some(node) = at {
        if node.is_queued_for_deletion() {
            return true;
        }
        at = node.get_parent();
    }
    false
}

/// Checks every bag before any is lent.
fn listed(bags: &[Gd<ItemBag>]) -> Result<Listed<'_>, TradeRefusal> {
    let mut found = Listed {
        bags: [None; MAX_TRADE_BAGS],
        distinct: 0,
        place: [0; MAX_TRADE_BAGS],
    };
    for (bag, place) in bags.iter().zip(&mut found.place) {
        if !bag.is_instance_valid() {
            return Err(TradeRefusal::NotReady);
        }
        let id = bag.instance_id();
        let mut earlier = found.bags.iter().flatten();
        if let Some(at) = earlier.position(|held| held.instance_id() == id) {
            *place = at;
            continue;
        }
        if leaving(bag.clone().upcast()) {
            return Err(TradeRefusal::Leaving);
        }
        {
            let held = bag.bind();
            if held.lent {
                return Err(TradeRefusal::Busy);
            }
            let content = crate::content::current(&held.content);
            if held.inventory.is_none() || content.is_none() {
                return Err(TradeRefusal::NotReady);
            }
        }
        let slot = found.bags.get_mut(found.distinct);
        *slot.ok_or(TradeRefusal::TooMany)? = Some(bag);
        *place = found.distinct;
        found.distinct += 1;
    }
    Ok(found)
}

/// The line with its bags named by their place among the distinct ones.
fn placed(line: TradeLine, place: &[usize]) -> Result<TradeLine, TradeRefusal> {
    let at = |listed: usize| place.get(listed).copied().ok_or(TradeRefusal::NoSuchBag);
    Ok(match line {
        TradeLine::Take(need) => TradeLine::Take(need),
        TradeLine::Give { into, offer } => TradeLine::Give {
            into: at(into)?,
            offer,
        },
        TradeLine::Move {
            from,
            item,
            count,
            into,
        } => TradeLine::Move {
            from: at(from)?,
            item,
            count,
            into: into.map(at).transpose()?,
        },
    })
}

/// Commits the bags that changed and ends every loan.
fn commit(held: &mut Vec<Held>, told: &mut [Option<Gd<ItemBag>>; MAX_TRADE_BAGS]) {
    for (bag, told) in held.drain(..).zip(told) {
        let Held {
            mut node,
            working,
            revision,
        } = bag;
        if working.revision() == revision {
            ItemBag::release(&mut node, working);
        } else {
            ItemBag::give_back(&mut node, working);
            *told = Some(node);
        }
    }
}

/// Lends, checks and works; everything is still uncommitted when it answers.
fn prepare(
    request: &Trade<'_>,
    listed: &Listed<'_>,
    held: &mut Vec<Held>,
    lines: &mut Vec<TradeLine>,
) -> Result<(), TradeRefusal> {
    for bag in listed.bags.iter().flatten() {
        let mut node = (*bag).clone();
        let (working, _) = ItemBag::lend(&mut node).ok_or(TradeRefusal::NotReady)?;
        let revision = working.revision();
        held.push(Held {
            node,
            working,
            revision,
        });
    }
    let place = listed.place.get(..request.bags.len());
    let place = place.ok_or(TradeRefusal::TooMany)?;
    for (wanted, at) in request.revisions.iter().zip(place) {
        let current = held.get(*at).map(|bag| bag.revision);
        if current != Some(*wanted) {
            return Err(TradeRefusal::Stale);
        }
    }
    for line in request.lines {
        lines.push(placed(*line, place)?);
    }
    inventory_core::trade(held, lines)?;
    Ok(())
}

/// Writes the balance, then the bags, then tells the balance. An error wrote nothing.
fn pay(
    world: &mut World,
    owner: EntityId,
    (attribute, delta): (AttributeId, i64),
    held: &mut Vec<Held>,
    told: &mut [Option<Gd<ItemBag>>; MAX_TRADE_BAGS],
) -> Result<(), TradeRefusal> {
    let staged = world
        .stage_whole(owner, attribute, delta)
        .map_err(TradeRefusal::Balance)?;
    let written: WholeWritten = world
        .commit_whole(staged)
        .map_err(|_| TradeRefusal::NotReady)?;
    commit(held, told);
    world.publish_whole(written);
    Ok(())
}

/// Does the whole trade, or nothing. Listeners are told once everything is committed.
pub fn trade(request: &Trade<'_>) -> Result<(), TradeRefusal> {
    if request.bags.len() > MAX_TRADE_BAGS || request.lines.len() > MAX_TRADE_LINES {
        return Err(TradeRefusal::TooMany);
    }
    if !request.revisions.is_empty() && request.revisions.len() != request.bags.len() {
        return Err(TradeRefusal::Mismatched);
    }
    let price = request.price.filter(|(_, delta)| *delta != 0);
    if request.lines.is_empty() && price.is_none() {
        return Err(TradeRefusal::Empty);
    }
    if !request.owner.is_instance_valid() {
        return Err(TradeRefusal::NotReady);
    }
    if leaving(request.owner.clone().upcast()) {
        return Err(TradeRefusal::Leaving);
    }
    let owner = request.owner.bind().entity();
    let owner = owner.ok_or(TradeRefusal::NotReady)?;
    let listed = listed(request.bags)?;
    let (mut held, mut lines) = ROOM.take();
    held.reserve(MAX_TRADE_BAGS);
    lines.reserve(MAX_TRADE_LINES);
    let mut told: [Option<Gd<ItemBag>>; MAX_TRADE_BAGS] = Default::default();
    let done = prepare(request, &listed, &mut held, &mut lines).and_then(|()| match price {
        None => {
            commit(&mut held, &mut told);
            Ok(())
        }
        Some(price) => with_world(|world| pay(world, owner, price, &mut held, &mut told))
            .map_err(|_| TradeRefusal::Busy)
            .and_then(|paid| paid),
    });
    // What a refusal left lent goes back as it was.
    for mut bag in held.drain(..) {
        ItemBag::release(&mut bag.node, bag.working);
    }
    lines.clear();
    ROOM.set((held, lines));
    for bag in told.iter_mut().flatten() {
        ItemBag::tell_changed(bag);
    }
    done
}
