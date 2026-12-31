//! The form of what the chosen tool takes, each parameter with its name and type.

use super::say;
use crate::dropdown::pick_list;
use crate::studio::Message;
use crate::studio::resource_tools::{Form, Msg};
use crate::theme;
use compiler::{ParamKind, ToolParam};
use iced::widget::{checkbox, column, scrollable, text, text_input};
use iced::{Element, Fill};
use visual::catalog::Catalog;

/// The height the form takes before it scrolls.
const SHOWN: u32 = 150;

fn type_name(kind: &ParamKind) -> &str {
    match kind {
        ParamKind::Bool => "true or false",
        ParamKind::Int => "whole number",
        ParamKind::Float => "number",
        ParamKind::Text => "text",
        ParamKind::Asset { class, .. } => class,
    }
}

fn field<'a>(
    form: &Form,
    (at, param): (usize, &'a ToolParam),
    catalog: Option<&Catalog>,
) -> Element<'a, Message> {
    let written = form.values.get(at).map_or("", String::as_str);
    let label = [&param.name, " · ", type_name(&param.kind)].concat();
    let label = text(label).size(11).color(theme::colors().muted);
    let take = move |value: String| say(Msg::Argument(at, value));
    let control = match &param.kind {
        ParamKind::Bool => {
            let now = written == "true";
            let change = move |on: bool| take(on.to_string());
            let shown = checkbox(now)
                .label(param.name.as_str())
                .size(14)
                .text_size(11)
                .on_toggle(change);
            crate::access::check(&param.name, now, Some(change(!now)), shown)
        }
        ParamKind::Asset { class, .. } => {
            let offered = form.candidates(class, catalog);
            let chosen = offered.iter().find(|path| *path == written).cloned();
            let list = pick_list(offered.clone(), chosen.clone(), take)
                .placeholder("Choose a file of the project")
                .text_size(12)
                .width(Fill);
            crate::access::choice(&param.name, offered, chosen, take, list)
        }
        ParamKind::Int | ParamKind::Float | ParamKind::Text => {
            let input = text_input(&param.name, written)
                .on_input(take)
                .padding([4, 8])
                .size(12);
            crate::access::field(&param.name, input)
        }
    };
    column![label, control].spacing(2).into()
}

/// Nothing for a tool that takes nothing.
pub(super) fn arguments<'a>(
    form: &'a Form,
    catalog: Option<&Catalog>,
) -> Option<Element<'a, Message>> {
    let tool = form.chosen_tool().filter(|tool| !tool.params.is_empty())?;
    let mut list = column![].spacing(6);
    for held in tool.params.iter().enumerate() {
        list = list.push(field(form, held, catalog));
    }
    let height =
        SHOWN.min(u32::try_from(tool.params.len()).map_or(SHOWN, |count| count.saturating_mul(44)));
    Some(scrollable(list).height(height).width(Fill).into())
}
