//! Writing the value of an unconnected input: where its node shows it, or in
//! the Inspector.

use super::{GraphTab, Message, Studio, keys};
use crate::access::button;
use crate::theme;
use iced::widget::{
    column, container, opaque, operation, row, scrollable, space, text, text_input,
};
use iced::{Element, Fill, Rectangle, Task};
use visual::graph::{
    Builtin, DataType, Edit, Endpoint, Given, Literal, Node, PinSpec, Revision, ValueType,
};

/// The least room the field takes, however small the graph is drawn.
const WIDTH: f32 = 132.0;
const HEIGHT: f32 = 24.0;
const ROW: f32 = 26.0;
const LIST_LIMIT: f32 = 220.0;

/// An input whose value is asked for, and where it is on the screen if it was
/// asked for on the graph.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub tab: GraphTab,
    pub revision: Revision,
    pub input: Endpoint,
    pub area: Option<Rectangle>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Ask(Asked),
    Type(String),
    Commit,
    /// Write one of the values on offer.
    Choose(usize),
    /// Leave the input to what its declaration or its type says.
    Reset(GraphTab, Revision, Endpoint),
}

/// The value being written.
pub(super) struct Open {
    asked: Asked,
    ty: DataType,
    text: String,
    /// The values there are, when they can be told.
    offered: Vec<Box<str>>,
    error: Option<&'static str>,
}

impl Open {
    /// Whether it lies over the graph.
    pub const fn floats(&self) -> bool {
        self.asked.area.is_some()
    }

    fn view(&self, width: f32) -> Element<'_, Message> {
        let say = Message::Given;
        let field = text_input("Value", &self.text)
            .id(keys::GIVEN_ID)
            .on_input(move |text| say(Msg::Type(text)))
            .on_submit(say(Msg::Commit))
            .padding([3, 5])
            .size(12)
            .width(width);
        let mut content = column![crate::access::field("Value of the input", field)].spacing(2);
        if let Some(error) = self.error {
            let error = text(error).size(11).color(theme::colors().red);
            content = content.push(container(error).padding(5).width(width).style(theme::popup));
        }
        if !self.offered.is_empty() {
            let mut items = column![].spacing(1);
            for (index, name) in self.offered.iter().enumerate() {
                let item = button(text(&**name).size(12))
                    .width(Fill)
                    .padding([4, 7])
                    .style(theme::flat)
                    .on_press(say(Msg::Choose(index)));
                items = items.push(item);
            }
            let rows = self.offered.len() as f32 * ROW;
            let list = scrollable(items).height(rows.min(LIST_LIMIT));
            content = content.push(container(list).padding(3).width(width).style(theme::popup));
        }
        content.into()
    }
}

