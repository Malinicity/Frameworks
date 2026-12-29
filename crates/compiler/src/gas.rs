//! The attributes, tags and effects of a game: the rows of four tables, written
//! as what the game hands to the GAS library. `Attribute` rows are the numbered
//! attributes of one set (named like its table), `Tag` rows are tag names,
//! `Effect` rows are effects and `Change` rows say what an effect does to an
//! attribute. Abilities are not here: they are code, and name the effects.
//! The attributes and their bounds are written by `attributes`, the rows of the
//! `Cue` table, which bind tags to scenes, by `cues`, and the tags, grants and
//! cues of an effect by `parts`.

mod changes;
mod cues;
mod effect;
mod parts;
mod stacking;

use crate::attributes::attribute_set;
use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::relations;
use crate::rows::{named, table};
use changes::{
    CALCULATED, CALLED, CHANGE, SCALED, SOURCED, calculation_of, caller_of, coefficient_of,
    source_of,
};
use effect::{Said, effect};
use visual::semantic::{Row, Structure, Symbols};

const DECLARE: &str = "pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
";

struct Rows<'a> {
    structure: &'a Structure,
    rows: &'a [Row],
}

fn rows<'a>(symbols: &'a Symbols, name: &str) -> Result<Option<(Rows<'a>, &'a str)>, &'static str> {
    let found = table(
        symbols,
        name,
        "A document holds one table of each kind of GAS row.",
    )?;
    Ok(found.map(|(structure, held)| {
        let set = named(symbols, held).map_or("", |name| name);
        (
            Rows {
                structure,
                rows: &held.rows,
            },
            set,
        )
    }))
}

fn plain(name: &str) -> Result<&str, &'static str> {
    if name.is_empty() {
        Err("An attribute, tag or effect needs a name.")
    } else {
        Ok(name)
    }
}

pub fn gas(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let (attributes, tags, effects, changes) = (
        rows(symbols, "Attribute")?,
        rows(symbols, "Tag")?,
        rows(symbols, "Effect")?,
        rows(symbols, "Change")?,
    );
    let tag_names: Vec<&str> = tags
        .iter()
        .flat_map(|(held, _)| held.rows.iter().map(|row| &*row.name))
        .collect();
    // Read before anything is left out: a cue with no rules beside it is refused.
    let cues = cues::cue_scenes(symbols)?;
    let effect_names: Vec<&str> = effects
        .iter()
        .flat_map(|(held, _)| held.rows.iter().map(|row| &*row.name))
        .collect();
    let parts = parts::parts(symbols)?;
    if attributes.is_none() && tags.is_none() && effects.is_none() && changes.is_none() {
        return Ok(None);
    }
    let empty = |held: &Option<(Rows<'_>, &str)>| {
        held.as_ref().is_none_or(|(rows, _)| rows.rows.is_empty())
    };
    if empty(&attributes) && empty(&tags) && empty(&effects) {
        return Ok(None);
    }
    let mut out = String::new();
    let mut names = Vec::new();
    if let Some((held, _)) = &attributes {
        for (at, row) in held.rows.iter().enumerate() {
            names.push(plain(&row.name)?);
            out.push_str(
                &[
                    "pub const ",
                    &upper(&row.name),
                    ": gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(",
                    &(at + 1).to_string(),
                    ");\n",
                ]
                .concat(),
            );
        }
    }
    out.push_str(
        "\npub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {\n",
    );
    for name in &tag_names {
        out.push_str(&["    declarations.add(", &quoted(plain(name)?), ").ok()?;\n"].concat());
    }
    if tag_names.is_empty() {
        out.push_str("    let _ = declarations;\n");
    }
    out.push_str("    Some(())\n}\n\n");
    if !empty(&changes) {
        out.push_str(CHANGE);
    }
    if let Some((held, _)) = &changes
        && held
            .rows
            .iter()
            .any(|row| source_of(held.structure, row).is_ok_and(|name| !name.is_empty()))
    {
        out.push_str(SOURCED);
    }
    if let Some((held, _)) = &changes
        && held
            .rows
            .iter()
            .any(|row| calculation_of(held.structure, row).is_ok_and(|name| !name.is_empty()))
    {
        out.push_str(CALCULATED);
    }
    if let Some((held, _)) = &changes {
        // Which of the two writers the rows with a Caller need.
        let called: Vec<bool> = held
            .rows
            .iter()
            .filter(|row| caller_of(held.structure, row).is_ok_and(|tag| !tag.is_empty()))
            .map(|row| coefficient_of(held.structure, row).is_ok_and(|by| by != 1.0))
            .collect();
        if called.contains(&false) {
            out.push_str(CALLED);
        }
        if called.contains(&true) {
            out.push_str(SCALED);
        }
    }
    out.push_str(DECLARE);
    let mut body = String::new();
    if let Some((held, set)) = &attributes {
        body.push_str(&attribute_set(held.structure, held.rows, set)?);
    }
    // Every name the rows give is that of a row of its table.
    for held in [&changes, &effects, &attributes].into_iter().flatten() {
        relations::admit(symbols, held.0.structure, held.0.rows, |_| true)?;
    }
    let abilities = table(
        symbols,
        "Ability",
        "A document holds one table of abilities.",
    )?;
    if let Some((structure, held)) = abilities {
        relations::admit(symbols, structure, &held.rows, |_| true)?;
    }
    let said = Said {
        changes: &changes,
        parts: &parts,
    };
    if let Some((held, _)) = &effects {
        for row in held.rows {
            body.push_str(&effect(held.structure, row, &said)?);
        }
    }
    if let Some((shared, written)) =
        crate::abilities::abilities(symbols, &effect_names, &names, &tag_names)?
    {
        out = out.replacen(DECLARE, &[shared, DECLARE].concat(), 1);
        body.push_str(&written);
    }
    if !body.contains("library") {
        out.push_str("    let _ = library;\n");
    }
    if !body.contains("table.find") {
        out.push_str("    let _ = table;\n");
    }
    out.push_str(&body);
    // After the checks of the text above: a scene path is not a use of anything.
    out.push_str(&cues);
    out.push_str("    Some(())\n}\n");
    Ok(Some(out))
}
