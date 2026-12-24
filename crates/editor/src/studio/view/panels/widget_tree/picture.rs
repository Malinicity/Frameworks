//! The drawing of a picture: the rectangles, names and texts Godot laid out, scaled to the room
//! there is, and the control under a click.

use super::say;
use crate::studio::Message;
use crate::studio::contents::WidgetMsg;
use crate::studio::designer::node_at;
use crate::theme;
use builder::{PreviewControl, ViewRect, ViewSize};
use iced::alignment::Vertical;
use iced::mouse::{self, Button, Cursor, Interaction};
use iced::widget::canvas::{self, Action, Frame, Geometry, Path, Stroke};
use iced::widget::text::Alignment;
use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme};
use visual::semantic::{PartId, Widget};

/// The room left around the view.
const MARGIN: f32 = 8.0;
const NAME: f32 = 10.0;
const TEXT: f32 = 12.0;
/// A control at least this high on screen has its name above its text.
const TWO_LINES: f32 = 30.0;

pub(super) struct Picture<'a> {
    pub view: ViewSize,
    pub controls: &'a [PreviewControl],
    pub widget: &'a Widget,
    pub chosen: PartId,
}

/// How the view is put in the room: its scale and where its top left corner is.
#[derive(Clone, Copy)]
struct Fit {
    scale: f32,
    origin: Point,
}

impl Fit {
    fn screen(self, held: ViewRect) -> Rectangle {
        let at = |value: f64| value as f32 * self.scale;
        Rectangle::new(
            Point::new(self.origin.x + at(held.x), self.origin.y + at(held.y)),
            Size::new(at(held.width), at(held.height)),
        )
    }
}

impl Picture<'_> {
    fn fit(&self, room: Size) -> Fit {
        let (width, height) = (self.view.width as f32, self.view.height as f32);
        let inside = |side: f32| (side - 2.0 * MARGIN).max(1.0);
        let scale = (inside(room.width) / width).min(inside(room.height) / height);
        let origin = Point::new(
            (room.width - width * scale) / 2.0,
            (room.height - height * scale) / 2.0,
        );
        Fit { scale, origin }
    }

    /// The control of the tree drawn on top at `at`.
    fn under(&self, at: Point, room: Size) -> Option<PartId> {
        let fit = self.fit(room);
        let drawn = self.controls.iter().rev().filter(|held| held.visible);
        let mut over = drawn.filter(|held| fit.screen(held.rect).contains(at));
        over.find_map(|held| node_at(self.widget, &held.path))
    }

    fn paint(&self, frame: &mut Frame, room: Size) {
        let colors = theme::colors();
        let fit = self.fit(room);
        let view = fit.screen(ViewRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(self.view.width),
            height: f64::from(self.view.height),
        });
        frame.fill_rectangle(view.position(), view.size(), colors.canvas);
        outline(frame, view, (colors.border, 1.0));
        let mut marked = None;
        for held in self.controls {
            let node = node_at(self.widget, &held.path);
            let bounds = fit.screen(held.rect);
            if node == Some(self.chosen) {
                marked = Some((bounds, held.visible));
            }
            if !held.visible {
                continue;
            }
            outline(frame, bounds, (colors.node_border, 1.0));
            let name = node.and_then(|id| self.widget.node(id));
            let name = name.map_or(held.path.as_str(), |node| &node.name);
            label(frame, bounds, name, &held.text);
        }
        // Over the rest, and shown even where Godot draws nothing.
        if let Some((bounds, visible)) = marked {
            let color = if visible { colors.accent } else { colors.muted };
            outline(frame, bounds, (color, 2.0));
        }
    }
}

fn outline(frame: &mut Frame, bounds: Rectangle, (color, width): (Color, f32)) {
    let path = Path::rectangle(bounds.position(), bounds.size());
    let stroke = Stroke::default().with_color(color).with_width(width);
    frame.stroke(&path, stroke);
}

