//! The abilities of a game: each row of the `Ability` table applies an effect
//! to its owner or to the target the activation names, after paying a cost and
//! with a cooldown, or runs the ability graph its `Graph` names. What it does
//! is a generated type that implements the trait of the core, not a program a
//! runtime reads.

use crate::emit::quoted;
use crate::relations::{lacks, named};
use crate::rows::{decimal, float, has, table, text, whole};
use visual::semantic::relations::Target;
use visual::semantic::{Row, Structure, Symbols};

mod starts;

const WRONG: &str = "A field of an ability has the wrong kind of value.";
const SEVERAL: &str = "A document holds one table of abilities.";

const APPLIES: &str = "struct Applies {
    effect: std::rc::Rc<gas_core::effects::EffectDefinition>,
    cues: Vec<gas_core::tags::TagId>,
}

impl gas_core::world::Ability for Applies {
    fn is_stateless(&self) -> bool {
        true
    }

    fn activate(&self, cx: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        let Some(needs_target) = cx
            .world
            .ability(cx.handle())
            .map(|grant| grant.definition.requires_event_target)
        else {
            return gas_core::world::Flow::Returned;
        };
        let recipient = if needs_target {
            cx.event().and_then(|event| event.target)
        } else {
            Some(cx.entity())
        };
        let Some(who) = recipient.filter(|&id| cx.world.contains(id)) else {
            return gas_core::world::Flow::Returned;
        };
        // A listener of the activation can have removed the target: asked again before paying.
        if cx.is_current()
            && cx.commit().status == gas_core::world::CommitStatus::Success
            && cx.is_current()
            && cx.world.contains(who)
        {
            let (level, source) = (cx.level(), Some(cx.entity()));
            if cx.world.apply(who, source, &self.effect, level).is_ok() {
                for cue in &self.cues {
                    if !cx.is_current() {
                        break;
                    }
                    cx.execute_cue(*cue);
                }
            }
        }
        gas_core::world::Flow::Returned
    }
}

";

/// The class of the graph a row runs, empty for one that applies an effect.
fn graph_of<'a>(structure: &'a Structure, row: &'a Row) -> Result<&'a str, &'static str> {
    match has(structure, "Graph") {
        true => text(structure, &row.value, "Graph", WRONG),
        false => Ok(""),
    }
}

/// The classes the rows of the table of abilities run.
pub(crate) fn graphs(symbols: &Symbols) -> Result<Vec<&str>, &'static str> {
    let classes = |to| to == Target::Class;
    let found = named(symbols, classes, (SEVERAL, WRONG))?;
    Ok(found.into_iter().map(|(_, graph)| graph).collect())
}

/// The rules a graph may name, declared once for all the graphs.
fn rules(effects: &[&str], attributes: &[&str], tags: &[&str]) -> String {
    let each = |names: &[&str], value: &dyn Fn(&str) -> String| {
        let held: Vec<String> = names
            .iter()
            .map(|name| ["(", &quoted(name), ", ", &value(name), ")"].concat())
            .collect();
        ["[", &held.join(", "), "]"].concat()
    };
    let effect = |name: &str| {
        [
            "std::rc::Rc::clone(library.find_effect(",
            &quoted(name),
            ")?)",
        ]
        .concat()
    };
    let tag = |name: &str| ["table.find(", &quoted(name), ")?"].concat();
    [
        "    let env = std::rc::Rc::new(crate::abilities::Env::new(\n        &",
        &each(effects, &effect),
        ",\n        &",
        &each(tags, &tag),
        ",\n        &",
        &each(attributes, &|name| crate::dialogue::words::upper(name)),
        ",\n    )?);\n",
    ]
    .concat()
}

