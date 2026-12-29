//! The beats of a dialogue. Each change is one refactor of the whole dialogue,
//! so each is one step of history.

use crate::studio::{DockTab, Message, Studio};
use iced::Task;
use iced::widget::{operation, scrollable::RelativeOffset};
use visual::semantic::{Act, Gate, Held, Part};

#[derive(Clone, Debug)]
pub enum Msg {
    /// A beat of this kind at the end: `say`, `offer`, `ask`, `do` or `branch`.
    Add(&'static str),
    Remove(usize),
    Type(usize, Part, String),
    Commit(usize, Part),
    /// A choice made from a list takes effect at once.
    Pick(usize, Part, &'static str),
    /// The dialogue a call runs, by the number of its identity.
    Call(usize, u32),
    /// The row an action or a condition stands for, chosen by its name.
    Row(usize, Part, String),
    AddAnswer(usize),
    RemoveAnswer(usize, usize),
    /// One more condition of a branch or of an answer.
    AddCondition(usize, Gate),
    /// The condition at this place of a list, taken away.
    RemoveCondition(usize, Gate, u8),
}

/// The scroll of the beats.
pub const BEATS_ID: &str = "dialogue-beats";

#[derive(Default)]
pub struct State {
    pub typed: Option<(usize, Part, String)>,
    /// The beat a line of output led to.
    pub shown: Option<usize>,
}

impl State {
    /// What the field shows: what is typed in it, or else `held`.
    pub fn text(&self, beat: usize, part: Part, held: &str) -> String {
        match &self.typed {
            Some((at, typed, text)) if *at == beat && *typed == part => text.clone(),
            _ => String::from(held),
        }
    }
}

const NO_BEAT: &str = "That beat is gone";

/// An event as the number an action keeps and what it is called.
pub type EventChoice = (u32, String);

/// The events an action may choose among those `names` lists by row, and the one it holds.
/// `accepted` says which rows a build takes; without it any number is a key. A held number
/// the build would refuse is still said, as refused.
pub fn event_choices(
    names: &[&str],
    accepted: Option<&[bool]>,
    held: u32,
) -> (Vec<EventChoice>, Option<EventChoice>) {
    let takes = |row: usize| accepted.is_none_or(|rows| rows.get(row) == Some(&true));
    let offered: Vec<EventChoice> = (Act::FIRST_EVENT..)
        .zip(names)
        .enumerate()
        .filter(|(row, _)| takes(*row))
        .map(|(_, (number, name))| (number, String::from(*name)))
        .collect();
    // A stored event the list does not offer is still shown, as what it is.
    let lost = || {
        let row = held.checked_sub(Act::FIRST_EVENT);
        let named = row.and_then(|row| names.get(usize::try_from(row).ok()?));
        let said = match (accepted, named) {
            (None, _) => held.to_string(),
            (Some(_), Some(name)) => [name, " (refused: its row has a tag)"].concat(),
            (Some(_), None) => [&held.to_string(), " (refused: no such event)"].concat(),
        };
        (held, said)
    };
    let now = offered.iter().find(|(number, _)| *number == held);
    let now = match now {
        Some(found) => found.clone(),
        None => lost(),
    };
    (offered, Some(now))
}

impl Studio {
    /// Show the beat at `at` of the dialogue that is selected, when it is still there.
    pub(in crate::studio) fn show_beat(&mut self, at: u32) -> Task<Message> {
        let held = self.content().and_then(|held| held.dialogue());
        let beats = held.map_or(0, |held| held.beats.len());
        let at = usize::try_from(at).ok().filter(|at| *at < beats);
        self.contents.talk.shown = at;
        let Some(at) = at else {
            self.status = NO_BEAT;
            return Task::none();
        };
        self.dock = DockTab::Dialogue;
        self.diagnostics = true;
        let y = at as f32 / beats.saturating_sub(1).max(1) as f32;
        operation::snap_to(BEATS_ID, RelativeOffset { x: 0.0, y })
    }

    fn alter_beat(
        &mut self,
        status: &'static str,
        at: usize,
        change: impl FnOnce(&mut visual::semantic::Beat) -> Result<(), &'static str>,
    ) -> bool {
        self.alter(status, |held| match held {
            Held::Dialogue(held) => change(held.beats.get_mut(at).ok_or(NO_BEAT)?),
            Held::Table(_)
            | Held::Timeline(_)
            | Held::StateTree(_)
            | Held::Query(_)
            | Held::Widget(_)
            | Held::Animation(_) => Ok(()),
        })
    }

    pub(super) fn talk_message(&mut self, message: Msg) {
        match message {
            Msg::Add(kind) => {
                let added = self.alter("Beat added", |held| match held {
                    Held::Dialogue(held) => held
                        .add(kind)
                        .map(|_| ())
                        .ok_or("A dialogue holds at most 512 beats"),
                    Held::Table(_)
                    | Held::Timeline(_)
                    | Held::StateTree(_)
                    | Held::Query(_)
                    | Held::Widget(_)
                    | Held::Animation(_) => Ok(()),
                });
                if added {
                    self.contents.talk.typed = None;
                }
            }
            Msg::Remove(at) => {
                let removed = self.alter("Beat deleted · Ctrl+Z restores it", |held| {
                    if let Held::Dialogue(held) = held {
                        held.remove(at);
                    }
                    Ok(())
                });
                if removed {
                    self.contents.talk.typed = None;
                    self.contents.talk.shown = None;
                }
            }
            Msg::Type(at, part, text) => self.contents.talk.typed = Some((at, part, text)),
            Msg::Commit(at, part) => {
                let typed = self.contents.talk.typed.take();
                let Some((_, _, text)) = typed.filter(|(on, held, _)| *on == at && *held == part)
                else {
                    return;
                };
                if !self.alter_beat("Beat changed", at, |beat| beat.set(part, &text)) {
                    // What was refused stays typed, beside the reason.
                    self.contents.talk.typed = Some((at, part, text));
                }
            }
            Msg::Pick(at, part, word) => {
                self.alter_beat("Beat changed", at, |beat| beat.set(part, word));
            }
            Msg::Call(at, id) => {
                self.alter_beat("Beat changed", at, |beat| {
                    beat.set(Part::Target, &id.to_string())
                });
            }
            Msg::Row(at, part, name) => {
                self.contents.talk.typed = None;
                self.alter_beat("Beat changed", at, |beat| beat.pick_row(part, &name));
            }
            Msg::AddAnswer(at) => {
                self.alter_beat("Answer added", at, |beat| {
                    if beat.add_answer() {
                        Ok(())
                    } else {
                        Err("An offer holds at most sixteen answers")
                    }
                });
            }
            Msg::RemoveAnswer(at, answer) => {
                self.alter_beat("Answer deleted · Ctrl+Z restores it", at, |beat| {
                    if beat.remove_answer(answer) {
                        Ok(())
                    } else {
                        Err("An offer keeps at least one answer")
                    }
                });
            }
            Msg::AddCondition(at, gate) => {
                self.contents.talk.typed = None;
                self.alter_beat("Condition added", at, |beat| {
                    if beat.add_condition(gate) {
                        Ok(())
                    } else {
                        Err("An answer or a branch asks at most eight conditions")
                    }
                });
            }
            Msg::RemoveCondition(at, gate, row) => {
                // What was typed belongs to a place that another condition now has.
                self.contents.talk.typed = None;
                self.alter_beat("Condition deleted · Ctrl+Z restores it", at, |beat| {
                    if beat.remove_condition(gate, usize::from(row)) {
                        Ok(())
                    } else {
                        Err("A list keeps at least one condition")
                    }
                });
            }
        }
    }
}
