//! Dialogues written as the state machines of the dialogue core: what is said
//! lives in `static` tables, and the `match` holds only the transitions.
//!
//! Beat `i` of a dialogue is state `2 * i` when it runs and `2 * i + 1` when it
//! waits for the player; the state after the last beat is where it has ended.

use crate::fnv::Fnv;
use std::collections::BTreeSet;

mod offer;
pub(crate) mod words;
use visual::graph::SymbolId;
use visual::semantic::{Act, Beat, Dialogue, MAX_QUEUED_ACTIONS, Symbols};
use words::{action, camel, hex, segments, state, upper};

/// The first line of what is written, by which the compiler knows a file as its own.
pub const WRITTEN: &str =
    "// The content of the document, as written by the compiler. Do not edit.";

/// Why a call is refused when it names no dialogue of the document.
/// Why an event is refused when it is not one the game names by its row.
const UNKNOWN_EVENT: &str =
    "A dialogue happens an event that is not an event of the document without a tag";

const UNKNOWN_CALL: &str = "A dialogue calls one that is not in the document";

/// The source of every dialogue the symbols hold, or `None` when it holds none.
pub(crate) fn dialogues(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let found: Vec<_> = symbols
        .contents
        .iter()
        .filter_map(|held| Some((held.id, &*held.name, held.dialogue()?)))
        .collect();
    if found.is_empty() {
        return Ok(None);
    }
    let ids: Vec<SymbolId> = found.iter().map(|(id, ..)| *id).collect();
    let mut file = File {
        ids,
        events: crate::host::local_rows(symbols),
        ..File::default()
    };
    for (index, (_, name, held)) in found.iter().enumerate() {
        file.dialogue(index, name, held)?;
    }
    Ok(Some(file.finish(&found)))
}

#[derive(Default)]
struct File {
    /// The identity of each dialogue, in the order they are numbered.
    ids: Vec<SymbolId>,
    body: String,
    uses: BTreeSet<&'static str>,
    shown: bool,
    /// Which event rows the game names by row, when the document installs a game.
    events: Option<Vec<bool>>,
}

fn put(out: &mut String, parts: &[&str]) {
    parts.iter().for_each(|part| out.push_str(part));
}

