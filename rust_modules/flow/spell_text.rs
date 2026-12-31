//! What the spell screen says of the picked skill: its words from the
//! translations and its numbers from the rows, as Unreal's abilities write them.
//! Unreal's rich text marks are kept: a `<Name>…</>` run takes the theme's
//! `Spell<Name>` font, size and colour, and the rest `SpellDefault`'s.

use godot::classes::{Control, RichTextLabel};
use godot::prelude::*;

use super::hud;
use crate::modules::loadout::{self, Kind};

fn said(screen: &Gd<Control>, key: &str) -> String {
    screen.tr(key).to_string()
}

fn marked(style: &str, words: impl std::fmt::Display) -> String {
    format!("<{style}>{words}</>")
}

/// Writes `words` into a description box, each run in its style.
pub fn write(label: &mut Gd<RichTextLabel>, words: &str) {
    const ALL: &str = "SpellDefault";
    let outline = label
        .get_theme_constant_ex("outline_size")
        .theme_type(ALL)
        .done();
    let edge = label
        .get_theme_color_ex("font_outline_color")
        .theme_type(ALL)
        .done();
    label.clear();
    label.push_outline_size(outline);
    label.push_outline_color(edge);
    for part in words.split("</>") {
        let (plain, styled) = match part.split_once('<') {
            Some((plain, rest)) => (plain, rest.split_once('>')),
            None => (part, None),
        };
        run(label, "Default", plain);
        if let Some((style, words)) = styled {
            run(label, style, words);
        }
    }
    label.pop_all();
}

fn run(label: &mut Gd<RichTextLabel>, style: &str, words: &str) {
    if words.is_empty() {
        return;
    }
    let kind = ["Spell", style].concat();
    let Some(font) = label.get_theme_font_ex("font").theme_type(&kind).done() else {
        return;
    };
    let size = label
        .get_theme_font_size_ex("font_size")
        .theme_type(&kind)
        .done();
    let color = label
        .get_theme_color_ex("font_color")
        .theme_type(&kind)
        .done();
    label.push_font_ex(&font).font_size(size).done();
    label.push_color(color);
    label.add_text(words);
    label.pop();
    label.pop();
}

/// The entry of `level` in a list with one for each level from 1; the last one
/// past its end.
fn at(list: &[f64], level: i64) -> Option<&f64> {
    usize::try_from(level - 1)
        .ok()
        .and_then(|index| list.get(index))
        .or_else(|| list.last())
}

/// An offensive spell at `level`, under `title`.
fn offensive(screen: &Gd<Control>, row: &str, level: i64, title: &str) -> String {
    let Some(found) = crate::data::spell::row(row) else {
        return String::new();
    };
    let paid = |name: &str| {
        crate::data::abilities::row(name)
            .and_then(|held| at(&held.cost_by_level, level).copied())
    };
    // A beam spell pays while it runs, by its drain.
    let mana = match paid(row).or_else(|| paid(&[row, "Drain"].concat())) {
        Some(mana) => mana,
        None => 0.0,
    };
    let cooldown = crate::data::abilities::row(row)
        .and_then(|held| at(&held.cooldown_by_level, level).copied());
    let cooldown = match cooldown {
        Some(seconds) => seconds,
        None => 0.0,
    };
    // A curve lists its values from level 0.
    let damage = crate::data::curve::row(&found.damage_curve).and_then(|curve| {
        usize::try_from(level)
            .ok()
            .and_then(|index| curve.values.get(index))
            .or_else(|| curve.values.last())
            .copied()
    });
    let damage = match damage {
        Some(damage) => damage.trunc(),
        None => 0.0,
    };
    let key = ["DESC_", &row.to_uppercase()].concat();
    let more = [key.as_str(), "_MORE"].concat();
    let several = said(screen, &more);
    let body = if level > 1 && several != more {
        several
    } else {
        said(screen, &key)
    };
    // Unreal writes the head's labels, each up to its colon, small.
    let head: Vec<String> = said(screen, "DESC_HEAD")
        .split('\n')
        .map(|line| match line.split_once(": ") {
            Some((label, value)) => [&marked("Small", [label, ": "].concat()), value].concat(),
            None => line.to_owned(),
        })
        .collect();
    [
        ("{title}", marked("Title", title)),
        ("{level}", marked("Level", level)),
        ("{mana}", marked("ManaCost", format!("{mana:.1}"))),
        ("{cooldown}", marked("Cooldown", format!("{cooldown:.1}"))),
        ("{damage}", marked("Damage", damage)),
        ("{shots}", level.min(found.count).to_string()),
        ("{chains}", level.min(found.count - 1).to_string()),
        ("{all}", found.count.to_string()),
    ]
    .iter()
    .fold([head.join("\n"), body].concat(), |text, (mark, value)| {
        text.replace(mark, value)
    })
}

/// The two boxes: the picked skill as it is, and as its next level leaves it.
pub fn boxes(screen: &Gd<Control>, row: &str, rank: u8, level: i64) -> (String, String) {
    let filled = |key: &str, level: String| said(screen, key).replace("{level}", &level);
    let needed = crate::data::spell::row(row).map_or(0, |spell| spell.level_requirement);
    if rank == 0 && level < needed {
        // Unreal writes the locked level as plain words.
        return (filled("DESC_LOCKED", needed.to_string()), String::new());
    }
    // A skill that can be learned reads as its first level, as in Unreal.
    let held = i64::from(rank.max(1));
    if loadout::kind(row) == Some(Kind::Passive) {
        return (
            filled("DESC_PASSIVE", marked("Level", held)),
            filled("DESC_PASSIVE_NEXT", marked("Level", held + 1)),
        );
    }
    let title = said(screen, &hud::skill_key(row)).to_uppercase();
    (
        offensive(screen, row, held, &title),
        offensive(screen, row, held + 1, &said(screen, "DESC_NEXT")),
    )
}
