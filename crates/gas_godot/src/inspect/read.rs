//! The rows of one ability system, in the words of the pages the overlay and
//! the console show. It reads the world and changes nothing of it.

use super::page::Page;
use crate::debug::pages::{Page as Shown, Row, Watched};
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::observe::Observed;
use gas_core::world::World;

/// The most rows of one list.
const ROWS: usize = 64;
/// How many lists share the room: those of one system.
pub(super) const LISTS: usize = 7;

fn cells(rows: Vec<Row>, kept: usize) -> Vec<Vec<String>> {
    let cut = |mut row: Row| {
        row.cells.truncate(kept);
        row.cells
    };
    rows.into_iter().map(cut).collect()
}

/// Each ability that is on cooldown: what is left of it and the tags that say
/// so.
fn cooldowns(seen: &Observed, world: &World, abilities: &[Row]) -> Vec<Vec<String>> {
    let found = seen.abilities.iter().zip(abilities);
    let cooling = found.filter(|(ability, _)| ability.cooldown.active);
    cooling
        .map(|(ability, row)| {
            let tags = ability.cooldown.tags.iter();
            let named: Vec<&str> = tags.filter_map(|tag| world.table().name(*tag)).collect();
            // The words of the page for what is left of it.
            let left = row.cells.get(3).map_or_else(String::new, Clone::clone);
            vec![ability.definition.name.clone(), left, named.join(", ")]
        })
        .collect()
}

fn list(page: &mut Page, code: &str, after: usize, rows: Vec<Vec<String>>) {
    let total = rows.len() as u64;
    page.list(code, after, ROWS, total, rows);
}

/// Write what `entity` holds now, and its `receipts`, of which there were
/// `seen`. An entity that is gone writes nothing.
pub(super) fn lists(
    page: &mut Page,
    world: &World,
    library: Option<&Library>,
    entity: EntityId,
    (seen_receipts, receipts): (u64, Vec<Vec<String>>),
) {
    let Some(seen) = world.observe(entity) else {
        return;
    };
    let watched = Watched::default();
    let rows = |shown: Shown| shown.rows(&seen, world, library, &watched);
    let abilities = rows(Shown::Abilities);
    let cooling = cooldowns(&seen, world, &abilities);
    // The last change of an attribute is heard by the overlay, not read.
    list(page, "A", LISTS, cells(rows(Shown::Attributes), 3));
    list(page, "E", LISTS - 1, cells(rows(Shown::Effects), 5));
    list(page, "G", LISTS - 2, cells(abilities, 5));
    list(page, "C", LISTS - 3, cooling);
    list(page, "T", LISTS - 4, cells(rows(Shown::Tags), 4));
    list(page, "W", LISTS - 5, cells(rows(Shown::Scopes), 4));
    page.list("R", 1, ROWS, seen_receipts, receipts);
}
