//! The items of a game: the rows of the table of the structure `Item`, written
//! as the catalog of the inventory core. A row is one kind of item and its
//! number is the order of the row, so an item keeps its number while the rows
//! before it stay.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{has, said, table, text, whole};
use visual::graph::Literal;
use visual::semantic::{Structure, Symbols};

/// The structure a table must be of to hold items, and the fields it has.
pub const STRUCTURE: &str = "Item";
const MOST_STATE: usize = 8;

/// The pictures of the items, chained on the catalog; outside what a save signs.
pub fn icons(symbols: &Symbols) -> Result<String, &'static str> {
    let Some((structure, table)) =
        table(symbols, STRUCTURE, "A document holds one table of items.")?
    else {
        return Ok(String::new());
    };
    if !has(structure, "Icon") {
        return Ok(String::new());
    }
    let mut rows = Vec::new();
    for row in &table.rows {
        let wrong = "Icon is the path of a texture, or empty.";
        let path = text(structure, &row.value, "Icon", wrong)?;
        if !path.is_empty() {
            rows.push(["(", &upper(&row.name), ", ", &quoted(path), ")"].concat());
        }
    }
    Ok(if rows.is_empty() {
        String::new()
    } else {
        [".with_item_icons(&[", &rows.join(", "), "])"].concat()
    })
}

struct Proto {
    name: String,
    width: u8,
    height: u8,
    mass: u32,
    max_stack: u32,
    slots: u64,
    fills: u8,
    state: Vec<i64>,
}

fn proto(structure: &Structure, name: &str, row: &Literal) -> Result<Proto, &'static str> {
    let width = whole(
        structure,
        row,
        "Width",
        "Width is a whole number from 1 to 255.",
    )?;
    let height = whole(
        structure,
        row,
        "Height",
        "Height is a whole number from 1 to 255.",
    )?;
    let mass = whole(
        structure,
        row,
        "Mass",
        "Mass is a whole number, zero or more.",
    )?;
    let stack = whole(
        structure,
        row,
        "MaxStack",
        "MaxStack is a whole number from 1.",
    )?;
    let slots = whole(
        structure,
        row,
        "Slots",
        "Slots is a whole number from 0 to 2^63.",
    )?;
    let fills = whole(
        structure,
        row,
        "Fills",
        "Fills is a whole number, at most the slots it uses.",
    )?;
    let size = |value: i64, wrong| u8::try_from(value).ok().filter(|v| *v > 0).ok_or(wrong);
    let slots = u64::try_from(slots).map_err(|_| "Slots is a whole number from 0 to 2^63.")?;
    let fills = u8::try_from(fills)
        .ok()
        .filter(|fills| u32::from(*fills) <= slots.count_ones())
        .ok_or("Fills is a whole number, at most the slots it uses.")?;
    let Literal::List { items, .. } = said(structure, row, "State")? else {
        return Err("State is a list of whole numbers.");
    };
    let state = items
        .iter()
        .map(|item| match item {
            Literal::Integer(value) => Ok(*value),
            _ => Err("State is a list of whole numbers."),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if state.len() > MOST_STATE {
        return Err("State holds at most eight numbers.");
    }
    Ok(Proto {
        name: name.into(),
        width: size(width, "Width is a whole number from 1 to 255.")?,
        height: size(height, "Height is a whole number from 1 to 255.")?,
        mass: u32::try_from(mass).map_err(|_| "Mass is a whole number, zero or more.")?,
        max_stack: u32::try_from(stack)
            .ok()
            .filter(|stack| *stack > 0)
            .ok_or("MaxStack is a whole number from 1.")?,
        slots,
        fills,
        state,
    })
}

/// The source of the catalog, or `None` when the document has no table of items.
pub fn items(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let Some((structure, table)) =
        table(symbols, STRUCTURE, "A document holds one table of items.")?
    else {
        return Ok(None);
    };
    let protos = table
        .rows
        .iter()
        .map(|row| proto(structure, &row.name, &row.value))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(write(&protos)))
}

fn write(protos: &[Proto]) -> String {
    let mut out = String::new();
    for (at, item) in protos.iter().enumerate() {
        let name = upper(&item.name);
        let id = at.to_string();
        out.push_str(
            &[
                "pub const ",
                &name,
                ": inventory_core::ItemProtoId = inventory_core::ItemProtoId(",
                &id,
                ");\n",
            ]
            .concat(),
        );
    }
    out.push_str(
        &[
            "pub const ITEMS: [(&str, inventory_core::ItemProtoId); ",
            &protos.len().to_string(),
            "] = [\n",
        ]
        .concat(),
    );
    for item in protos {
        out.push_str(
            &[
                "    (",
                &quoted(&item.name),
                ", ",
                &upper(&item.name),
                "),\n",
            ]
            .concat(),
        );
    }
    out.push_str("];\n\n");
    out.push_str("pub fn catalog() -> Option<inventory_core::Catalog> {\n");
    out.push_str("    let mut items = inventory_core::CatalogBuilder::new();\n");
    for item in protos {
        let state: Vec<String> = item.state.iter().map(ToString::to_string).collect();
        out.push_str(
            &[
                "    items\n        .add(inventory_core::ItemPrototype {\n",
                "            size: (",
                &item.width.to_string(),
                ", ",
                &item.height.to_string(),
                "),\n",
                "            mass: inventory_core::Mass(",
                &item.mass.to_string(),
                "),\n",
                "            max_stack: ",
                &item.max_stack.to_string(),
                ",\n",
                "            slots: inventory_core::SlotSet::from_bits(",
                &item.slots.to_string(),
                "),\n",
                "            fills: ",
                &item.fills.to_string(),
                ",\n",
                "            state: inventory_core::StateSchema::new(&[",
                &state.join(", "),
                "])?,\n",
                "        })\n        .ok()?;\n",
            ]
            .concat(),
        );
    }
    out.push_str("    Some(items.build())\n}\n");
    out
}
