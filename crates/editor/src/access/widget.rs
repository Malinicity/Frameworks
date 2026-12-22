//! Controls that say what they are. Each wraps an Iced widget without adding
//! a level to the widget tree, so state and layout are those of the widget.

use super::{Info, Mark};
use crate::studio::Message;
use accesskit::Role;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::widget::button::{Status, Style};
use iced::{Element, Event, Length, Padding, Rectangle, Renderer, Size, Theme, Vector};

type Values<'a> = Box<dyn Fn() -> (String, Vec<(String, Message)>) + 'a>;

/// Kept borrowed until a walk asks for it: drawing the interface builds no text.
enum Meaning<'a> {
    Button(Option<&'a str>, Option<Message>),
    Check(&'a str, bool, Option<Message>),
    Choice(&'a str, Values<'a>),
    Field(&'a str),
    Dialog(&'a str),
    Status,
}

impl Meaning<'_> {
    fn info(&self) -> Info {
        match self {
            Self::Button(name, press) => {
                let info = Info::new(Role::Button).pressing(press.clone());
                match name {
                    Some(name) => info.named(name),
                    None => info,
                }
            }
            Self::Check(name, checked, press) => {
                let info = Info::new(Role::CheckBox).pressing(press.clone());
                let mut info = if name.is_empty() {
                    info
                } else {
                    info.named(name)
                };
                info.checked = Some(*checked);
                info
            }
            Self::Choice(name, values) => {
                let (current, options) = values();
                let mut label = String::from(*name);
                if !current.is_empty() {
                    label.push_str(", ");
                    label.push_str(&current);
                }
                let mut info = Info::new(Role::Group).named(&label);
                info.options = options;
                info
            }
            Self::Field(name) => Info::new(Role::TextInput).named(name),
            Self::Dialog(name) => Info::new(Role::Dialog).named(name),
            Self::Status => Info::new(Role::Status),
        }
    }
}

struct Marked<'a> {
    inner: Element<'a, Message>,
    meaning: Meaning<'a>,
    grab: Option<Message>,
}

impl Widget<Message, Theme, Renderer> for Marked<'_> {
    fn tag(&self) -> tree::Tag {
        self.inner.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.inner.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.inner.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.inner.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.inner.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.inner.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let watched = super::active();
        let bounds = layout.bounds();
        if watched {
            let mut mark = Mark::open(self.meaning.info());
            operation.custom(None, bounds, &mut mark);
        }
        self.inner
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
        if watched {
            operation.custom(None, bounds, &mut Mark::Close);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let (Some(grab), Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) =
            (&self.grab, event)
            && cursor.is_over(layout.bounds())
        {
            shell.publish(grab.clone());
        }
        self.inner.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.inner
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.inner
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

fn marked<'a>(
    meaning: Meaning<'a>,
    inner: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Marked {
        inner: inner.into(),
        meaning,
        grab: None,
    })
}

/// An Iced button that is also a button to assistive technology. It is named
/// by the text it shows unless [`Button::name`] says otherwise.
pub struct Button<'a> {
    inner: iced::widget::Button<'a, Message>,
    name: Option<&'a str>,
    press: Option<Message>,
    grab: Option<Message>,
}

pub fn button<'a>(content: impl Into<Element<'a, Message>>) -> Button<'a> {
    Button {
        inner: iced::widget::button(content),
        name: None,
        press: None,
        grab: None,
    }
}

impl<'a> Button<'a> {
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.inner = self.inner.padding(padding);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.inner = self.inner.clip(clip);
        self
    }

    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.inner = self.inner.style(style);
        self
    }

    /// What a press says at once, before it is known to be a click: the
    /// start of a drag.
    pub fn on_grab(mut self, message: Message) -> Self {
        self.grab = Some(message);
        self
    }

    pub fn on_press(self, message: Message) -> Self {
        self.on_press_maybe(Some(message))
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.press = message.clone();
        self.inner = self.inner.on_press_maybe(message);
        self
    }
}

impl<'a> From<Button<'a>> for Element<'a, Message> {
    fn from(button: Button<'a>) -> Self {
        Element::new(Marked {
            inner: super::reach::wrap(button.inner.into(), button.press.clone()),
            meaning: Meaning::Button(button.name, button.press),
            grab: button.grab,
        })
    }
}

/// `toggle` is the message a press sends, or none when the box is read only.
/// An empty name leaves the box named by its own label.
pub fn check<'a>(
    name: &'a str,
    checked: bool,
    toggle: Option<Message>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    // Iced gives a checkbox no focus: within `reachable` it is reached and
    // pressed as a button is.
    let control = super::reach::wrap(control.into(), toggle.clone());
    marked(Meaning::Check(name, checked, toggle), control)
}

/// Offers each of `options` as a press that takes it, beside the picker itself.
pub fn choice<'a, T: Clone + ToString + 'a>(
    name: &'a str,
    options: Vec<T>,
    current: Option<T>,
    take: impl Fn(T) -> Message + 'a,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let values = move || {
        let shown = match &current {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        let values = options.iter();
        let values = values.map(|value| (value.to_string(), take(value.clone())));
        (shown, values.collect())
    };
    marked(Meaning::Choice(name, Box::new(values)), control)
}

pub fn field<'a>(name: &'a str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    marked(Meaning::Field(name), control)
}

pub fn dialog<'a>(name: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    marked(Meaning::Dialog(name), content)
}

/// Text that is announced when it changes.
pub fn status<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    marked(Meaning::Status, content)
}
