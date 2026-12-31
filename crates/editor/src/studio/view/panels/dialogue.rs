//! The panel of a dialogue: its beats in the order they were made, each with
//! the fields it says and where it leads.

use crate::dropdown::pick_list;
use crate::studio::contents::{BEATS_ID, Msg, TalkMsg, event_choices, lost_row};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use std::fmt;
use visual::semantic::{Answer, Beat, Field, Gate, MAX_CHECKS, Part, RowIndex, RowKind, RowRef};

/// A dialogue offered to a call, or a row to an action, shown by its name.
#[derive(Clone, PartialEq)]
struct Named {
    id: u32,
    name: String,
}

impl fmt::Display for Named {
    fn fmt(&self, shown: &mut fmt::Formatter<'_>) -> fmt::Result {
        shown.write_str(&self.name)
    }
}

const WIDE: u32 = 260;
const NARROW: u32 = 120;
/// The one width of the buttons that take something of a card away.
const REMOVE: u32 = 120;
const CONDITION: u32 = 160;

fn wrapped<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    row(items).spacing(8).wrap().into()
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

const fn say(message: TalkMsg) -> Message {
    Message::Content(Msg::Talk(message))
}

const fn kind(beat: &Beat) -> &'static str {
    match beat {
        Beat::Say { .. } => "Line",
        Beat::Offer { .. } => "Answers",
        Beat::Ask { .. } => "Typed answer",
        Beat::Wait { .. } => "Wait",
        Beat::Call { .. } => "Call",
        Beat::Event { .. } => "Wait for event",
        Beat::Do { .. } => "Action",
        Beat::Branch { .. } => "Branch",
        Beat::Random { .. } => "Random",
    }
}

impl Studio {
    pub(in crate::studio) fn dialogue_view(&self) -> Element<'_, Message> {
        let Some(held) = self.content().and_then(|held| held.dialogue()) else {
            let hint = text("Choose a dialogue to see its beats.").size(12);
            return container(hint).padding(14).into();
        };
        // The rows of the whole project, read once for every beat.
        let rows = self.project_rows();
        let commands = uniform([
            action("+  Line", Some(say(TalkMsg::Add("say")))),
            action("+  Answers", Some(say(TalkMsg::Add("offer")))),
            action("+  Typed answer", Some(say(TalkMsg::Add("ask")))),
            action("+  Wait", Some(say(TalkMsg::Add("wait")))),
            action("+  Call", Some(say(TalkMsg::Add("call")))),
            action("+  Event", Some(say(TalkMsg::Add("event")))),
            action("+  Action", Some(say(TalkMsg::Add("do")))),
            action("+  Branch", Some(say(TalkMsg::Add("branch")))),
            action("+  Random", Some(say(TalkMsg::Add("random")))),
        ]);
        let toolbar = column![commands, muted("Beat 0 begins the conversation. A line takes {0} (what slot 0 holds, typed or a number), {#0} (a number kept for good), {pause 0.5}, {speed 30}, {effect 2}, {glossary 5}. {key name} names a line for its translation; a data table of the structure Translation (Key, es, fr, ...) holds the translations.")]
            .spacing(4)
            .padding([4, 10]);
        let mut beats = column![].spacing(6).padding([4, 10]);
        for (at, beat) in held.beats.iter().enumerate() {
            beats = beats.push(self.beat_card(&rows, at, beat));
        }
        if held.beats.is_empty() {
            beats = beats.push(muted("No beats yet. Add a line to begin."));
        }
        let beats = scrollable(beats).id(BEATS_ID).height(Fill).width(Fill);
        column![toolbar, self.refusal_line(), beats].into()
    }

    fn beat_card<'a>(&'a self, rows: &RowIndex, at: usize, beat: &Beat) -> Element<'a, Message> {
        let mut card = column![
            row![
                text([&at.to_string(), "  ", kind(beat)].concat()).size(12),
                space::horizontal(),
                action("Delete", Some(say(TalkMsg::Remove(at)))).width(REMOVE),
            ]
            .align_y(iced::alignment::Vertical::Center)
        ]
        .spacing(4);
        let mut line: Vec<Element<'a, Message>> = Vec::new();
        let mut group = None;
        // The condition whose fields are being laid out.
        let mut asked = None;
        for field in beat.fields() {
            let condition = field.part.condition();
            if asked != condition
                && let Some(done) = asked
            {
                line.push(condition_actions(at, beat, done));
            }
            asked = condition;
            // The fields of each answer, or way, stand under a heading of their own.
            let headed = match field.part {
                Part::Answer(on, _) => Some((on, "Answer ", "Delete answer")),
                Part::Weight(on) => Some((on, "Way ", "Delete way")),
                _ => None,
            };
            if let Some((on, named, delete)) = headed
                && group != Some(on)
            {
                card = card.push(wrapped(std::mem::take(&mut line)));
                let remove = action(
                    delete,
                    Some(say(TalkMsg::RemoveAnswer(at, usize::from(on)))),
                )
                .width(REMOVE);
                let heading = [named, &(u16::from(on) + 1).to_string()].concat();
                let head = row![muted(heading), space::horizontal(), remove]
                    .align_y(iced::alignment::Vertical::Center);
                card = card.push(head);
                group = Some(on);
            }
            let row = beat.row_of(field.part);
            let row = row.and_then(|row| self.row_picker(rows, at, &field, row));
            line.push(match row {
                Some(row) => row,
                None => self.field(at, &field),
            });
        }
        card = card.push(wrapped(line));
        let more = match beat {
            Beat::Offer { .. } => Some("+  Answer"),
            Beat::Random { .. } => Some("+  Way"),
            _ => None,
        };
        if let Some(more) = more {
            card = card.push(action(more, Some(say(TalkMsg::AddAnswer(at)))));
        }
        let shown = self.contents.talk.shown == Some(at);
        container(card)
            .padding(8)
            .width(Fill)
            .style(move |_| {
                let mut style = theme::surface(theme::colors().panel);
                if shown {
                    style.border.color = theme::colors().accent;
                    style.border.width = 1.0;
                }
                style
            })
            .into()
    }

    fn field<'a>(&'a self, at: usize, field: &Field) -> Element<'a, Message> {
        let part = field.part;
        let label = text(field.label).size(11).color(theme::colors().muted);
        if part == Part::Target {
            return column![label, self.target(at, field)].spacing(2).into();
        }
        let input: Element<'a, Message> = if field.choices.is_empty() {
            let shown = self.contents.talk.text(at, part, &field.value);
            let width = if wide(part) { WIDE } else { NARROW };
            let input = text_input(field.label, &shown)
                .on_input(move |text| say(TalkMsg::Type(at, part, text)))
                .on_submit(say(TalkMsg::Commit(at, part)))
                .padding([4, 8])
                .size(12)
                .width(width);
            crate::access::field(field.label, input)
        } else {
            let now = field
                .choices
                .iter()
                .copied()
                .find(|word| **word == *field.value);
            let pick = move |word: &'static str| say(TalkMsg::Pick(at, part, word));
            let picker = pick_list(field.choices, now, pick)
                .text_size(11)
                .width(NARROW);
            crate::access::choice(field.label, field.choices.to_vec(), now, pick, picker)
        };
        column![label, input].spacing(2).into()
    }
}

