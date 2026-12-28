//! Writing the value of an unconnected input or of a literal: where its node
//! shows it, or in the Inspector.

use super::{GraphTab, Message, Studio, fields, keys};
use crate::access::button;
use crate::theme;
use iced::widget::{
    column, container, opaque, operation, row, scrollable, space, text, text_input,
};
use iced::{Element, Fill, Length, Rectangle, Task};
use visual::graph::{
    DataType, Edit, Endpoint, Form, Given, Kind, Literal, Node, NodeId, PinSpec, Revision,
    ValueType,
};
use visual::semantic::Symbols;

/// The least room the field takes, however small the graph is drawn.
const WIDTH: f32 = 132.0;
/// The width of the way back to a default, beside a value in the Inspector.
const RESET: f32 = 44.0;
const HEIGHT: f32 = 24.0;
const ROW: f32 = 26.0;
const LIST_LIMIT: f32 = 220.0;

/// What a value is written into.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Slot {
    /// An input nothing is connected to.
    Input(Endpoint),
    /// The value a literal node is.
    Literal(NodeId),
}

impl Slot {
    /// The type of the value of `node`, if it is a literal that can be written.
    pub(crate) fn editable_literal(node: &Node) -> Option<DataType> {
        match node.kind() {
            Kind::Literal(ty) if Given::admits(ValueType::Data(ty)) => Some(ty),
            _ => None,
        }
    }

    const fn node(self) -> NodeId {
        match self {
            Self::Input(input) => input.node,
            Self::Literal(node) => node,
        }
    }
}

/// A value that is asked for, and where it is on the screen if it was
/// asked for on the graph.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub tab: GraphTab,
    pub revision: Revision,
    pub slot: Slot,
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

    fn view(&self, width: Length) -> Element<'_, Message> {
        let say = Message::Given;
        let field = text_input("Value", &self.text)
            .id(keys::GIVEN_ID)
            .on_input(move |text| say(Msg::Type(text)))
            .on_submit(say(Msg::Commit))
            .padding([3, 5])
            .size(12)
            .width(width);
        let mut content = column![crate::access::field("Value", field)].spacing(2);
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
                    .style(theme::menu_row)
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
        let node = self.session().graph().node(asked.slot.node());
        let Some((node, authoring)) = node.zip(self.authoring()) else {
            return Task::none();
        };
        let symbols = authoring.symbols();
        let Some((ty, held)) = value_of(symbols, node, asked.slot) else {
            return Task::none();
        };
        if ty == DataType::Boolean {
            let value = Literal::Boolean(held != Some(Literal::Boolean(true)));
            self.write_value(asked.revision, asked.slot, Some(value));
            return Task::none();
        }
        let pin = match asked.slot {
            Slot::Input(input) => Some(input.pin),
            Slot::Literal(_) => None,
        };
        let offered = match ty {
            DataType::Enum(of) => {
                let cases = symbols.enumeration(of).map(|held| &held.cases);
                let cases = cases.into_iter().flatten();
                cases.map(|case| case.name.clone()).collect()
            }
            _ if matches!(asked.slot, Slot::Input(input) if symbols.takes_action(node.kind(), input.pin)) =>
            {
                let actions = self.reference.held().map(|held| held.actions.iter());
                let actions = actions.into_iter().flatten();
                actions.map(|name| Box::from(name.as_str())).collect()
            }
            _ => {
                let rows = pin.and_then(|pin| self.ability_rows(node.kind(), pin));
                rows.into_iter().flatten().collect()
            }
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
    /// A value that was refused stays where `keeps` says its author has not
    /// gone elsewhere, so that it is corrected or given up.
    pub(super) fn leave_value(&mut self, message: &Message) {
        let outside = matches!(message, Message::DismissPopup);
        if outside {
            self.give_text();
        }
        let stays = fields::arrives(message) && !outside;
        let refused = self.value_refused() && fields::keeps(message);
        if !stays && !refused {
            self.given = None;
        }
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
        let texts = open.ty == DataType::Text
            || matches!(open.ty, DataType::Builtin(of) if of.form() == Form::Text);
        // An emptied field leaves an input to its default. A literal is its
        // value, so what is written has to be one. A text can be empty.
        let parsed = match open.asked.slot {
            Slot::Input(_) if open.text.trim().is_empty() && !texts => Ok(None),
            _ => symbols.parse_value(open.ty, &open.text).map(Some),
        };
        match parsed {
            Ok(value) => {
                let Asked { slot, revision, .. } = open.asked;
                let node = self.session().graph().node(slot.node());
                let same = node.is_some_and(|node| match (slot, &value) {
                    (Slot::Input(input), Some(_)) => symbols.resting(node, input.pin) == value,
                    (Slot::Input(input), None) => node.given(input.pin).is_none(),
                    (Slot::Literal(_), value) => node.literal() == value.as_ref(),
                });
                self.given = None;
                if !same {
                    self.write_value(revision, slot, value);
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

    fn write_value(&mut self, revision: Revision, slot: Slot, value: Option<Literal>) {
        let edit = match (slot, value) {
            (Slot::Input(input), value) => Edit::Give(input, value),
            (Slot::Literal(node), Some(value)) => Edit::Literal(node, value),
            (Slot::Literal(_), None) => {
                self.status = "A literal needs a value";
                return;
            }
        };
        self.commit(revision, edit);
    }

    /// The field over the graph, where the value was pressed.
    pub(super) fn given_panel(&self, title_height: f32) -> Element<'_, Message> {
        let held = self.given.as_ref();
        let Some((open, area)) = held.and_then(|open| Some((open, open.asked.area?))) else {
            return space::horizontal().height(0).into();
        };
        let top = area.y + (area.height - HEIGHT) / 2.0 - title_height;
        container(opaque(open.view(area.width.max(WIDTH).into())))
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
        let slot = Slot::Input(input);
        if let Some(open) = open.filter(|open| !open.floats() && open.asked.slot == slot) {
            return Some(open.view(Fill));
        }
        let tab = self.workspace.active;
        let value = symbols.resting(node, spec.pin);
        let shown = value.map_or(String::from("No value"), |held| symbols.value_text(&held));
        let revision = self.session().revision();
        let ask = Message::Given(Msg::Ask(Asked {
            tab,
            revision,
            slot,
            area: None,
        }));
        let write = button(text(shown).size(12).wrapping(text::Wrapping::None))
            .width(Fill)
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
        let mut row = row![write].spacing(4);
        if let Some(reset) = reset {
            row = row.push(reset.width(RESET));
        }
        Some(row.align_y(iced::alignment::Vertical::Center).into())
    }
}

/// The type written into `slot` of `node`, and what it holds now.
fn value_of(symbols: &Symbols, node: &Node, slot: Slot) -> Option<(DataType, Option<Literal>)> {
    match slot {
        Slot::Input(input) => {
            let Some(ValueType::Data(ty)) = node.input_type(input.pin) else {
                return None;
            };
            Some((ty, symbols.resting(node, input.pin)))
        }
        Slot::Literal(_) => Slot::editable_literal(node).map(|ty| (ty, node.literal().cloned())),
    }
}

#[cfg(test)]
mod tests;
