use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::widget::tree;
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::widget::canvas::{Cache, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Icon {
    Cube,
    File,
    Folder,
    Save,
    Undo,
    Redo,
    Check,
    Play,
    Stop,
    Search,
    Graph,
    Frame,
    Grid,
    Plus,
    Minus,
    Down,
    Layers,
    Code,
    Bug,
    Gear,
    Book,
    Star,
    Square,
    Cross,
}

impl Icon {
    fn lines(self) -> &'static [&'static [(f32, f32)]] {
        match self {
            Self::Star => &[&[
                (12., 3.),
                (14.6, 8.8),
                (21., 9.6),
                (16.3, 14.),
                (17.6, 20.4),
                (12., 17.2),
                (6.4, 20.4),
                (7.7, 14.),
                (3., 9.6),
                (9.4, 8.8),
                (12., 3.),
            ]],
            Self::Cube => &[
                &[
                    (3., 6.),
                    (12., 2.),
                    (21., 6.),
                    (21., 18.),
                    (12., 22.),
                    (3., 18.),
                    (3., 6.),
                ],
                &[(3., 6.), (12., 11.), (21., 6.)],
                &[(12., 11.), (12., 22.)],
            ],
            Self::File => &[
                &[
                    (6., 3.),
                    (15., 3.),
                    (19., 7.),
                    (19., 21.),
                    (6., 21.),
                    (6., 3.),
                ],
                &[(15., 3.), (15., 8.), (19., 8.)],
                &[(9., 12.), (16., 12.)],
                &[(9., 16.), (16., 16.)],
            ],
            Self::Folder => &[&[
                (3., 6.),
                (10., 6.),
                (12., 9.),
                (21., 9.),
                (21., 20.),
                (3., 20.),
                (3., 6.),
            ]],
            Self::Save => &[
                &[
                    (4., 3.),
                    (17., 3.),
                    (20., 6.),
                    (20., 21.),
                    (4., 21.),
                    (4., 3.),
                ],
                &[(8., 3.), (8., 9.), (16., 9.), (16., 3.)],
                &[(8., 21.), (8., 13.), (16., 13.), (16., 21.)],
            ],
            Self::Undo => &[
                &[(9., 5.), (3., 10.), (9., 15.)],
                &[
                    (3., 10.),
                    (15., 10.),
                    (19., 12.),
                    (20., 15.),
                    (19., 18.),
                    (15., 20.),
                ],
            ],
            Self::Redo => &[
                &[(15., 5.), (21., 10.), (15., 15.)],
                &[
                    (21., 10.),
                    (9., 10.),
                    (5., 12.),
                    (4., 15.),
                    (5., 18.),
                    (9., 20.),
                ],
            ],
            Self::Check => &[&[(5., 12.), (9., 16.), (19., 6.)]],
            Self::Play => &[&[(7., 4.), (20., 12.), (7., 20.), (7., 4.)]],
            Self::Stop => &[&[(6., 6.), (18., 6.), (18., 18.), (6., 18.), (6., 6.)]],
            Self::Search => &[
                &[
                    (18., 10.),
                    (17., 6.),
                    (14., 3.),
                    (10., 2.),
                    (6., 3.),
                    (3., 6.),
                    (2., 10.),
                    (3., 14.),
                    (6., 17.),
                    (10., 18.),
                    (14., 17.),
                    (17., 14.),
                    (18., 10.),
                ],
                &[(16., 16.), (21., 21.)],
            ],
            Self::Graph => &[
                &[(5., 5.), (10., 5.), (10., 10.), (5., 10.), (5., 5.)],
                &[(14., 14.), (19., 14.), (19., 19.), (14., 19.), (14., 14.)],
                &[(10., 7.), (16., 7.), (16., 14.)],
                &[(7., 10.), (7., 17.), (14., 17.)],
            ],
            Self::Frame => &[
                &[(3., 9.), (3., 3.), (9., 3.)],
                &[(15., 3.), (21., 3.), (21., 9.)],
                &[(21., 15.), (21., 21.), (15., 21.)],
                &[(9., 21.), (3., 21.), (3., 15.)],
            ],
            Self::Grid => &[
                &[(4., 4.), (9., 4.), (9., 9.), (4., 9.), (4., 4.)],
                &[(15., 4.), (20., 4.), (20., 9.), (15., 9.), (15., 4.)],
                &[(4., 15.), (9., 15.), (9., 20.), (4., 20.), (4., 15.)],
                &[(15., 15.), (20., 15.), (20., 20.), (15., 20.), (15., 15.)],
            ],
            Self::Plus => &[&[(12., 5.), (12., 19.)], &[(5., 12.), (19., 12.)]],
            Self::Minus => &[&[(5., 12.), (19., 12.)]],
            Self::Square => &[&[(5., 5.), (19., 5.), (19., 19.), (5., 19.), (5., 5.)]],
            Self::Cross => &[&[(6., 6.), (18., 18.)], &[(18., 6.), (6., 18.)]],
            Self::Down => &[&[(5., 8.), (12., 15.), (19., 8.)]],
            Self::Layers => &[
                &[(2., 8.), (12., 3.), (22., 8.), (12., 13.), (2., 8.)],
                &[(2., 12.), (12., 17.), (22., 12.)],
                &[(2., 16.), (12., 21.), (22., 16.)],
            ],
            Self::Code => &[
                &[(8., 5.), (2., 12.), (8., 19.)],
                &[(16., 5.), (22., 12.), (16., 19.)],
                &[(14., 3.), (10., 21.)],
            ],
            Self::Bug => &[
                &[(8., 7.), (16., 7.), (16., 19.), (8., 19.), (8., 7.)],
                &[(5., 10.), (8., 10.)],
                &[(16., 10.), (19., 10.)],
                &[(5., 15.), (8., 15.)],
                &[(16., 15.), (19., 15.)],
                &[(9., 7.), (9., 4.)],
                &[(15., 7.), (15., 4.)],
                &[(12., 7.), (12., 19.)],
            ],
            // A wheel of eight teeth around its hub.
            Self::Gear => &[
                &[
                    (18.7, 10.1),
                    (21.4, 10.4),
                    (21.4, 13.6),
                    (18.7, 13.9),
                    (18.1, 15.4),
                    (19.8, 17.5),
                    (17.5, 19.8),
                    (15.4, 18.1),
                    (13.9, 18.7),
                    (13.6, 21.4),
                    (10.4, 21.4),
                    (10.1, 18.7),
                    (8.6, 18.1),
                    (6.5, 19.8),
                    (4.2, 17.5),
                    (5.9, 15.4),
                    (5.3, 13.9),
                    (2.6, 13.6),
                    (2.6, 10.4),
                    (5.3, 10.1),
                    (5.9, 8.6),
                    (4.2, 6.5),
                    (6.5, 4.2),
                    (8.6, 5.9),
                    (10.1, 5.3),
                    (10.4, 2.6),
                    (13.6, 2.6),
                    (13.9, 5.3),
                    (15.4, 5.9),
                    (17.5, 4.2),
                    (19.8, 6.5),
                    (18.1, 8.6),
                    (18.7, 10.1),
                ],
                &[
                    (15., 12.),
                    (14.1, 14.1),
                    (12., 15.),
                    (9.9, 14.1),
                    (9., 12.),
                    (9.9, 9.9),
                    (12., 9.),
                    (14.1, 9.9),
                    (15., 12.),
                ],
            ],
            Self::Book => &[
                &[(3., 5.), (11., 5.), (11., 20.), (3., 20.), (3., 5.)],
                &[(13., 5.), (21., 5.), (21., 20.), (13., 20.), (13., 5.)],
            ],
        }
    }

    pub fn view<M: 'static>(self, color: Color) -> Element<'static, M> {
        Element::new(IconView { icon: self, color })
    }

    /// How far `at` is from the nearest line of the icon, in the units of its lines.
    fn distance(self, at: Point) -> f32 {
        self.lines()
            .iter()
            .flat_map(|line| line.windows(2))
            .filter_map(|ends| match ends {
                &[from, to] => Some(from_segment(at, from, to)),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min)
    }
}

/// How far `at` is from the segment between `from` and `to`.
fn from_segment(at: Point, (ax, ay): (f32, f32), (bx, by): (f32, f32)) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 {
        (((at.x - ax) * dx + (at.y - ay) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (at.x - ax - along * dx).hypot(at.y - ay - along * dy)
}

/// The side of the window's icon; the desktop scales it where it shows it.
const WINDOW_SIDE: u16 = 32;
/// Half the width of a line of the window's icon, in its pixels.
const WINDOW_STROKE: f32 = 1.2;

/// The cube as the window's own icon, from the lines the app draws it with.
pub fn window_icon(color: Color) -> Option<iced::window::Icon> {
    let side = u32::from(WINDOW_SIDE);
    iced::window::icon::from_rgba(window_pixels(color), side, side).ok()
}

/// The pixels of the window's icon, row by row, four bytes each.
fn window_pixels(color: Color) -> Vec<u8> {
    let [red, green, blue, _] = color.into_rgba8();
    let scale = f32::from(WINDOW_SIDE) / 24.0;
    let centre = |pixel: u16| (f32::from(pixel) + 0.5) / scale;
    (0..WINDOW_SIDE)
        .flat_map(|y| (0..WINDOW_SIDE).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let away = Icon::Cube.distance(Point::new(centre(x), centre(y))) * scale;
            // A pixel the edge of a line crosses is covered only in part.
            let covered = (WINDOW_STROKE + 0.5 - away).clamp(0.0, 1.0);
            [red, green, blue, (covered * 255.0).round() as u8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{WINDOW_SIDE, window_icon, window_pixels};
    use iced::Color;

    #[test]
    fn the_window_icon_is_the_cube_on_a_clear_ground() {
        let pixels = window_pixels(Color::WHITE);
        let alpha = |x: u16, y: u16| {
            let at = usize::from(y) * usize::from(WINDOW_SIDE) + usize::from(x);
            pixels.get(at * 4 + 3).copied()
        };
        // A corner is outside the cube; its middle edge runs down the centre.
        assert_eq!(alpha(0, 0), Some(0));
        assert_eq!(alpha(16, 21), Some(255));
        assert!(window_icon(Color::WHITE).is_some());
    }
}

struct IconView {
    icon: Icon,
    color: Color,
}

#[derive(Default)]
struct IconState {
    key: Option<(Icon, Color)>,
    cache: Cache,
}

impl<M> Widget<M, Theme, Renderer> for IconView {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<RefCell<IconState>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(RefCell::new(IconState::default()))
    }

    fn size(&self) -> Size<Length> {
        Size::new(16.into(), 16.into())
    }

    fn layout(
        &mut self,
        _tree: &mut tree::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fixed(16.0), Length::Fixed(16.0))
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
        let mut state = tree.state.downcast_ref::<RefCell<IconState>>().borrow_mut();
        let key = (self.icon, self.color);
        if state.key != Some(key) {
            state.cache.clear();
            state.key = Some(key);
        }
        let bounds = layout.bounds();
        let geometry = state.cache.draw(renderer, bounds.size(), |frame| {
            let path = Path::new(|path| {
                for line in self.icon.lines() {
                    if let Some((first, rest)) = line.split_first() {
                        let point =
                            |(x, y): (f32, f32)| Point::new(x * 16.0 / 24.0, y * 16.0 / 24.0);
                        path.move_to(point(*first));
                        for next in rest {
                            path.line_to(point(*next));
                        }
                    }
                }
            });
            frame.stroke(
                &path,
                Stroke::default().with_width(1.1).with_color(self.color),
            );
        });
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}
