//! A row of abilities that gives its cost and its cooldown by level, one entry a level.

use super::tables::{seconds, text};
use super::{with_abilities, written};
use visual::graph::{Element, Literal};
use visual::semantic::{Held, Symbols};

/// A cell that lists numbers.
pub(super) fn numbers(values: &[f64]) -> Literal {
    Literal::List {
        of: Element::Float,
        items: values.iter().map(|&value| seconds(value)).collect(),
    }
}

/// The abilities with one field of the row Bolt changed.
fn said(field: &str, value: Literal) -> Symbols {
    changed(with_abilities("Damage"), field, value)
}

fn changed(mut symbols: Symbols, field: &str, value: Literal) -> Symbols {
    let Some(Held::Table(held)) = symbols.contents.last_mut().map(|held| &mut held.what) else {
        return symbols;
    };
    let Some(structure) = symbols.structures.iter().find(|of| of.id == held.of) else {
        return symbols;
    };
    let port = structure.fields.iter().find(|port| *port.name == *field);
    let row = held.rows.iter_mut().find(|row| *row.name == *"Bolt");
    if let Some(port) = port
        && let Some(row) = row
        && let Literal::Record { fields, .. } = &mut row.value
    {
        let mut kept: Vec<_> = fields
            .iter()
            .filter(|(at, _)| *at != port.id)
            .cloned()
            .collect();
        kept.push((port.id, value));
        *fields = kept.into();
    }
    symbols
}

#[test]
fn a_cost_and_a_cooldown_by_level_are_written() -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&with_abilities("Damage"))?;
    for line in [
        "amount: gas_core::magnitudes::Scalable::by_level(&[8.0, 12.0, 16.0]),",
        "cooldown.duration = 1.4;",
        "cooldown.duration_magnitude = Some(gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::by_level(&[1.4, 1.5, 1.6])));",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

/// Bolt cooling down by level in seconds and in turns at once.
fn turned() -> Symbols {
    let mut symbols = with_abilities("Damage");
    let Some(Held::Table(held)) = symbols.contents.last().map(|held| &held.what) else {
        return symbols;
    };
    let of = held.of;
    for structure in &mut symbols.structures {
        if structure.id == of {
            structure.fields.push(visual::semantic::Port {
                id: visual::graph::SymbolId::new(999),
                name: "CooldownTurns".into(),
                default: Literal::Integer(0),
            });
        }
    }
    changed(symbols, "CooldownTurns", Literal::Integer(2))
}

#[test]
fn a_wrong_list_by_level_says_why() {
    for (symbols, why) in [
        (
            said("CostAmount", seconds(5.0)),
            "CostAmount or by CostByLevel",
        ),
        (said("Cost", text("")), "needs a Cost"),
        (
            said("CostByLevel", numbers(&[8.0, -1.0])),
            "Each entry of CostByLevel",
        ),
        (
            said("CooldownByLevel", numbers(&[1.0, 0.0])),
            "Each entry of CooldownByLevel",
        ),
        (
            said("Cooldown", seconds(1.0)),
            "Cooldown or by CooldownByLevel",
        ),
        (turned(), "not both"),
        (said("CooldownTag", text("")), "needs a tag"),
        (said("CostByLevel", seconds(8.0)), "wrong kind"),
    ] {
        let got = compiler::content(&symbols);
        assert!(
            matches!(got, Err(said) if said.contains(why)),
            "{why}: {:?}",
            got.map(|_| ())
        );
    }
}

#[test]
fn the_browser_says_what_each_level_pays() {
    let lines = compiler::browse(&with_abilities("Damage"));
    let line = "Ability  Bolt  ·  applies Damage to its owner  ·  costs 8/12/16 Mana by level  ·  cooldown 1.4/1.5/1.6 s by level";
    assert!(lines.iter().any(|held| held == line), "{lines:#?}");
}