/// The type the abilities share and what declares each of them, or nothing
/// when the document has no abilities.
pub(crate) fn abilities(
    symbols: &Symbols,
    effects: &[&str],
    attributes: &[&str],
    tags: &[&str],
    // Left at the row being written, counted from one, when that row is refused.
    at: &mut usize,
) -> Result<Option<(&'static str, String)>, &'static str> {
    let Some((structure, held)) = table(symbols, "Ability", SEVERAL)? else {
        return Ok(None);
    };
    let mut out = String::new();
    let (mut applies, mut runs) = (false, false);
    for (number, row) in (1..).zip(&held.rows) {
        *at = number;
        if row.name.is_empty() {
            return Err("An ability needs a name.");
        }
        let graph = graph_of(structure, row)?;
        let effect = text(structure, &row.value, "Effect", WRONG)?;
        if graph.is_empty() {
            applies = true;
            if effect.is_empty() {
                return Err("An ability needs an Effect, or a Graph that applies its own.");
            }
        } else if !effect.is_empty() || !text(structure, &row.value, "Cue", WRONG)?.is_empty() {
            return Err(
                "An ability with a Graph has no Effect or Cue of its own: the graph applies them.",
            );
        }
        let target = match whole(structure, &row.value, "Target", WRONG)? {
            0 => "false",
            1 => "true",
            _ => {
                return Err(
                    "Target of an ability is 0 (its owner) or 1 (the target of the event).",
                );
            }
        };
        let mut cues = Vec::new();
        let named = text(structure, &row.value, "Cue", WRONG)?;
        for cue in named
            .split(',')
            .map(str::trim)
            .filter(|cue| !cue.is_empty())
        {
            cues.push(["table.find(", &quoted(cue), ")?"].concat());
        }
        let cues = ["vec![", &cues.join(", "), "]"].concat();
        let factory = if graph.is_empty() {
            [
                "        let applied = std::rc::Rc::clone(library.find_effect(",
                &quoted(effect),
                ")?);\n        let cues = ",
                &cues,
                ";\n        let factory = std::rc::Rc::new(move || {\n            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)\n        });\n",
            ]
            .concat()
        } else {
            if !runs {
                out.push_str(&rules(effects, attributes, tags));
                runs = true;
            }
            [
                "        let factory = crate::classes::ability_graph(",
                &quoted(graph),
                ", std::rc::Rc::clone(&env))?;\n",
            ]
            .concat()
        };
        out.push_str(&[
            "    {\n",
            &factory,
            "        let mut made = gas_core::world::AbilityDefinition::new(factory);\n        made.name = ",
            &quoted(&row.name),
            ".to_owned();\n        made.requires_event_target = ",
            target,
            ";\n",
        ]
        .concat());
        let aimed = target == "true";
        out.push_str(&starts::starts(structure, row, !graph.is_empty(), aimed)?);
        let tagged = if has(structure, "Tags") {
            text(structure, &row.value, "Tags", WRONG)?
        } else {
            ""
        };
        let mut listed = Vec::new();
        for tag in tagged
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
        {
            listed.push(["table.find(", &quoted(tag), ")?"].concat());
        }
        if !listed.is_empty() {
            let listed = listed.join(", ");
            out.push_str(&["        made.ability_tags = vec![", &listed, "];\n"].concat());
        }
        let cost = text(structure, &row.value, "Cost", WRONG)?;
        if !cost.is_empty() {
            let amount = float(structure, &row.value, "CostAmount", WRONG)?;
            out.push_str(&[
                "        made.costs = vec![gas_core::world::Cost {\n            mode: gas_core::world::CostMode::Absolute,\n            target: ",
                &crate::dialogue::words::upper(cost),
                ",\n            reference: None,\n            amount: gas_core::magnitudes::Scalable::flat(",
                &decimal(amount),
                "),\n        }];\n",
            ]
            .concat());
        }
        let cooldown = float(structure, &row.value, "Cooldown", WRONG)?;
        if cooldown < 0.0 {
            return Err("The cooldown of an ability is zero or a number of seconds.");
        }
        let turns = if has(structure, "CooldownTurns") {
            whole(structure, &row.value, "CooldownTurns", WRONG)?
        } else {
            0
        };
        let turns = u32::try_from(turns).map_err(
            |_| "The cooldown of an ability in turns is zero or a whole number of turns.",
        )?;
        if cooldown > 0.0 && turns > 0 {
            return Err(
                "An ability cools down in seconds (Cooldown) or in turns (CooldownTurns), not both.",
            );
        }
        let lasts = if turns > 0 {
            Some(["TurnBased);\n        cooldown.turns = ", &turns.to_string()].concat())
        } else {
            (cooldown > 0.0).then(|| {
                [
                    "Duration);\n        cooldown.duration = ",
                    &decimal(cooldown),
                ]
                .concat()
            })
        };
        if let Some(lasts) = lasts {
            let tag = text(structure, &row.value, "CooldownTag", WRONG)?;
            if tag.is_empty() {
                return Err(lacks("Ability", "CooldownTag"));
            }
            out.push_str(&[
                "        let mut cooldown = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::",
                &lasts,
                ";\n        cooldown.components = vec![gas_core::effects::Component::TargetTags(vec![table.find(",
                &quoted(tag),
                ")?])];\n        made.cooldown_effect = Some(std::rc::Rc::new(cooldown));\n",
            ]
            .concat());
        }
        out.push_str(
            &[
                "        library.ability(",
                &quoted(&row.name),
                ", made).ok()?;\n    }\n",
            ]
            .concat(),
        );
    }
    Ok(if out.is_empty() {
        None
    } else {
        Some((if applies { APPLIES } else { "" }, out))
    })
}