fn words(frame: &mut Frame, content: String, position: Point, (color, size): (Color, f32)) {
    frame.fill_text(canvas::Text {
        content,
        position,
        color,
        size: Pixels(size),
        ..Default::default()
    });
}

/// The name of a control in its corner and its text in its middle, kept inside it.
fn label(frame: &mut Frame, bounds: Rectangle, name: &str, text: &str) {
    let colors = theme::colors();
    let corner = Point::new(bounds.x + 3.0, bounds.y + 1.0);
    frame.with_clip(bounds, |frame| {
        if text.is_empty() {
            words(frame, String::from(name), corner, (colors.muted, NAME));
        } else if bounds.height < TWO_LINES {
            let line = [name, " · ", text].concat();
            words(frame, line, corner, (colors.text, NAME));
        } else {
            words(frame, String::from(name), corner, (colors.muted, NAME));
            frame.fill_text(canvas::Text {
                content: String::from(text),
                position: bounds.center(),
                color: colors.text,
                size: Pixels(TEXT),
                align_x: Alignment::Center,
                align_y: Vertical::Center,
                ..Default::default()
            });
        }
    });
}

impl canvas::Program<Message> for Picture<'_> {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) = event else {
            return None;
        };
        let node = self.under(cursor.position_in(bounds)?, bounds.size())?;
        Some(Action::publish(say(WidgetMsg::Open(node))).and_capture())
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        self.paint(&mut frame, bounds.size());
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &(), bounds: Rectangle, cursor: Cursor) -> Interaction {
        let under = cursor.position_in(bounds);
        match under.and_then(|at| self.under(at, bounds.size())) {
            Some(_) => Interaction::Pointer,
            None => Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Picture, PreviewControl, ViewRect, ViewSize};
    use iced::{Point, Size};
    use visual::semantic::{PartId, Widget, WidgetClass, WidgetEdit};

    fn control(path: &str, [x, y, width, height]: [f64; 4], visible: bool) -> PreviewControl {
        PreviewControl {
            path: String::from(path),
            class: String::from("Control"),
            rect: ViewRect {
                x,
                y,
                width,
                height,
            },
            visible,
            text: String::new(),
        }
    }

    #[test]
    fn a_click_chooses_the_control_drawn_on_top_of_the_scaled_view() -> Result<(), &'static str> {
        let mut widget = Widget::default();
        let mut add = |class| {
            let edit = WidgetEdit::Add {
                parent: PartId(1),
                at: None,
                class,
            };
            let made = widget.apply(&edit).ok().flatten().ok_or("not added")?;
            let held = widget.node(made).ok_or("gone")?;
            Ok::<_, &'static str>((made, String::from(&*held.name)))
        };
        let (under, under_name) = add(WidgetClass::Panel)?;
        let (_, hidden_name) = add(WidgetClass::Label)?;
        let controls = [
            control(".", [0.0, 0.0, 800.0, 600.0], true),
            control(&under_name, [0.0, 0.0, 400.0, 300.0], true),
            control(&hidden_name, [0.0, 0.0, 400.0, 300.0], false),
            // Made by hand in the class: no control of the tree.
            control("Extra", [700.0, 500.0, 100.0, 100.0], true),
        ];
        let picture = Picture {
            view: ViewSize {
                width: 800,
                height: 600,
            },
            controls: &controls,
            widget: &widget,
            chosen: PartId(1),
        };
        // Half size, eight pixels in.
        let room = Size::new(416.0, 316.0);
        let at = |x, y| picture.under(Point::new(x, y), room);
        assert_eq!(at(20.0, 20.0), Some(under));
        assert_eq!(at(300.0, 100.0), Some(PartId(1)));
        assert_eq!(at(400.0, 300.0), Some(PartId(1)));
        assert_eq!(at(2.0, 2.0), None);
        Ok(())
    }
}
