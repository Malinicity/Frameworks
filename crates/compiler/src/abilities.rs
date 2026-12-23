//! The abilities of a game: each row of the `Ability` table applies an effect
//! to its owner or to the target the activation names, after paying a cost and
//! with a cooldown. What it does is one generated type that implements the
//! trait of the core, not a program a runtime reads.

use crate::emit::quoted;
use crate::rows::{decimal, float, has, table, text, whole};

const WRONG: &str = "A field of an ability has the wrong kind of value.";

const APPLIES: &str = "struct Applies {
    effect: std::rc::Rc<gas_core::effects::EffectDefinition>,
    cues: Vec<gas_core::tags::TagId>,
}

impl gas_core::world::Ability for Applies {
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

fn known(names: &[&str], name: &str, lacks: &'static str) -> Result<(), &'static str> {
    names.contains(&name).then_some(()).ok_or(lacks)
}

/// The type the abilities share and what declares each of them, or nothing
/// when the document has no abilities.
pub(crate) fn abilities(
    symbols: &visual::semantic::Symbols,
    effects: &[&str],
    attributes: &[&str],
    tags: &[&str],
) -> Result<Option<(&'static str, String)>, &'static str> {
    let Some((structure, held)) = table(
        symbols,
        "Ability",
        "A document holds one table of abilities.",
    )?
    else {
        return Ok(None);
    };
    let mut out = String::new();
    for row in &held.rows {
        if row.name.is_empty() {
            return Err("An ability needs a name.");
        }
        let effect = text(structure, &row.value, "Effect", WRONG)?;
        known(
            effects,
            effect,
            "An ability applies an effect that is not in the table of effects.",
        )?;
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
            known(
                tags,
                cue,
                "An ability plays a cue that is not in the table of tags.",
            )?;
            cues.push(["table.find(", &quoted(cue), ")?"].concat());
        }
        let cues = ["vec![", &cues.join(", "), "]"].concat();
        out.push_str(&[
            "    {\n        let applied = std::rc::Rc::clone(library.find_effect(",
            &quoted(effect),
            ")?);\n        let cues = ",
            &cues,
            ";\n        let factory = std::rc::Rc::new(move || {\n            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)\n        });\n        let mut made = gas_core::world::AbilityDefinition::new(factory);\n        made.name = ",
            &quoted(&row.name),
            ".to_owned();\n        made.requires_event_target = ",
            target,
            ";\n",
        ]
        .concat());
        let cost = text(structure, &row.value, "Cost", WRONG)?;
        if !cost.is_empty() {
            known(
                attributes,
                cost,
                "An ability costs an attribute that is not in the table of attributes.",
            )?;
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
            known(
                tags,
                tag,
                "The cooldown of an ability needs a tag that is in the table of tags.",
            )?;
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
        Some((APPLIES, out))
    })
}
