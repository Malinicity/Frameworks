//! A line of controls wider than its room, as a tab strip: it scrolls sideways,
//! the wheel moves it whichever way it is turned and the chosen control is
//! brought into view.

use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, Scrollable};
use iced::advanced::widget::{Id, Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::widget::scrollable;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::{Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, Vector};

pub struct Strip<'a, Message> {
    line: Element<'a, Message>,
    chosen: Option<usize>,
    count: usize,
}

/// The control last brought into view, so that what the person scrolls to stays
/// until another one is chosen.
#[derive(Default)]
struct Shown(Option<usize>);

/// `count` controls of one width in the line `controls`, the `chosen` one kept
/// in view.
pub fn strip<'a, Message: 'a>(
    controls: impl Into<Element<'a, Message>>,
    chosen: Option<usize>,
    count: usize,
) -> Strip<'a, Message> {
    let bar = Scrollbar::new().width(4).scroller_width(4).spacing(2);
    let line = scrollable(controls)
        .direction(Direction::Horizontal(bar))
        .width(Fill);
    Strip {
        line: line.into(),
        chosen,
        count,
    }
}

/// Where the line has to be for the control at `at` to be whole in the `room`
/// from `from`, or nothing when it already is.
fn into_view(at: usize, count: usize, whole: f32, from: f32, room: f32) -> Option<f32> {
    let pitch = whole / count.max(1) as f32;
    let start = pitch * at as f32;
    let end = start + pitch;
    if start < from {
        Some(start)
    } else if end > from + room {
        Some(end - room)
    } else {
        None
    }
}

struct Reveal {
    at: usize,
    count: usize,
}

impl Operation for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        let whole = content_bounds.width;
        if let Some(x) = into_view(self.at, self.count, whole, translation.x, bounds.width) {
            state.scroll_to(AbsoluteOffset {
                x: Some(x),
                y: None,
            });
        }
    }
}

/// A wheel turned up or down, told as turned sideways.
fn sideways(event: &Event) -> Option<Event> {
    let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event else {
        return None;
    };
    // Both axes, so that it also holds with Shift, which swaps them.
    let delta = match *delta {
        mouse::ScrollDelta::Lines { x: 0.0, y } => mouse::ScrollDelta::Lines { x: y, y },
        mouse::ScrollDelta::Pixels { x: 0.0, y } => mouse::ScrollDelta::Pixels { x: y, y },
        _ => return None,
    };
    Some(Event::Mouse(mouse::Event::WheelScrolled { delta }))
}

impl<Message> Widget<Message, Theme, Renderer> for Strip<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown::default())
    }

    fn children(&self) -> Vec<Tree> {
        Vec::from([Tree::new(&self.line)])
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.line));
    }

    fn size(&self) -> Size<Length> {
        self.line.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        match tree.children.first_mut() {
            Some(line) => self.line.as_widget_mut().layout(line, renderer, limits),
            None => layout::Node::new(Size::ZERO),
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(line) = tree.children.first_mut() {
            self.line
                .as_widget_mut()
                .operate(line, layout, renderer, operation);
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
        let shown = tree.state.downcast_mut::<Shown>();
        let reveal = (shown.0 != self.chosen).then_some(self.chosen);
        shown.0 = self.chosen;
        let Some(line) = tree.children.first_mut() else {
            return;
        };
        if let Some(Some(at)) = reveal {
            let mut reveal = Reveal {
                at,
                count: self.count,
            };
            self.line
                .as_widget_mut()
                .operate(line, layout, renderer, &mut reveal);
            shell.request_redraw();
        }
        let turned = sideways(event);
        let event = match &turned {
            Some(turned) => turned,
            None => event,
        };
        self.line.as_widget_mut().update(
            line, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        match tree.children.first() {
            Some(line) => self
                .line
                .as_widget()
                .mouse_interaction(line, layout, cursor, viewport, renderer),
            None => mouse::Interaction::default(),
        }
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
        if let Some(line) = tree.children.first() {
            self.line
                .as_widget()
                .draw(line, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let line = tree.children.first_mut()?;
        self.line
            .as_widget_mut()
            .overlay(line, layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Strip<'a, Message>> for Element<'a, Message> {
    fn from(strip: Strip<'a, Message>) -> Self {
        Element::new(strip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_control_out_of_view_is_brought_in_and_no_further() {
        // Ten of 100 in a room of 250.
        assert_eq!(into_view(0, 10, 1000.0, 300.0, 250.0), Some(0.0));
        assert_eq!(into_view(9, 10, 1000.0, 0.0, 250.0), Some(750.0));
        assert_eq!(into_view(4, 10, 1000.0, 300.0, 250.0), None);
        assert_eq!(into_view(0, 0, 0.0, 0.0, 250.0), None);
    }

    #[test]
    fn the_wheel_moves_the_line_sideways() {
        let turned = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
        });
        let told = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: -1.0, y: -1.0 },
        });
        assert_eq!(sideways(&turned), Some(told));
        let across = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 3.0, y: 0.0 },
        });
        assert_eq!(sideways(&across), None);
    }
}
