//! The list of breakpoints and the fields of the one being written.

use crate::studio::build::Target;
use crate::studio::run::Msg as Run;
use crate::studio::run::form::{Choice, Form, HitRule, Msg};
use crate::studio::run::points::{Point, Standing};
use crate::studio::view::{action, chip, proceed};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, checkbox, column, container, pick_list, row, scrollable, text};
use iced::{Element, Fill};
use visual::graph::Compare;

const fn asked(message: Msg) -> Message {
    Message::Run(Run::Points(message))
}

fn muted(said: &str) -> Element<'_, Message> {
    text(said).size(12).color(theme::colors().muted).into()
}

/// A box that sends `message` when pressed, reached by the keyboard too.
fn check<'a>(name: &'a str, on: bool, message: Message) -> Element<'a, Message> {
    let toggle = message.clone();
    crate::access::check(
        name,
        on,
        Some(message),
        checkbox(on).size(14).on_toggle(move |_| toggle.clone()),
    )
}

impl Studio {
    pub(super) fn breakpoints_view(&self) -> Element<'_, Message> {
        let points = self.points();
        let some = !points.is_empty();
        let press = |message: Msg| some.then_some(asked(message));
        let controls = row![
            action("Previous", press(Msg::Step(false))),
            action("Next", press(Msg::Step(true))),
            action("Enable all", press(Msg::All(true))),
            action("Disable all", press(Msg::All(false))),
            action("Remove all", press(Msg::RemoveAll)),
        ]
        .spacing(6)
        .wrap()
        .vertical_spacing(6);
        let mut list = column![controls].spacing(8);
        if !some {
            list = list.push(muted(
                "Mark a node with F9, or a state in its tree. Its breakpoint is listed here.",
            ));
        }
        for point in points {
            list = list.push(self.point_row(point));
        }
        let mut panes = row![list.width(Fill)].spacing(16);
        if let Some(form) = &self.run.form {
            panes = panes.push(self.form_view(form).width(Fill));
        }
        scrollable(container(panes).padding(12).width(Fill))
            .height(Fill)
            .into()
    }

    fn point_row<'a>(&self, point: Point) -> Element<'a, Message> {
        let Point {
            target,
            name,
            does,
            standing,
        } = point;
        let on = standing != Standing::Off;
        let toggle = asked(Msg::Switch(target, !on));
        let mut head = row![].spacing(8).align_y(iced::alignment::Vertical::Center);
        head = head.push(check("Breakpoint enabled", on, toggle));
        head = head.push(
            crate::access::button(text(name).size(13))
                .padding([4, 8])
                .width(Fill)
                .style(if self.run.visited == Some(target) {
                    theme::selected
                } else {
                    theme::raised
                })
                .on_press(asked(Msg::Show(target))),
        );
        head = head.push(chip("Edit", Some(asked(Msg::Open(target))), false));
        head = head.push(chip("Remove", Some(asked(Msg::Remove(target))), false));
        let [label, why] = standing.said();
        let color = match standing {
            Standing::Invalid(_) => theme::colors().red,
            Standing::NotBuilt(_) => theme::colors().accent,
            Standing::Off | Standing::Ready | Standing::Unchecked => theme::colors().muted,
        };
        let between = if why.is_empty() { "" } else { " · " };
        let said = [label, between, why, " · ", &does].concat();
        column![head, text(said).size(12).color(color)]
            .spacing(2)
            .into()
    }

    fn form_view<'a>(&'a self, form: &'a Form) -> Column<'a, Message> {
        let choices = self.choices(form.target);
        let title = self.point_title(form.target);
        let title = title.as_deref().map_or("Node", |held| held);
        let mut body = column![text(["Breakpoint of ", title].concat()).size(13)].spacing(8);

        body = body.push(text("Condition").size(12));
        let none = Choice {
            watched: None,
            name: String::from("No condition"),
        };
        let mut options = vec![none];
        options.extend(choices.iter().cloned());
        let current = options
            .iter()
            .find(|held| held.watched == form.value)
            .cloned();
        let take = |choice: Choice| asked(Msg::Value(choice.watched));
        let picker = pick_list(options.clone(), current.clone(), take)
            .text_size(12)
            .width(Fill);
        body = body.push(crate::access::choice(
            "Value of the condition",
            options,
            current,
            take,
            picker,
        ));
        if form.value.is_some() {
            let mut operators = row![].spacing(4);
            for compare in Compare::ALL {
                let choose = asked(Msg::Compare(compare));
                let chosen = compare == form.compare;
                operators = operators.push(chip(compare.sign(), Some(choose), chosen));
            }
            body = body.push(operators);
            body = body.push(field("Compared with", &form.against, Msg::Against));
        }
        body = body.push(muted(match form.target {
            Target::State { .. } => {
                "A condition reads the flags and numbers of the tree, as they are when the state is entered. Places, actors and what is read from the game cannot be used."
            }
            _ => {
                "A condition reads whole numbers, decimals and booleans that the function holds where the node stops. Text, vectors, objects, collections and other types cannot be used."
            }
        }));

        body = body.push(text("Hit count").size(12));
        let mut rules = row![].spacing(4);
        for rule in HitRule::ALL {
            let choose = asked(Msg::Hits(rule));
            rules = rules.push(chip(rule.label(), Some(choose), rule == form.hits));
        }
        body = body.push(rules);
        if form.hits != HitRule::Always {
            body = body.push(field("Hits", &form.count, Msg::Count));
        }

        let logs = asked(Msg::Logs(!form.logs));
        body = body.push(
            row![
                check("Write a message and do not stop", form.logs, logs),
                text("Write a message and do not stop").size(12),
            ]
            .spacing(8),
        );
        if form.logs {
            body = body.push(field("Message", &form.text, Msg::Text));
            for choice in choices {
                let Some(watched) = choice.watched else {
                    continue;
                };
                let shown = form.shown.contains(&watched);
                let toggle = asked(Msg::Shows(watched));
                let control = checkbox(shown).size(14).on_toggle({
                    let toggle = toggle.clone();
                    move |_| toggle.clone()
                });
                let name = choice.name;
                body = body.push(
                    row![
                        crate::access::check("Write this value", shown, Some(toggle), control),
                        text(name).size(12),
                    ]
                    .spacing(8),
                );
            }
        }
        body = body.push(muted(
            "The debugger decides at each hit: the game pauses a moment while it is read, and runs nothing for it.",
        ));
        if let Some(problem) = form.problem {
            body = body.push(text(problem).size(12).color(theme::colors().red));
        }
        body.push(
            row![
                proceed("Apply", Some(asked(Msg::Apply))),
                action("Cancel", Some(asked(Msg::Close))),
            ]
            .spacing(6),
        )
    }
}

fn field<'a>(
    name: &'a str,
    value: &'a str,
    write: impl Fn(String) -> Msg + 'a,
) -> Element<'a, Message> {
    let input = iced::widget::text_input(name, value)
        .on_input(move |held| asked(write(held)))
        .on_submit(asked(Msg::Apply))
        .padding([5, 8])
        .size(12);
    column![text(name).size(12), crate::access::field(name, input)]
        .spacing(2)
        .into()
}