impl Studio {
    /// The dialogues of the document, to choose the one a call runs by name.
    fn target<'a>(&'a self, at: usize, field: &Field) -> Element<'a, Message> {
        let symbols = self
            .workspace
            .document()
            .map(|held| held.authoring().symbols());
        let contents = symbols.iter().flat_map(|held| held.contents.iter());
        let offered: Vec<Named> = contents
            .filter(|held| held.dialogue().is_some())
            .map(|held| Named {
                id: held.id.number(),
                name: held.name.to_string(),
            })
            .collect();
        let now = offered
            .iter()
            .find(|held| held.id.to_string() == field.value)
            .cloned();
        let pick = move |held: Named| say(TalkMsg::Call(at, held.id));
        let picker = pick_list(offered.clone(), now.clone(), pick)
            .placeholder("Choose a dialogue")
            .text_size(11)
            .width(WIDE);
        crate::access::choice(field.label, offered, now, pick, picker)
    }

    /// The rows of the project's table, to choose the one an action or a condition stands
    /// for by name. None without the table, where the number is the game's own.
    fn row_picker<'a>(
        &'a self,
        rows: &RowIndex,
        at: usize,
        field: &Field,
        (kind, held): (RowKind, &RowRef),
    ) -> Option<Element<'a, Message>> {
        let names: Vec<&str> = rows.rows(kind).map(|(_, name)| name).collect();
        if names.is_empty() && held.number().is_some() {
            return None;
        }
        // The number the list knows the held row by; a number that the table has a row
        // for is none, since the row is to be named.
        let number = match held {
            RowRef::Named(name) => rows.number(kind, name),
            RowRef::Number(number) => rows.name(kind, *number).is_none().then_some(*number),
        };
        let (offered, now) = if kind == RowKind::Event {
            let accepted = self.event_symbols().and_then(compiler::accepted_events);
            // Zero where there is no number; the answer is then left aside.
            let held_number = number.iter().sum();
            let (offered, now) = event_choices(&names, accepted.as_deref(), held_number);
            (offered, number.and(now))
        } else {
            let offered: Vec<(u32, String)> = rows
                .rows(kind)
                .map(|(number, name)| (number, String::from(name)))
                .collect();
            let found = number.and_then(|held| offered.iter().find(|(row, _)| *row == held));
            let now = found.cloned();
            (offered, now)
        };
        // The list knows its entries by number; what it lost has none of its own.
        let now = match now {
            Some(now) => now,
            None => (number.iter().sum(), lost_row(rows, kind, held)),
        };
        let named = |(id, name)| Named { id, name };
        let offered: Vec<Named> = offered.into_iter().map(named).collect();
        let now = Some(named(now));
        let part = field.part;
        let pick = move |held: Named| say(TalkMsg::Row(at, part, held.name));
        let picker = pick_list(offered.clone(), now.clone(), pick)
            .placeholder("Choose a row")
            .text_size(11)
            .width(WIDE);
        let label = kind.table();
        let chosen = crate::access::choice(label, offered, now, pick, picker);
        Some(column![muted(label), chosen].spacing(2).into())
    }
}

/// What stands after the fields of one condition: taking it away, and after the last
/// one of its list, adding another.
fn condition_actions<'a>(at: usize, beat: &Beat, (gate, row): (Gate, u8)) -> Element<'a, Message> {
    let count = beat.conditions(gate).len();
    let mut buttons = iced::widget::row![].spacing(4);
    if count > 1 {
        let remove = say(TalkMsg::RemoveCondition(at, gate, row));
        buttons = buttons.push(action("Remove condition", Some(remove)).width(CONDITION));
    }
    if usize::from(row) + 1 == count && count < MAX_CHECKS {
        let more = match gate {
            Gate::Branch => "+  Condition",
            Gate::Shown(_) => "+  Shown condition",
            Gate::Usable(_) => "+  Usable condition",
        };
        let add = say(TalkMsg::AddCondition(at, gate));
        buttons = buttons.push(action(more, Some(add)).width(CONDITION));
    }
    column![muted(" "), buttons].spacing(2).into()
}

const fn wide(part: Part) -> bool {
    matches!(
        part,
        Part::Text | Part::Answer(_, Answer::Text | Answer::Disabled)
    )
}
