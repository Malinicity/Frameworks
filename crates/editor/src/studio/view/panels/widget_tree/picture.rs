//! The drawing of a picture: the window Godot would open, what each control draws of itself
//! with the values of its themes, the outlines of the controls, and the control under a click.

use super::draw;
use super::gesture::Hand;
use super::mapping::Mapping;
use crate::studio::Message;
use crate::studio::designer::{Places, Typeface, node_at};
use crate::theme;
use builder::{PreviewControl, Screen, ViewRect};
use iced::mouse::{Cursor, Interaction};
use iced::widget::canvas::{self, Action, Frame, Geometry, Path, Stroke};
use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme};
use visual::semantic::{Area, PartId, Widget, WidgetClass};

const NAME: f32 = 10.0;

pub(super) struct Picture<'a> {
    pub screen: Screen,
    pub controls: &'a [PreviewControl],
    pub fonts: &'a [Typeface],
    /// Whether Godot's own pixels are shown under this: then only the outlines are drawn.
    pub drawn: bool,
    pub widget: &'a Widget,
    pub chosen: PartId,
    /// The widget as the build of the picture has it.
    pub built: &'a Widget,
    /// Where the controls are now.
    pub places: Places,
    /// Whether the places are known well enough to drag from.
    pub arranges: bool,
    pub snap: bool,
    /// The class being dragged from the list.
    pub carried: Option<WidgetClass>,
    /// Whether no menu or decision has the keyboard.
    pub keys: bool,
}

pub(super) fn rect(area: Area) -> ViewRect {
    ViewRect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height,
    }
}

impl Picture<'_> {
    /// The control of the tree drawn on top at `at`.
    pub(super) fn under(&self, at: Point, room: Size) -> Option<PartId> {
        let point = Mapping::new(self.screen, room).canvas(at);
        let unseen = &self.places.unseen;
        let seen = |node: &visual::semantic::WidgetNode| !unseen.contains(&node.id);
        self.widget.topmost(&self.places.areas, point, seen)
    }

    /// What one control draws of itself.
    fn draws(&self, frame: &mut Frame, held: &PreviewControl, mapping: Mapping) {
        for boxed in &held.paint.boxes {
            draw::boxed(frame, boxed, mapping);
        }
        if let Some(label) = &held.paint.label {
            let face = label.font.and_then(|number| self.fonts.get(number));
            draw::said(frame, label, face.and_then(|face| face.font), mapping);
        }
    }

    /// What stands for the pixels of Godot when there are none: the boxes and texts the
    /// themes of the controls say.
    fn approximate(&self, frame: &mut Frame, mapping: Mapping) {
        let window = mapping.window();
        // What the stretch of the project leaves around the canvas is black in the game.
        frame.fill_rectangle(window.position(), window.size(), Color::BLACK);
        frame.with_clip(window, |frame| {
            let canvas = mapping.whole();
            let clear = draw::color(self.screen.clear);
            frame.fill_rectangle(canvas.position(), canvas.size(), clear);
            let seen = self.controls.iter().filter(|held| held.visible);
            for held in seen {
                match held.paint.clip {
                    // A clip inside another replaces it, so the window is kept in this one.
                    Some(clip) => {
                        if let Some(clip) = mapping.panel(clip).intersection(&window) {
                            frame.with_clip(clip, |frame| self.draws(frame, held, mapping));
                        }
                    }
                    None => self.draws(frame, held, mapping),
                }
            }
        });
    }

    fn paint(&self, frame: &mut Frame, room: Size) {
        let colors = theme::colors();
        let mapping = Mapping::new(self.screen, room);
        let window = mapping.window();
        if !self.drawn {
            self.approximate(frame, mapping);
        }
        outline(frame, window, (colors.border, 1.0));
        // Those made by hand in the class, which no control of the tree is.
        let own = self.controls.iter().filter(|held| held.visible);
        for held in own.filter(|held| node_at(self.built, &held.path).is_none()) {
            outline(frame, mapping.panel(held.rect), (colors.node_border, 1.0));
        }
        let mut marked = None;
        for node in &self.widget.nodes {
            let Some(area) = self.places.areas.get(&node.id) else {
                continue;
            };
            let bounds = mapping.panel(rect(*area));
            let drawn = node.visible && !self.places.unseen.contains(&node.id);
            if node.id == self.chosen {
                marked = Some((bounds, drawn, &*node.name));
            }
            if !drawn {
                continue;
            }
            outline(frame, bounds, (colors.node_border, 1.0));
            // One that draws nothing of its own is told apart by its name.
            let painted = self.controls.iter().any(|held| {
                // With its pixels, what the theme values cannot say is seen as well.
                let unsaid = self.drawn && !held.paint.missing.is_empty();
                let empty = held.paint.boxes.is_empty() && held.paint.label.is_none() && !unsaid;
                !empty && node_at(self.built, &held.path) == Some(node.id)
            });
            if !painted {
                label(frame, bounds, &node.name);
            }
        }
        // Over the rest, and shown even where Godot draws nothing.
        if let Some((bounds, drawn, name)) = marked {
            let color = if drawn { colors.accent } else { colors.muted };
            outline(frame, bounds, (color, 2.0));
            label(frame, bounds, name);
        }
        for (_, handle) in self.handles(mapping) {
            frame.fill_rectangle(handle.position(), handle.size(), colors.accent);
        }
    }
}

pub(super) fn outline(frame: &mut Frame, bounds: Rectangle, (color, width): (Color, f32)) {
    let path = Path::rectangle(bounds.position(), bounds.size());
    let stroke = Stroke::default().with_color(color).with_width(width);
    frame.stroke(&path, stroke);
}

/// The name of a control in its corner, kept inside it.
fn label(frame: &mut Frame, bounds: Rectangle, name: &str) {
    let corner = Point::new(bounds.x + 3.0, bounds.y + 1.0);
    frame.with_clip(bounds, |frame| {
        frame.fill_text(canvas::Text {
            content: String::from(name),
            position: corner,
            color: theme::colors().muted,
            size: Pixels(NAME),
            ..Default::default()
        });
    });
}

impl canvas::Program<Message> for Picture<'_> {
    type State = Hand;

    fn update(
        &self,
        hand: &mut Hand,
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Message>> {
        self.handle(hand, event, bounds, cursor)
    }

    fn draw(
        &self,
        hand: &Hand,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        self.paint(&mut frame, bounds.size());
        self.ghost(&mut frame, hand, bounds);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, hand: &Hand, bounds: Rectangle, cursor: Cursor) -> Interaction {
        self.pointer(hand, bounds, cursor)
    }
}
