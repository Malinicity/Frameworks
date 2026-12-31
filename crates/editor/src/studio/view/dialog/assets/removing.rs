//! Choosing asset files to delete, then what names them or the confirmation.

use super::super::{LIST_HEIGHT, NARROW, answers, card, closes, message_text, primary, secondary};
use crate::studio::Message;
use crate::studio::assets::removing::{Removing, Step};
use crate::studio::assets::{Form, Msg};
use crate::theme;
use builder::{Removal, Unused};
use iced::widget::{Column, checkbox, column, scrollable, text, text_input};
use iced::{Element, Fill};

/// Most files shown for one search.
const MOST: usize = 200;

fn say(step: Step) -> Message {
    Message::Assets(Msg::Removing(step))
}

fn tick<'a>(name: &'a str, on: bool, step: Step) -> Element<'a, Message> {
    let shown = checkbox(on).label(name).size(14).text_size(12).on_toggle({
        let step = step.clone();
        move |_| say(step.clone())
    });
    crate::access::check(name, on, Some(say(step)), shown)
}

fn note<'a>(line: String) -> Element<'a, Message> {
    text(line).size(11).color(theme::colors().muted).into()
}

/// The first of the paths a search finds, and how many more it finds.
fn matching<'a>(mut paths: Vec<&'a String>, filter: &str) -> (Vec<&'a String>, usize) {
    let wanted = filter.trim().to_lowercase();
    paths.retain(|path| path.to_lowercase().contains(&wanted));
    let left = paths.len().saturating_sub(MOST);
    paths.truncate(MOST);
    (paths, left)
}

/// The files to tick: those nothing names, or all of them.
fn choices<'a>(filter: &str, held: &'a Removing, listed: &'a Unused) -> Column<'a, Message> {
    let paths: Vec<&String> = if held.every {
        listed.files.iter().collect()
    } else {
        listed.assets.iter().map(|asset| &asset.path).collect()
    };
    let (shown, left) = matching(paths, filter);
    let mut list = column![].spacing(4);
    if shown.is_empty() {
        let none = if held.every {
            "The project has no such file."
        } else {
            "Every such file is named by another."
        };
        list = list.push(message_text(none));
    }
    for path in shown {
        let on = held.chosen.contains(path);
        list = list.push(tick(path, on, Step::Choose(path.clone())));
    }
    if left > 0 {
        let line = [&left.to_string(), " more; narrow the filter to see them."].concat();
        list = list.push(note(line));
    }
    for path in &listed.unread {
        list = list.push(note([path, " cannot be looked into"].concat()));
    }
    list
}

/// What names the chosen files, or everything that goes with them.
fn reviewed(found: &Removal) -> Column<'_, Message> {
    let mut list = column![].spacing(4);
    if found.used.is_empty() {
        list = list.push(message_text(
            "Nothing names these. A copy of each is kept in the folder of the editor.",
        ));
        for file in &found.files {
            list = list.push(note(file.path.clone()));
        }
        return list;
    }
    list = list.push(message_text("These stay while other files name them:"));
    for used in &found.used {
        list = list.push(text(used.path.as_str()).size(12));
        for by in &used.by {
            let unread = if by.read {
                ""
            } else {
                " (cannot be looked into)"
            };
            list = list.push(note(["    ", &by.path, unread].concat()));
        }
    }
    list
}

pub(super) fn removing<'a>(form: &'a Form, held: &'a Removing) -> Element<'a, Message> {
    let mut body = column![].spacing(8);
    let mut delete = None;
    let list = match (&held.review, &held.listed) {
        (Some(Ok(found)), _) => {
            if found.used.is_empty() {
                let press = (!held.waiting).then(|| say(Step::Delete));
                delete = Some(primary("Delete", press));
            }
            reviewed(found)
        }
        (Some(Err(why)), _) => column![text(why.as_str()).size(12).color(theme::colors().red)],
        (None, None) => column![message_text("Reading the project…")],
        (None, Some(Err(why))) => column![message_text(why)],
        (None, Some(Ok(listed))) => {
            let filter = text_input("Filter by name", &form.filter)
                .size(13)
                .padding(8)
                .on_input(|text| Message::Assets(Msg::Filter(text)));
            body = body.push(crate::access::field("Filter", filter)).push(tick(
                "Show every asset file",
                held.every,
                Step::Every(!held.every),
            ));
            let press = (!held.chosen.is_empty() && !held.waiting).then(|| say(Step::Review));
            delete = Some(primary("Delete…", press));
            choices(&form.filter, held, listed)
        }
    };
    body = body.push(scrollable(list).height(LIST_HEIGHT).width(Fill));
    let mut bar = answers([]);
    bar.answers.extend(delete);
    bar.answers.push(secondary("Back", Some(say(Step::Back))));
    bar.answers.push(secondary("Close", closes()));
    card("Delete asset files", closes(), body, bar, NARROW)
}

#[cfg(test)]
mod tests {
    use super::{MOST, matching};

    #[test]
    fn the_files_past_the_most_shown_are_counted() {
        let paths = vec![String::from("res://rock.png"); MOST + 3];
        let (shown, left) = matching(paths.iter().collect(), " ROCK ");
        assert_eq!((shown.len(), left), (MOST, 3));
        let (shown, left) = matching(paths.iter().collect(), "tree");
        assert_eq!((shown.len(), left), (0, 0));
    }
}
