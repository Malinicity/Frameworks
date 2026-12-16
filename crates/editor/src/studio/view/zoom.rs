use crate::{studio::Message, theme};
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::widget::tree;
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::widget::canvas::{self, Cache};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use std::cell::Cell;

const GLYPHS: [&str; 11] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "%"];
const GLYPH_WIDTH: f32 = 7.0;

pub(super) struct Readout<'a>(pub &'a Cell<u16>);

struct State([Cache; 11]);

fn paint_glyph(frame: &mut canvas::Frame, glyph: &str) {
    frame.fill_text(canvas::Text {
        content: glyph.to_owned(),
        position: Point::new(0.0, 1.0),
        size: 12.0.into(),
        color: theme::TEXT,
        ..Default::default()
    });
}

impl Widget<Message, Theme, Renderer> for Readout<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State(std::array::from_fn(|_| Cache::new())))
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(29.0), Length::Fixed(16.0))
    }

    fn layout(
        &mut self,
        tree: &mut tree::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // Prepare all glyphs during layout. Warm wheel/pan rendering does not
        // create text strings or rebuild the parent widget tree.
        let state = tree.state.downcast_ref::<State>();
        for (cache, glyph) in state.0.iter().zip(GLYPHS) {
            drop(cache.draw(renderer, Size::new(GLYPH_WIDTH, 16.0), |frame| {
                paint_glyph(frame, glyph);
            }));
        }
        layout::atomic(limits, Length::Fixed(29.0), Length::Fixed(16.0))
    }

    fn draw(
        &self,
        tree: &tree::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let value = usize::from(self.0.get().clamp(20, 250));
        let digits = [value / 100, value / 10 % 10, value % 10, 10];
        let skip = usize::from(value < 100);
        let bounds = layout.bounds();
        for (offset, digit) in digits.into_iter().skip(skip).enumerate() {
            if let (Some(cache), Some(glyph)) = (state.0.get(digit), GLYPHS.get(digit)) {
                let geometry = cache.draw(renderer, Size::new(GLYPH_WIDTH, 16.0), |frame| {
                    paint_glyph(frame, glyph);
                });
                renderer.with_translation(
                    Vector::new(bounds.x + offset as f32 * GLYPH_WIDTH, bounds.y),
                    |renderer| {
                        renderer.draw_geometry(geometry);
                    },
                );
            }
        }
    }
}

impl<'a> From<Readout<'a>> for Element<'a, Message> {
    fn from(value: Readout<'a>) -> Self {
        Self::new(value)
    }
}
