use crate::{studio::Message, theme};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::tree;
use iced::advanced::{Layout, Widget, layout, renderer};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use std::cell::Cell;

pub(super) struct Readout<'a>(pub &'a Cell<u16>);
type Paragraph = <Renderer as text::Renderer>::Paragraph;
type State = Vec<Paragraph>;

fn digits(value: u16) -> ([u8; 4], usize) {
    let value = value.clamp(20, 250);
    (
        [
            b'0' + (value / 100) as u8,
            b'0' + (value / 10 % 10) as u8,
            b'0' + (value % 10) as u8,
            b'%',
        ],
        usize::from(value < 100),
    )
}

impl Widget<Message, Theme, Renderer> for Readout<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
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
        // One complete paragraph per scale. No shaping or cache mutation during wheel events.
        let state = tree.state.downcast_mut::<State>();
        if state.is_empty() {
            state.reserve_exact(231);
            for value in 20..=250 {
                let (bytes, skip) = digits(value);
                let content = String::from_utf8_lossy(&bytes[skip..]);
                state.push(Paragraph::with_text(text::Text {
                    content: content.as_ref(),
                    bounds: Size::new(29.0, 16.0),
                    size: 12.0.into(),
                    line_height: text::LineHeight::default(),
                    font: renderer.default_font(),
                    align_x: text::Alignment::Left,
                    align_y: iced::alignment::Vertical::Top,
                    shaping: text::Shaping::Basic,
                    wrapping: text::Wrapping::None,
                }));
            }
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
        viewport: &Rectangle,
    ) {
        let value = self.0.get().clamp(20, 250);
        if let Some(paragraph) = tree
            .state
            .downcast_ref::<State>()
            .get(usize::from(value - 20))
            && let Some(clip) = layout.bounds().intersection(viewport)
        {
            let bounds = layout.bounds();
            renderer.fill_paragraph(
                paragraph,
                Point::new(bounds.x, bounds.y + 1.0),
                theme::colors().text,
                clip,
            );
        }
    }
}

impl<'a> From<Readout<'a>> for Element<'a, Message> {
    fn from(value: Readout<'a>) -> Self {
        Self::new(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_keeps_repeated_digits_and_clamps() {
        for (value, expected) in [
            (0, "20%"),
            (20, "20%"),
            (111, "111%"),
            (222, "222%"),
            (250, "250%"),
            (99, "99%"),
            (100, "100%"),
            (110, "110%"),
            (200, "200%"),
            (251, "250%"),
        ] {
            let (bytes, skip) = digits(value);
            assert_eq!(std::str::from_utf8(&bytes[skip..]), Ok(expected));
        }
    }
}