impl Studio {
    pub(super) fn give(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Ask(asked) => return self.ask_value(asked),
            Msg::Type(text) => {
                if let Some(open) = &mut self.given {
                    open.text = text;
                    open.error = None;
                }
            }
            Msg::Choose(index) => {
                if let Some(open) = &mut self.given
                    && let Some(name) = open.offered.get(index)
                {
                    open.text = String::from(&**name);
                    self.give_text();
                }
            }
            Msg::Commit => self.give_text(),
            Msg::Reset(tab, revision, input) => {
                self.given = None;
                if tab == self.workspace.active {
                    self.commit(revision, Edit::Give(input, None));
                }
            }
        }
        Task::none()
    }

    fn ask_value(&mut self, asked: Asked) -> Task<Message> {
        self.given = None;
        if asked.tab != self.workspace.active || asked.revision != self.session().revision() {
            self.status = visual::graph::GraphError::StaleRevision.message();
            return Task::none();
        }
        let node = self.session().graph().node(asked.input.node);
        let Some((node, authoring)) = node.zip(self.authoring()) else {
            return Task::none();
        };
        let Some(ValueType::Data(ty)) = node.input_type(asked.input.pin) else {
            return Task::none();
        };
        let symbols = authoring.symbols();
        let held = symbols.resting(node, asked.input.pin);
        if ty == DataType::Boolean {
            let value = Literal::Boolean(held != Some(Literal::Boolean(true)));
            self.commit(asked.revision, Edit::Give(asked.input, Some(value)));
            return Task::none();
        }
        let offered = match ty {
            DataType::Enum(of) => {
                let cases = symbols.enumeration(of).map(|held| &held.cases);
                let cases = cases.into_iter().flatten();
                cases.map(|case| case.name.clone()).collect()
            }
            _ if symbols.takes_action(node.kind(), asked.input.pin) => {
                let actions = self.reference.held().map(|held| held.actions.iter());
                let actions = actions.into_iter().flatten();
                actions.map(|name| Box::from(name.as_str())).collect()
            }
            _ => Vec::new(),
        };
        let text = held.map_or(String::new(), |value| symbols.value_text(&value));
        self.given = Some(Open {
            asked,
            ty,
            text,
            offered,
            error: None,
        });
        Task::batch([
            operation::focus(keys::GIVEN_ID),
            operation::select_all(keys::GIVEN_ID),
        ])
    }

    /// Close the field as its author goes elsewhere. Pressing outside of it
    /// writes what it says, as leaving any other field does.
    pub(super) fn leave_value(&mut self, write: bool) {
        if write {
            self.give_text();
        }
        self.given = None;
    }

    /// Whether what was written in the field of a value was refused.
    pub(super) fn value_refused(&self) -> bool {
        self.given.as_ref().is_some_and(|open| open.error.is_some())
    }

    fn give_text(&mut self) {
        let (Some(open), Some(authoring)) = (&self.given, self.authoring()) else {
            return;
        };
        let symbols = authoring.symbols();
        let texts = matches!(
            open.ty,
            DataType::Text | DataType::Builtin(Builtin::StringName)
        );
        // An emptied field leaves the input to its default. A text can be empty.
        let parsed = if open.text.trim().is_empty() && !texts {
            Ok(None)
        } else {
            symbols.parse_value(open.ty, &open.text).map(Some)
        };
        match parsed {
            Ok(value) => {
                let Asked {
                    input, revision, ..
                } = open.asked;
                let node = self.session().graph().node(input.node);
                let same = node.is_some_and(|node| match &value {
                    Some(_) => symbols.resting(node, input.pin) == value,
                    None => node.given(input.pin).is_none(),
                });
                self.given = None;
                if !same {
                    self.commit(revision, Edit::Give(input, value));
                }
            }
            Err(error) => {
                self.status = error.message();
                if let Some(open) = &mut self.given {
                    open.error = Some(error.message());
                }
            }
        }
    }

    /// The field over the graph, where the value was pressed.
    pub(super) fn given_panel(&self, title_height: f32) -> Element<'_, Message> {
        let held = self.given.as_ref();
        let Some((open, area)) = held.and_then(|open| Some((open, open.asked.area?))) else {
            return space::horizontal().height(0).into();
        };
        let top = area.y + (area.height - HEIGHT) / 2.0 - title_height;
        container(opaque(open.view(area.width.max(WIDTH))))
            .padding(iced::Padding {
                left: area.x.max(0.0),
                top: top.max(0.0),
                ..Default::default()
            })
            .into()
    }

    /// What the Inspector shows of the value of an input nothing is connected
    /// to.
    pub(super) fn given_row<'a>(
        &'a self,
        node: &Node,
        spec: &'a PinSpec,
    ) -> Option<Element<'a, Message>> {
        let symbols = self.authoring()?.symbols();
        if !Given::takes(spec) {
            return None;
        }
        let input = Endpoint {
            node: node.id(),
            pin: spec.pin,
        };
        let open = self.given.as_ref();
        if let Some(open) = open.filter(|open| !open.floats() && open.asked.input == input) {
            return Some(row![space::horizontal(), open.view(WIDTH)].into());
        }
        let tab = self.workspace.active;
        let value = symbols.resting(node, spec.pin);
        let shown = value.map_or(String::from("No value"), |held| symbols.value_text(&held));
        let revision = self.session().revision();
        let ask = Message::Given(Msg::Ask(Asked {
            tab,
            revision,
            input,
            area: None,
        }));
        let write = button(text(shown).size(12).wrapping(text::Wrapping::None))
            .width(WIDTH)
            .padding([4, 7])
            .name(spec.label())
            .style(theme::control)
            .on_press(ask);
        let reset = node.given(spec.pin).map(|_| {
            button(text("Reset").size(11))
                .padding([4, 6])
                .style(theme::flat)
                .on_press(Message::Given(Msg::Reset(tab, revision, input)))
        });
        let row = row![space::horizontal(), reset, write].spacing(4);
        Some(row.align_y(iced::alignment::Vertical::Center).into())
    }
}

#[cfg(test)]
mod tests;
