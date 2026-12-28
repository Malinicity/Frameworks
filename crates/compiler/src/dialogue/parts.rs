//! What a file of dialogues says of its actions and how it is closed.

use super::words::{action, camel, upper};
use super::{File, MAX_QUEUED_ACTIONS, UNKNOWN_EVENT, put};
use visual::graph::SymbolId;
use visual::semantic::{Act, Dialogue, Symbols};

impl File {
    /// The action as the game runs it: a quest event of a game that is installed names a row
    /// of its table, counted from `Act::FIRST_EVENT`, and is the key the journal hears.
    pub(super) fn said(&mut self, act: &Act) -> Result<String, &'static str> {
        let (Act::QuestEvent(raw), Some(local)) = (act, self.events.as_ref()) else {
            return Ok(action(act));
        };
        let row = raw
            .number()
            .and_then(|raw| raw.checked_sub(Act::FIRST_EVENT))
            .and_then(|row| usize::try_from(row).ok())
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

    pub(super) fn finish(mut self, found: &[(SymbolId, &str, &Dialogue)]) -> String {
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

/// Which rows of the table of events a build takes as the event of an action, row by row;
/// `None` when the document installs no game and any number is a key.
pub fn accepted_events(symbols: &Symbols) -> Option<Vec<bool>> {
    crate::host::local_rows(symbols)
}
