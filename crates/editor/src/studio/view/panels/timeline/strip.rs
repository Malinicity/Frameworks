//! The keys of a timeline over its seconds: what the mouse does to them. A
//! drag is one change, made where it ends.

mod paint;

use super::curve::{Scale, slopes};
use super::say;
use crate::studio::contents::{Move, TimeMsg, lane};
use crate::studio::keys::shortcut;
use crate::studio::{Command, Message};
use iced::advanced::mouse::click;
use iced::mouse::{self, Button, Cursor, Interaction};
use iced::widget::canvas::{self, Action, Geometry};
use iced::{Event, Point, Rectangle, Renderer, Theme, keyboard};
use visual::semantic::{Timeline, Track, TrackSort};

pub(super) const RULER: f32 = 24.0;
pub(super) const LANE: f32 = 26.0;
const OPEN: f32 = 130.0;
const SIDE: f32 = 12.0;
/// How near to a key the mouse takes it.
const NEAR: f32 = 8.0;
/// How far the mouse goes before a press is a drag.
const STILL: f32 = 3.0;

pub(super) struct Strip<'a> {
    pub held: &'a Timeline,
    pub track: Option<u8>,
    pub key: Option<u32>,
    pub head: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Head,
    /// A key, with the part of its value under the mouse when it is open.
    Key(u8, u32, Option<(usize, Scale)>),
    Handle(u8, u32, usize, Scale),
}

#[derive(Default)]
pub(super) struct Hand {
    grip: Option<Grip>,
    change: Option<Move>,
    click: Option<click::Click>,
    shift: bool,
    /// Whether the last press was here, so the keyboard is too.
    held: bool,
}

pub(super) fn lane_height(track: &Track, open: Option<u8>) -> f32 {
    if open == Some(track.id) && track.sort != TrackSort::Event {
        OPEN
    } else {
        LANE
    }
}

pub(super) fn height(held: &Timeline, open: Option<u8>) -> f32 {
    let lanes = held.tracks.iter().map(|track| lane_height(track, open));
    RULER + lanes.sum::<f32>()
}

