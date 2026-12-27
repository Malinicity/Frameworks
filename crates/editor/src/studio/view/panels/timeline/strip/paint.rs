//! Drawing the tracks of a timeline over its seconds.

use super::super::curve::{Scale, hue, slopes};
use super::super::short;
use super::{RULER, SIDE, Strip};
use crate::studio::contents::{Move, lane, moved};
use crate::theme;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{Color, Pixels, Point, Renderer, Size};
use visual::semantic::{Track, TrackSort};

/// The least pixels between two lines of the ruler.
const APART: f64 = 64.0;
const DOT: f32 = 4.5;

/// How far a key reaches from its place. The chosen one is larger, so that it
/// does not rest on color alone.
fn reach(chosen: bool) -> f32 {
    if chosen { DOT + 1.5 } else { DOT }
}

/// Half the height of the band of a track of colors.
const BAND: f32 = 5.0;

/// The seconds between two lines of the ruler.
fn pace(second: f64) -> f64 {
    let mut pace = 0.001;
    for step in [2.0, 2.5, 2.0].into_iter().cycle().take(24) {
        if pace * second >= APART {
            break;
        }
        pace *= step;
    }
    pace
}

fn label(frame: &mut Frame, content: String, position: Point, color: Color) {
    frame.fill_text(canvas::Text {
        content,
        position,
        color,
        size: Pixels(10.0),
        ..Default::default()
    });
}

fn diamond(frame: &mut Frame, at: Point, chosen: bool) {
    let colors = theme::colors();
    let half = reach(chosen) + 1.5;
    let shape = Path::new(|path| {
        path.move_to(Point::new(at.x, at.y - half));
        path.line_to(Point::new(at.x + half, at.y));
        path.line_to(Point::new(at.x, at.y + half));
        path.line_to(Point::new(at.x - half, at.y));
        path.close();
    });
    let fill = if chosen { colors.accent } else { colors.text };
    frame.fill(&shape, fill);
    frame.stroke(&shape, Stroke::default().with_color(colors.canvas));
}

