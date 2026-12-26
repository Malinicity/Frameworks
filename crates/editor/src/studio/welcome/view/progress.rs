//! A bar that says work is running and nothing about how far it is. It asks for
//! its own frames, so the window is redrawn only while it is shown.

use crate::studio::Message;
use crate::theme;
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::time::Instant;
use iced::{Border, Element, Event, Length, Rectangle, Renderer, Size, Theme, window};

const HEIGHT: f32 = 6.0;
/// The part of the track that moves.
const SHARE: f32 = 0.3;
/// How long one pass takes, in seconds.
const PASS: f32 = 1.4;

#[derive(Default)]
struct Clock {
    started: Option<Instant>,
    /// Where in a pass the last frame was, from zero to one.
    at: f32,
}

struct Moving;

pub(super) fn bar<'a>() -> Element<'a, Message> {
    Element::new(Moving)
}

impl Widget<Message, Theme, Renderer> for Moving {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Clock>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Clock::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(HEIGHT), Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let clock = tree.state.downcast_mut::<Clock>();
            let started = *clock.started.get_or_insert(*now);
            clock.at = (now.duration_since(started).as_secs_f32() / PASS).fract();
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let track = layout.bounds();
        let rounded = Border {
            radius: (HEIGHT / 2.0).into(),
            ..Border::default()
        };
        let quad = |bounds| Quad {
            bounds,
            border: rounded,
            ..Quad::default()
        };
        renderer.fill_quad(quad(track), theme::colors().raised);
        // It comes in from the left edge and leaves by the right one.
        let span = track.width * SHARE;
        let start = tree.state.downcast_ref::<Clock>().at * (track.width + span) - span;
        let from = start.max(0.0);
        let width = (start + span).min(track.width) - from;
        if width > 0.0 {
            let moving = Rectangle {
                x: track.x + from,
                width,
                ..track
            };
            renderer.fill_quad(quad(moving), theme::colors().accent);
        }
    }
}