impl File {
    /// The action as the game runs it: a quest event of a game that is installed names a row
    /// of its table, written as 100 and the row, and is the key the journal hears.
    fn said(&mut self, act: Act) -> Result<String, &'static str> {
        let (Act::QuestEvent(raw), Some(local)) = (act, self.events.as_ref()) else {
            return Ok(action(act));
        };
        let row = usize::try_from(raw)
            .ok()
            .and_then(|raw| raw.checked_sub(100))
            .filter(|row| local.get(*row) == Some(&true))
            .ok_or(UNKNOWN_EVENT)?;
        self.uses.extend(["DialogueError", "Action"]);
        Ok([
            "Action::QuestEvent(match LOCAL_EVENT_",
            &row.to_string(),
            " {\n                        Some(key) => key.0,\n                        None => return Step::Failed(DialogueError::UnmappedEvent),\n                    })",
        ]
        .concat())
    }

    fn table(&mut self, name: &str, text: &str) {
        let parts = segments(text);
        let size = parts.len().to_string();
        put(
            &mut self.body,
            &["static ", name, ": [Segment; ", &size, "] = ["],
        );
        self.body.push_str(&parts.join(", "));
        self.body.push_str("];\n");
        self.uses.insert("Segment");
        if parts.iter().any(|part| part.contains("VarId")) {
            self.uses.insert("VarId");
        }
    }

    fn dialogue(&mut self, index: usize, name: &str, held: &Dialogue) -> Result<(), &'static str> {
        let beats = held.beats.len();
        let (id, tag) = (upper(name), ["T", &index.to_string()].concat());
        put(
            &mut self.body,
            &[
                "\npub const ",
                &id,
                ": DialogueId = DialogueId(",
                &index.to_string(),
                ");\n",
            ],
        );
        put(
            &mut self.body,
            &[
                "pub const ",
                &id,
                "_STATES: usize = ",
                &(2 * beats + 1).to_string(),
                ";\n\n",
            ],
        );
        let (mut arms, mut restores) = (String::new(), String::new());
        let loops = held
            .beats
            .iter()
            .any(|beat| !matches!(beat, Beat::Say { .. }));
        // Whether some arm hands control back to the loop instead of returning.
        let falls = held
            .beats
            .iter()
            .any(|beat| !matches!(beat, Beat::Say { .. } | Beat::Call { .. }));
        let listens = held.beats.iter().any(|beat| {
            matches!(
                beat,
                Beat::Ask { .. } | Beat::Wait { .. } | Beat::Event { .. } | Beat::Offer { .. }
            )
        });
        for (at, beat) in held.beats.iter().enumerate() {
            let place = [&tag, "_", &at.to_string()].concat();
            let own = 2 * at;
            let mark = own.to_string();
            put(&mut arms, &["                ", &mark, " => "]);
            match beat {
                Beat::Say {
                    speaker,
                    text,
                    then,
                } => {
                    self.table(&place, text);
                    let goto = state(*then, beats);
                    let (lead, tail) = if loops { ("return ", ";") } else { ("", "") };
                    put(
                        &mut arms,
                        &[
                            "{\n                    cx.session.goto(StateId(",
                            &goto,
                            "));\n                    cx.presenting(StateId(",
                            &mark,
                            "));\n                    ",
                            lead,
                            "Step::Prompt(Prompt::Line {\n                        speaker: SpeakerId(",
                            &speaker.to_string(),
                            "),\n                        portrait: 0,\n                        text: &",
                            &place,
                            ",\n                        voice: None,\n                    })",
                            tail,
                            "\n                }\n",
                        ],
                    );
                    put(
                        &mut restores,
                        &[
                            "            (",
                            &mark,
                            ", ",
                            &goto,
                            ") if masks == (0, 0) => Some(Prompt::Line {\n                speaker: SpeakerId(",
                            &speaker.to_string(),
                            "),\n                portrait: 0,\n                text: &",
                            &place,
                            ",\n                voice: None,\n            }),\n",
                        ],
                    );
                    self.uses.extend(["SpeakerId", "Prompt", "StateId", "Step"]);
                }
                Beat::Do {
                    act: Act::Count(number),
                    then,
                } => {
                    let n = number.to_string();
                    put(
                        &mut arms,
                        &[
                            "{\n                    let seen = match cx.memory.declare(",
                            &n,
                            ", Value::Int(0)).and_then(|()| cx.memory.get(",
                            &n,
                            ")) {\n                        Ok(Value::Int(seen)) => seen,\n                        Ok(_) => {\n                            return Step::Failed(DialogueError::Value(ValueError::Type));\n                        }\n                        Err(error) => return Step::Failed(DialogueError::Value(error)),\n                    };\n                    let Some(next) = seen.checked_add(1) else {\n                        return Step::Failed(DialogueError::CounterOverflow);\n                    };\n                    if let Err(error) = cx.memory.set(",
                            &n,
                            ", Value::Int(next)) {\n                        return Step::Failed(DialogueError::Value(error));\n                    }\n                    state = ",
                            &state(*then, beats),
                            ";\n                }\n",
                        ],
                    );
                    self.uses.extend(["Value", "ValueError", "Step"]);
                }
                Beat::Do { act, then } => {
                    let said = self.said(*act)?;
                    put(
                        &mut arms,
                        &[
                            "{\n                    if !cx.act(",
                            &said,
                            ") {\n                        return Step::Failed(DialogueError::ActionLimit);\n                    }\n                    state = ",
                            &state(*then, beats),
                            ";\n                }\n",
                        ],
                    );
                    self.uses.extend(["Action", "Step"]);
                }
                Beat::Call { dialogue, then } => {
                    let back = state(*then, beats);
                    let place =
                        dialogue.and_then(|id| self.ids.iter().position(|held| *held == id));
                    let target = place.ok_or(UNKNOWN_CALL)?;
                    put(
                        &mut arms,
                        &[
                            "{\n                    cx.session.goto(StateId(",
                            &back,
                            "));\n                    return Step::Call {\n                        dialogue: DialogueId(",
                            &target.to_string(),
                            "),\n                        entry: StateId(0),\n                    };\n                }\n",
                        ],
                    );
                    self.uses.extend(["DialogueId", "StateId", "Step"]);
                }
                Beat::Wait { .. } | Beat::Event { .. } => {
                    let (prompt, then) = match beat {
                        Beat::Wait { millis, then } => (
                            ["Wait(", &(f64::from(*millis) / 1000.0).to_string(), "_f32)"].concat(),
                            then,
                        ),
                        Beat::Event { key, then } => {
                            (["WaitEvent(", &key.to_string(), ")"].concat(), then)
                        }
                        _ => continue,
                    };
                    let wait = (own + 1).to_string();
                    put(
                        &mut arms,
                        &[
                            "{\n                    cx.session.goto(StateId(",
                            &wait,
                            "));\n                    cx.presenting(StateId(",
                            &mark,
                            "));\n                    return Step::Prompt(Prompt::",
                            &prompt,
                            ");\n                }\n",
                        ],
                    );
                    put(
                        &mut arms,
                        &[
                            "                ",
                            &wait,
                            " => match &input {\n                    Input::Continue => {\n                        state = ",
                            &state(*then, beats),
                            ";\n                    }\n                    _ => return Step::Failed(DialogueError::UnexpectedInput),\n                },\n",
                        ],
                    );
                    put(
                        &mut restores,
                        &[
                            "            (",
                            &mark,
                            ", ",
                            &wait,
                            ") if masks == (0, 0) => Some(Prompt::",
                            &prompt,
                            "),\n",
                        ],
                    );
                    self.uses.extend(["Prompt", "StateId", "Step", "Input"]);
                }
                Beat::Ask { into, then } => {
                    let (wait, var) = ((own + 1).to_string(), into.to_string());
                    put(
                        &mut arms,
                        &[
                            "{\n                    cx.session.goto(StateId(",
                            &wait,
                            "));\n                    cx.presenting(StateId(",
                            &mark,
                            "));\n                    return Step::Prompt(Prompt::Input(VarId::Session(",
                            &var,
                            ")));\n                }\n",
                        ],
                    );
                    put(
                        &mut arms,
                        &[
                            "                ",
                            &wait,
                            " => match &input {\n                    Input::Text(typed) => {\n                        if let Err(error) = cx.session.set_text(",
                            &var,
                            ", typed) {\n                            return Step::Failed(DialogueError::Value(error));\n                        }\n                        state = ",
                            &state(*then, beats),
                            ";\n                    }\n                    _ => return Step::Failed(DialogueError::UnexpectedInput),\n                },\n",
                        ],
                    );
                    put(
                        &mut restores,
                        &[
                            "            (",
                            &mark,
                            ", ",
                            &wait,
                            ") if masks == (0, 0) => Some(Prompt::Input(VarId::Session(",
                            &var,
                            "))),\n",
                        ],
                    );
                    self.uses
                        .extend(["VarId", "Prompt", "StateId", "Step", "Input"]);
                }
                Beat::Offer { options } => {
                    self.offer(&place, options, own, beats, (&mut arms, &mut restores));
                }
            }
        }
        if falls {
            self.uses.insert("DialogueError");
        }
        self.uses.extend(["Prompt", "StateId"]);
        let mut script = String::new();
        let input = if listens { "input" } else { "_input" };
        put(
            &mut script,
            &[
                "    fn advance(&self, cx: &mut Cx<'_>, ",
                input,
                ": Input) -> Step {\n",
            ],
        );
        let opening = if loops {
            let keyword = if falls { "let mut" } else { "let" };
            [
                "        ",
                keyword,
                " state = cx.session.state().0;\n        loop {\n            match state {\n",
            ]
            .concat()
        } else {
            String::from("        match cx.session.state().0 {\n")
        };
        script.push_str(&opening);
        script.push_str(&arms);
        let (stop, close) = match (loops, falls) {
            (false, _) => ("Step::", "        }\n"),
            (true, false) => ("return Step::", "            }\n        }\n"),
            (true, true) => (
                "return Step::",
                "            }\n            if !cx.next_transition() {\n                return Step::Failed(DialogueError::StepBudget);\n            }\n        }\n",
            ),
        };
        put(
            &mut script,
            &[
                "                ",
                &(2 * beats).to_string(),
                " => ",
                stop,
                "Return,\n                _ => ",
                stop,
                "End,\n",
                close,
                "    }\n",
            ],
        );
        let restore = if restores.is_empty() {
            String::from(
                "    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {\n        None\n    }\n",
            )
        } else {
            [
                "    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {\n        match (at.0, resume.0) {\n",
                &restores,
                "            _ => None,\n        }\n    }\n",
            ]
            .concat()
        };
        let hash = {
            let mut hash = Fnv::new();
            hash.field(script.as_bytes());
            hash.field(restore.as_bytes());
            hash.finish()
        };
        let structure = camel(name);
        put(
            &mut self.body,
            &[
                "struct ",
                &structure,
                ";\n\nimpl Script for ",
                &structure,
                " {\n    fn hash(&self) -> u64 {\n        0x",
                &hex(hash),
                "\n    }\n\n",
            ],
        );
        self.body.push_str(&script);
        put(&mut self.body, &["\n", &restore, "}\n"]);
        self.uses.insert("Script");
        self.uses.insert("Input");
        Ok(())
    }

    fn finish(mut self, found: &[(SymbolId, &str, &Dialogue)]) -> String {
        let mut out = String::from("use dialogue_core::run::Cx;\n");
        self.uses.extend(["DialogueId", "Library"]);
        let names: Vec<_> = self.uses.iter().copied().collect();
        put(
            &mut out,
            &["use dialogue_core::{", &names.join(", "), "};\n"],
        );
        put(
            &mut out,
            &[
                "\nconst _: () = assert!(",
                &MAX_QUEUED_ACTIONS.to_string(),
                " == dialogue_core::run::MAX_ACTIONS);\n",
            ],
        );
        out.push_str(&self.body);
        if self.shown {
            out.push_str("\n/// How an answer shows: hidden if it is not on offer, grayed if it cannot be taken.\nfn shown(offered: bool, usable: bool) -> ChoiceState {\n    match (offered, usable) {\n        (false, _) => ChoiceState::Hidden,\n        (true, false) => ChoiceState::Disabled,\n        (true, true) => ChoiceState::Enabled,\n    }\n}\n");
        }
        out.push_str("\npub struct Dialogues;\n\nimpl Library for Dialogues {\n    fn script(&self, id: DialogueId) -> Option<&dyn Script> {\n        match id {\n");
        for (_, name, _) in found {
            put(
                &mut out,
                &[
                    "            ",
                    &upper(name),
                    " => Some(&",
                    &camel(name),
                    " as &dyn Script),\n",
                ],
            );
        }
        out.push_str("            _ => None,\n        }\n    }\n}\n");
        out
    }
}