impl Strip<'_> {
    /// The pixels of a second.
    fn second(&self, width: f32) -> f64 {
        let room = f64::from((width - 2.0 * SIDE).max(1.0));
        let length = self.held.length.get();
        if length > 0.0 { room / length } else { room }
    }

    fn x(&self, time: f64, width: f32) -> f32 {
        SIDE + (time * self.second(width)) as f32
    }

    /// The time under a place, in steps one can read.
    fn time(&self, x: f32, width: f32) -> f64 {
        let length = self.held.length.get();
        let unit = if length > 1.0 { 100.0 } else { 1000.0 };
        let time = f64::from(x - SIDE) / self.second(width);
        ((time * unit).round() / unit).clamp(0.0, length)
    }

    fn lanes(&self) -> impl Iterator<Item = (&Track, f32, f32)> {
        let mut top = RULER;
        self.held.tracks.iter().map(move |track| {
            let height = lane_height(track, self.track);
            let held = (track, top, height);
            top += height;
            held
        })
    }

    fn scale(&self, track: &Track, top: f32, height: f32) -> Option<Scale> {
        let open = height > LANE;
        open.then(|| Scale::new(track, self.held.length.get(), (top, height)))
    }

    /// The handle of the chosen key under `at`.
    fn handle(&self, track: &Track, scale: Scale, at: Point, width: f32) -> Option<Grip> {
        let id = self.key?;
        let key = track.keys.iter().find(|key| key.id == id)?;
        let second = self.second(width);
        let x = self.x(key.time.get(), width);
        (0..track.sort.lanes()).find_map(|part| {
            let (arrive, leave) = slopes(key, part)?;
            let y = scale.y(lane(&key.value, part));
            let (before, after) = (scale.handle(arrive, second), scale.handle(leave, second));
            let ends = [
                Point::new(x + after.0, y + after.1),
                Point::new(x - before.0, y - before.1),
            ];
            let near = ends.iter().any(|end| end.distance(at) <= NEAR);
            near.then_some(Grip::Handle(track.id, id, part, scale))
        })
    }

    fn key_at(&self, track: &Track, scale: Option<Scale>, at: Point, width: f32) -> Option<Grip> {
        let mut best: Option<(f32, Grip)> = None;
        for key in &track.keys {
            let x = self.x(key.time.get(), width);
            let parts = scale.map_or(1, |_| track.sort.lanes());
            for part in 0..parts {
                let held = scale.map(|scale| (part, scale));
                let away = match held {
                    Some((part, scale)) => {
                        let y = scale.y(lane(&key.value, part));
                        Point::new(x, y).distance(at)
                    }
                    None => (x - at.x).abs(),
                };
                if away <= NEAR && best.is_none_or(|(held, _)| away < held) {
                    best = Some((away, Grip::Key(track.id, key.id, held)));
                }
            }
        }
        best.map(|(_, grip)| grip)
    }

    /// What is under `at`: something to take, or only a track.
    fn under(&self, at: Point, width: f32) -> (Option<Grip>, Option<u8>) {
        if at.y < RULER {
            return (Some(Grip::Head), None);
        }
        let mut lanes = self.lanes();
        let found = lanes.find(|(_, top, height)| at.y >= *top && at.y < top + height);
        let Some((track, top, height)) = found else {
            return (None, None);
        };
        let scale = self.scale(track, top, height);
        let handle = scale.and_then(|scale| self.handle(track, scale, at, width));
        let grip = handle.or_else(|| self.key_at(track, scale, at, width));
        (grip, Some(track.id))
    }

    /// What moving what is held to `at` does.
    fn change(&self, grip: Grip, at: Point, width: f32) -> Option<Move> {
        let time = self.time(at.x, width);
        match grip {
            Grip::Head => None,
            Grip::Key(_, _, None) => Some(Move::To(time, None)),
            Grip::Key(_, _, Some((part, scale))) => {
                Some(Move::To(time, Some((part, scale.value(at.y)))))
            }
            Grip::Handle(track, id, part, scale) => {
                let mut keys = self.held.track(track)?.keys.iter();
                let key = keys.find(|key| key.id == id)?;
                let across = at.x - self.x(key.time.get(), width);
                let down = at.y - scale.y(lane(&key.value, part));
                // Straight up has no slope.
                let sloped = across.abs() >= 2.0;
                sloped.then(|| Move::Slope(part, scale.slope((across, down), self.second(width))))
            }
        }
    }

    fn press(&self, hand: &mut Hand, at: Point, screen: Point, width: f32) -> Option<TimeMsg> {
        let click = click::Click::new(screen, Button::Left, hand.click);
        hand.click = Some(click);
        let (grip, track) = self.under(at, width);
        hand.grip = grip;
        hand.change = None;
        let time = self.time(at.x, width);
        match (grip, track) {
            (Some(Grip::Head), _) => Some(TimeMsg::Head(time)),
            (Some(Grip::Key(track, key, _) | Grip::Handle(track, key, ..)), _) => {
                Some(TimeMsg::Key(track, key))
            }
            (None, Some(track)) if hand.shift || click.kind() == click::Kind::Double => {
                Some(TimeMsg::AddKey(track, time))
            }
            (None, track) => track.map(TimeMsg::Track),
        }
    }
}

