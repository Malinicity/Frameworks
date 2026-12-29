//! The tables of the game: every column and table that says more of an effect.

use crate::support::Made;
use crate::tables::{Said, add, seconds, text};
use visual::authoring::Authoring;
use visual::graph::Literal;
use visual::semantic::Symbols;

fn whole(column: &str, value: i64) -> (&str, Literal) {
    (column, Literal::Integer(value))
}

fn yes(column: &str) -> (&str, Literal) {
    (column, Literal::Boolean(true))
}

/// A table whose columns are all text and whose rows say each of them.
fn words(symbols: &mut Symbols, at: u32, name: &str, columns: &[&str], rows: &[&[&str]]) {
    const ROWS: [&str; 10] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let defaults: Vec<(&str, Literal)> = columns.iter().map(|column| (*column, text(""))).collect();
    let rows: Vec<(&str, Said)> = ROWS
        .iter()
        .zip(rows)
        .map(|(row, values)| {
            let cells = columns.iter().zip(*values);
            (*row, cells.map(|(c, value)| (*c, text(value))).collect())
        })
        .collect();
    add(symbols, at, name, &defaults, &rows);
}

fn effects(symbols: &mut Symbols) {
    let lasting = |seconds_held: f64| vec![whole("Policy", 1), ("Duration", seconds(seconds_held))];
    let held = || vec![whole("Policy", 2)];
    let with = |mut row: Said<'static>, more: Said<'static>| {
        row.extend(more);
        row
    };
    let rage = with(
        lasting(3.0),
        vec![
            whole("Stacking", 2),
            whole("StackLimit", 3),
            yes("RefreshDuration"),
            ("Overflow", text("Burst")),
        ],
    );
    let charge = vec![
        whole("Policy", 3),
        whole("Turns", 1),
        whole("Stacking", 2),
        whole("Expiration", 1),
    ];
    let flat = with(
        held(),
        vec![
            whole("Stacking", 2),
            ("StackMagnitude", Literal::Boolean(false)),
        ],
    );
    let shield = with(
        held(),
        vec![
            whole("Stacking", 1),
            whole("StackLimit", 1),
            yes("DenyOverflow"),
            yes("ClearOnOverflow"),
        ],
    );
    let timed = with(
        lasting(30.0),
        vec![("DurationCaller", text("Data.Duration"))],
    );
    let bleed = with(held(), vec![whole("Stacking", 1), whole("StackLimit", 2)]);
    // Two periodic effects that differ only in what applying them again does.
    let periodic = |again| {
        let single = vec![whole("Stacking", 2), whole("StackLimit", 1)];
        let timed = vec![("Period", seconds(1.0)), yes(again)];
        with(with(lasting(3.0), single), timed)
    };
    add(
        symbols,
        90_200,
        "Effect",
        &[
            whole("Policy", 0),
            ("Duration", seconds(0.0)),
            ("DurationCaller", text("")),
            ("Turns", Literal::Integer(0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
            whole("Stacking", 0),
            whole("StackLimit", 0),
            ("StackMagnitude", Literal::Boolean(true)),
            ("RefreshDuration", Literal::Boolean(false)),
            ("ResetPeriod", Literal::Boolean(false)),
            whole("Expiration", 0),
            ("DenyOverflow", Literal::Boolean(false)),
            ("ClearOnOverflow", Literal::Boolean(false)),
            ("Overflow", text("")),
            ("Chance", seconds(1.0)),
        ],
        &[
            ("Rage", rage),
            ("Burst", vec![]),
            ("Charge", charge),
            ("Flat", flat),
            ("Shield", shield),
            ("Ward", held()),
            ("Poison", with(lasting(30.0), vec![])),
            ("Cure", vec![]),
            ("Finisher", vec![]),
            ("Stance", held()),
            ("Stun", held()),
            ("Never", vec![("Chance", seconds(0.0))]),
            ("Nothing", vec![]),
            ("Timed", timed),
            ("Silence", held()),
            ("Interrupt", vec![]),
            ("Sting", vec![]),
            ("Bleed", bleed),
            ("Drip", periodic("RefreshDuration")),
            ("Drop", periodic("ResetPeriod")),
        ],
    );
}

/// The document of `authoring` with the tables of the rules in it.
pub fn tables(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let base = |value| vec![("Base", seconds(value))];
    add(
        symbols,
        90_000,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &[
            ("Health", base(100.0)),
            ("Attack", base(10.0)),
            ("Mana", base(50.0)),
            ("Focus", base(50.0)),
        ],
    );
    let tags = [
        "Effect.Poison",
        "State.Guard",
        "State.Marked",
        "State.Poisoned",
        "Ability.Melee",
        "Cue.Ward",
        "Data.Duration",
        "Data.Amount",
        "Cooldown.Smite",
    ]
    .map(|tag| (tag, vec![]));
    add(symbols, 90_100, "Tag", &[("Note", text(""))], &tags);
    effects(symbols);
    let change = |effect, attribute, amount| {
        vec![
            ("Effect", text(effect)),
            ("Attribute", text(attribute)),
            ("Amount", seconds(amount)),
        ]
    };
    let mut called = change("Timed", "Attack", 2.0);
    called.push(("Caller", text("Data.Amount")));
    add(
        symbols,
        90_300,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            whole("Operation", 0),
            ("Amount", seconds(0.0)),
            ("Caller", text("")),
        ],
        &[
            ("f", called),
            ("a", change("Rage", "Attack", 10.0)),
            ("b", change("Burst", "Mana", -5.0)),
            ("c", change("Charge", "Attack", 5.0)),
            ("d", change("Flat", "Attack", 1.0)),
            ("e", change("Finisher", "Health", -10.0)),
            ("g", change("Sting", "Health", -10.0)),
            ("h", change("Bleed", "Attack", 1.0)),
            ("i", change("Drip", "Focus", -1.0)),
            ("j", change("Drop", "Focus", -1.0)),
        ],
    );
    let smite = vec![
        ("Effect", text("Sting")),
        ("Cost", text("Mana")),
        ("CostAmount", seconds(10.0)),
        ("Cooldown", seconds(30.0)),
        ("CooldownTag", text("Cooldown.Smite")),
        ("Tags", text("Ability.Melee")),
    ];
    add(
        symbols,
        90_400,
        "Ability",
        &[
            ("Effect", text("")),
            whole("Target", 0),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
            ("Graph", text("")),
            ("Tags", text("")),
        ],
        &[
            ("Jab", vec![("Effect", text("Nothing"))]),
            ("Hasten", vec![("Graph", text("Hasten"))]),
            ("Smite", smite),
            (
                "Channel",
                vec![("Graph", text("Channel")), ("Tags", text("Ability.Melee"))],
            ),
            ("Hum", vec![("Graph", text("Hum"))]),
        ],
    );
    words(
        symbols,
        90_500,
        "EffectTag",
        &["Effect", "Role", "Tag"],
        &[
            &["Ward", "Immunity", "Effect.Poison"],
            &["Poison", "Asset", "Effect.Poison"],
            &["Poison", "Grant", "State.Poisoned"],
            &["Cure", "Remove", "Effect.Poison"],
            &["Finisher", "Require", "State.Marked"],
            &["Finisher", "Forbid", "State.Guard"],
            &["Stun", "BlockAbilities", "Ability.Melee"],
            &["Stun", "CancelAbilities", "Ability.Melee"],
            &["Silence", "BlockAbilities", "Ability.Melee"],
            &["Interrupt", "CancelAbilities", "Ability.Melee"],
        ],
    );
    words(
        symbols,
        90_600,
        "EffectGrant",
        &["Effect", "Ability"],
        &[&["Stance", "Jab"]],
    );
    words(
        symbols,
        90_700,
        "EffectCue",
        &["Effect", "Tag"],
        &[&["Ward", "Cue.Ward"]],
    );
    words(
        symbols,
        90_800,
        "Cue",
        &["Tag", "Scene"],
        &[&["Cue.Ward", "res://spark.tscn"]],
    );
    // A table is named apart from the structure of its rows, as the editor names them.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}