impl Strip<'_> {
    /// Everything, with the key that is dragged where it would be left.
    pub(super) fn paint(
        &self,
        dragged: Option<(u8, u32, Move)>,
        renderer: &Renderer,
        size: Size,
    ) -> Geometry {
        let colors = theme::colors();
        let width = size.width;
        let mut frame = Frame::new(renderer, size);
        self.ruler(&mut frame, size);
        for (track, top, height) in self.lanes() {
            let line = Size::new(width, 1.0);
            let place = Point::new(0.0, top + height - 1.0);
            frame.fill_rectangle(place, line, colors.major_grid);
            let here = dragged.filter(|(of, ..)| *of == track.id);
            let preview = here.and_then(|(_, key, change)| {
                let mut track = track.clone();
                moved(&mut track, key, change).ok().map(|()| track)
            });
            // Its height keeps meaning what it meant when the drag began.
            let scale = self.scale(track, top, height);
            let shown = match &preview {
                Some(preview) => preview,
                None => track,
            };
            match scale {
                Some(scale) => {
                    for (value, y) in [(scale.high, top + 1.0), (scale.low, top + height - 13.0)] {
                        label(
                            &mut frame,
                            short(value),
                            Point::new(SIDE + 4.0, y),
                            colors.muted,
                        );
                    }
                    self.curves(&mut frame, shown, scale, width);
                    self.dots(&mut frame, shown, scale, width);
                }
                None => self.closed(&mut frame, shown, top + height / 2.0, width),
            }
        }
        let x = self.x(self.head.min(self.held.length.get()), width).round();
        let line = Size::new(1.0, size.height);
        frame.fill_rectangle(Point::new(x, 0.0), line, colors.accent);
        let mark = Path::new(|path| {
            path.move_to(Point::new(x - 5.0, RULER - 9.0));
            path.line_to(Point::new(x + 6.0, RULER - 9.0));
            path.line_to(Point::new(x + 0.5, RULER));
            path.close();
        });
        frame.fill(&mark, colors.accent);
        frame.into_geometry()
    }

    fn ruler(&self, frame: &mut Frame, size: Size) {
        let colors = theme::colors();
        let width = size.width;
        frame.fill_rectangle(Point::ORIGIN, Size::new(width, RULER), colors.tab);
        let length = self.held.length.get();
        let pace = pace(self.second(width));
        for at in 0..=1000_u32 {
            let at = f64::from(at) * pace;
            if at > length + pace * 0.01 {
                break;
            }
            let x = self.x(at, width).round();
            let line = Size::new(1.0, size.height);
            frame.fill_rectangle(Point::new(x, RULER), line, colors.grid);
            // The last one has no room after its line.
            let room = if width - x < 30.0 { -18.0 } else { 4.0 };
            label(frame, short(at), Point::new(x + room, 5.0), colors.muted);
        }
        for edge in [0.0, length] {
            let x = self.x(edge, width).round();
            let line = Size::new(1.0, size.height);
            frame.fill_rectangle(Point::new(x, 0.0), line, colors.major_grid);
        }
    }

    fn curves(&self, frame: &mut Frame, track: &Track, scale: Scale, width: f32) {
        let second = self.second(width);
        let (from, to) = (SIDE, self.x(self.held.length.get(), width));
        for part in 0..track.sort.lanes() {
            let line = Path::new(|path| {
                let mut x = from;
                loop {
                    let values = track.at(f64::from(x - SIDE) / second);
                    let value = values.get(part).map_or(0.0, |held| *held);
                    let at = Point::new(x, scale.y(value));
                    if x <= from {
                        path.move_to(at);
                    } else {
                        path.line_to(at);
                    }
                    if x >= to {
                        break;
                    }
                    x = (x + 2.0).min(to);
                }
            });
            let stroke = Stroke::default().with_width(1.5);
            frame.stroke(&line, stroke.with_color(hue(track.sort, part)));
        }
    }

    /// The keys of an open track, and the handles of the chosen one.
    fn dots(&self, frame: &mut Frame, track: &Track, scale: Scale, width: f32) {
        let colors = theme::colors();
        let second = self.second(width);
        for key in &track.keys {
            let x = self.x(key.time.get(), width);
            let chosen = self.key == Some(key.id);
            for part in 0..track.sort.lanes() {
                let at = Point::new(x, scale.y(lane(&key.value, part)));
                if let Some((arrive, leave)) = slopes(key, part).filter(|_| chosen) {
                    let before = scale.handle(arrive, second);
                    let after = scale.handle(leave, second);
                    for end in [
                        Point::new(x + after.0, at.y + after.1),
                        Point::new(x - before.0, at.y - before.1),
                    ] {
                        let stroke = Stroke::default().with_color(colors.muted);
                        frame.stroke(&Path::line(at, end), stroke);
                        frame.fill(&Path::circle(end, DOT - 1.0), colors.muted);
                    }
                }
                let fill = if chosen {
                    colors.accent
                } else {
                    hue(track.sort, part)
                };
                frame.fill(&Path::circle(at, reach(chosen)), fill);
                let rim = Stroke::default().with_color(colors.canvas);
                frame.stroke(&Path::circle(at, reach(chosen)), rim);
            }
        }
    }

    /// A track that is not open: where its keys are, and its colors.
    fn closed(&self, frame: &mut Frame, track: &Track, middle: f32, width: f32) {
        let second = self.second(width);
        let ends = track.keys.first().zip(track.keys.last());
        if let Some((first, last)) = ends.filter(|_| track.sort != TrackSort::Event) {
            let from = self.x(first.time.get(), width);
            let to = self.x(last.time.get(), width);
            if track.sort == TrackSort::Color {
                let mut x = from;
                while x < to {
                    let parts = track.at(f64::from(x - SIDE) / second);
                    let [r, g, b, a] = parts.map(|part| part.clamp(0.0, 1.0) as f32);
                    let wide = Size::new(3.0_f32.min(to - x), 2.0 * BAND);
                    let color = Color::from_rgba(r, g, b, a);
                    frame.fill_rectangle(Point::new(x, middle - BAND), wide, color);
                    x += 3.0;
                }
            } else {
                let place = Point::new(from, middle - 0.5);
                frame.fill_rectangle(place, Size::new(to - from, 1.0), hue(track.sort, 0));
            }
        }
        for key in &track.keys {
            let at = Point::new(self.x(key.time.get(), width), middle);
            let chosen = self.track == Some(track.id) && self.key == Some(key.id);
            diamond(frame, at, chosen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::reach;

    #[test]
    fn a_chosen_key_is_drawn_larger() {
        assert!(reach(true) >= reach(false) + 1.0);
    }
}