impl canvas::Program<Message> for Strip<'_> {
    type State = Hand;

    fn update(
        &self,
        hand: &mut Hand,
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Message>> {
        let width = bounds.width;
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(held)) => {
                hand.shift = held.shift();
                None
            }
            Event::Keyboard(pressed) if hand.held => {
                let message = match shortcut(pressed)? {
                    command @ (Command::Undo | Command::Redo) => Message::Shortcut(command),
                    Command::Delete => self.key.map(|_| say(TimeMsg::RemoveKey))?,
                    _ => return None,
                };
                Some(Action::publish(message).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) => {
                hand.held = cursor.is_over(bounds);
                let at = cursor.position_in(bounds)?;
                let message = self.press(hand, at, cursor.position()?, width)?;
                Some(Action::publish(say(message)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let grip = hand.grip?;
                let at = cursor.position_from(bounds.position())?;
                if grip == Grip::Head {
                    let time = self.time(at.x, width);
                    return Some(Action::publish(say(TimeMsg::Head(time))).and_capture());
                }
                let start = hand.click.map(|click| click.position());
                let gone = start.zip(cursor.position());
                let gone = gone.is_some_and(|(from, to)| from.distance(to) >= STILL);
                if hand.change.is_some() || gone {
                    hand.change = self.change(grip, at, width).or(hand.change);
                }
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) => {
                let grip = hand.grip.take()?;
                let change = hand.change.take()?;
                let (Grip::Key(track, key, _) | Grip::Handle(track, key, ..)) = grip else {
                    return None;
                };
                Some(Action::publish(say(TimeMsg::Drop(track, key, change))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        hand: &Hand,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let dragged = hand.grip.zip(hand.change);
        let dragged = dragged.and_then(|(grip, change)| match grip {
            Grip::Key(track, key, _) | Grip::Handle(track, key, ..) => Some((track, key, change)),
            Grip::Head => None,
        });
        vec![self.paint(dragged, renderer, bounds.size())]
    }

    fn mouse_interaction(&self, hand: &Hand, bounds: Rectangle, cursor: Cursor) -> Interaction {
        if hand.grip.is_some_and(|grip| grip != Grip::Head) {
            return Interaction::Grabbing;
        }
        let under = cursor.position_in(bounds);
        match under.map(|at| self.under(at, bounds.width).0) {
            Some(Some(Grip::Head)) => Interaction::ResizingHorizontally,
            Some(Some(_)) => Interaction::Grab,
            Some(None) => Interaction::Crosshair,
            None => Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Grip, Hand, LANE, Move, RULER, Strip, TimeMsg};
    use iced::Point;
    use visual::graph::{Float, SymbolId};
    use visual::semantic::{Lanes, Timeline, TrackSort};

    #[test]
    fn the_mouse_finds_keys_and_says_where_they_go() -> Result<(), &'static str> {
        let mut held = Timeline::new(SymbolId::new(1));
        let events = held.add_track(TrackSort::Event, "boom");
        let events = events.map_err(|error| error.message())?;
        let half = Float::new(2.5).ok_or("no number")?;
        let key = held.add_key(events, half, Lanes::default());
        let key = key.map_err(|error| error.message())?;
        let strip = Strip {
            held: &held,
            track: None,
            key: None,
            head: 0.0,
        };
        // Five seconds on 500 pixels, between the two sides.
        let (width, middle) = (524.0, RULER + LANE / 2.0);
        let mut hand = Hand::default();
        let screen = Point::new(900.0, 900.0);
        let mut press = |at| strip.press(&mut hand, at, screen, width);
        assert!(matches!(
            press(Point::new(265.0, middle)),
            Some(TimeMsg::Key(0, found)) if found == key
        ));
        assert!(matches!(
            press(Point::new(112.0, 4.0)),
            Some(TimeMsg::Head(time)) if time == 1.0
        ));
        assert!(press(Point::new(112.0, 400.0)).is_none());
        let grip = Grip::Key(events, key, None);
        let change = |x| strip.change(grip, Point::new(x, middle), width);
        assert_eq!(change(312.0), Some(Move::To(3.0, None)));
        // Nothing goes past the ends.
        assert_eq!(change(9000.0), Some(Move::To(5.0, None)));
        assert_eq!(change(-50.0), Some(Move::To(0.0, None)));
        Ok(())
    }
}
