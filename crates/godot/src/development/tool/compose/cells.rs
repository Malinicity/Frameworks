//! Painting the cells of a `TileMapLayer` with tiles of its set.

use super::act::{placeable, text};
use super::{Refused, Scene, Stop};
use godot::classes::{TileMapLayer, TileSet, TileSetAtlasSource};
use godot::prelude::*;

/// The bits of an alternative that name the tile; the others turn it over.
const ALTERNATIVE: i32 = 0x0FFF;

fn malformed() -> Stop {
    Stop::Failed(String::from("tool: an edit is not well formed"))
}

fn refuse(code: &'static str, at: &str, cell: Option<Vector2i>) -> Stop {
    let mut fields = vec![("node", at.to_owned())];
    fields.extend(cell.map(|held| ("cell", held.to_string())));
    Stop::Refused(Refused { code, fields })
}

/// The six numbers of a cell; every number arrives as a real one.
fn cell(held: &Variant) -> Result<[i32; 6], Stop> {
    let held = held.try_to::<VarArray>().map_err(|_| malformed())?;
    let read: Vec<i32> = held
        .iter_shared()
        .filter_map(|item| item.try_to::<f64>().ok())
        .map(|item| item as i32)
        .collect();
    <[i32; 6]>::try_from(read).map_err(|_| malformed())
}

/// Whether `set` has the tile; a source that is no atlas says so itself when drawn.
fn holds(set: &Gd<TileSet>, source: i32, atlas: Vector2i, alternative: i32) -> bool {
    if !set.has_source(source) {
        return false;
    }
    let held = set.get_source(source);
    match held.and_then(|held| held.try_cast::<TileSetAtlasSource>().ok()) {
        Some(tiles) => {
            tiles.has_tile(atlas)
                && (alternative == 0 || tiles.has_alternative_tile(atlas, alternative))
        }
        None => true,
    }
}

/// `["cells", node, [[x, y, source, atlas x, atlas y, alternative], …]]`.
pub(super) fn paint(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let at = text(edit, 1)?;
    let node = placeable(scene, &at)?;
    let layer = node.try_cast::<TileMapLayer>().ok();
    let layer = layer.and_then(|layer| layer.get_tile_set().map(|set| (layer, set)));
    let (mut layer, set) = layer.ok_or_else(|| refuse("not_tiles", &at, None))?;
    let cells = edit.get(2).and_then(|held| held.try_to::<VarArray>().ok());
    let before = layer.get_used_cells().len();
    for held in cells.ok_or_else(malformed)?.iter_shared() {
        let [x, y, source, atlas_x, atlas_y, alternative] = cell(&held)?;
        let (place, atlas) = (Vector2i::new(x, y), Vector2i::new(atlas_x, atlas_y));
        if source < 0 {
            layer.erase_cell(place);
            continue;
        }
        if !holds(&set, source, atlas, alternative & ALTERNATIVE) {
            return Err(refuse("no_tile", &at, Some(place)));
        }
        layer
            .set_cell_ex(place)
            .source_id(source)
            .atlas_coords(atlas)
            .alternative_tile(alternative)
            .done();
    }
    // Outside a tree, the layer keeps what was erased until it is told to update.
    layer.update_internals();
    let after = layer.get_used_cells().len();
    let said = |count: usize| [&count.to_string(), " cells"].concat();
    scene.row(&at, "tile_map_data", said(before), said(after));
    Ok(())
}
