//! The beats of a dialogue. Each change is one refactor of the whole dialogue,
//! so each is one step of history.

use crate::studio::Studio;
use visual::semantic::{Held, Part};

#[derive(Clone, Debug)]
pub enum Msg {
    /// A beat of this kind at the end: `say`, `offer`, `ask` or `do`.
    Add(&'static str),
    Remove(usize),
    Type(usize, Part, String),
    Commit(usize, Part),
    /// A choice made from a list takes effect at once.
    Pick(usize, Part, &'static str),
    /// The dialogue a call runs, by the number of its identity.
    Call(usize, u32),
    AddAnswer(usize),
    RemoveAnswer(usize, usize),
}

#[derive(Default)]
pub struct State {
    pub typed: Option<(usize, Part, String)>,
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

impl Studio {
    fn alter_beat(
        &mut self,
        status: &'static str,
        at: usize,
        change: impl FnOnce(&mut visual::semantic::Beat) -> Result<(), &'static str>,
    ) -> bool {
        self.alter(status, |held| match held {
            Held::Dialogue(held) => change(held.beats.get_mut(at).ok_or(NO_BEAT)?),
            Held::Table(_) | Held::Timeline(_) => Ok(()),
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
                    Held::Table(_) | Held::Timeline(_) => Ok(()),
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
        }
    }
}
