//! The bar at the top of the application's windows: the mark, the name and the
//! buttons that minimize, maximize and close. The windows are opened without a
//! frame of the desktop's, which not every desktop draws, so the bar also moves
//! the window and its edges resize it.

use crate::icons::Icon;
use crate::theme;
use iced::widget::{button, column, container, mouse_area, row, space, stack, text};
use iced::window::{self, Direction};
use iced::{Center, Color, Element, Fill, Length, Task, Theme, mouse};

/// How tall the bar is. What opens a window adds it to the height it wants.
pub const HEIGHT: u32 = 36;
/// How wide each of the three buttons is.
pub const BUTTON: u32 = 46;
/// How far inside the window an edge is taken hold of.
const EDGE: u32 = 4;
/// The color of the mark, the one of the application's icon.
const MARK: Color = Color::from_rgb8(0xd4, 0xa8, 0x6a);
/// What the close button turns under the pointer.
const CLOSE: Color = Color::from_rgb8(0xc4, 0x2b, 0x1c);

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Move,
    Resize(Direction),
    Minimize,
    Maximize,
    Close,
}

/// The buttons from left to right, with what each shows and is called.
const BUTTONS: [(Action, Icon, &str); 3] = [
    (Action::Minimize, Icon::Minus, "Minimize"),
    (Action::Maximize, Icon::Square, "Maximize"),
    (Action::Close, Icon::Cross, "Close"),
];

/// Ask the desktop for `action`. Closing is each window's own matter: it may
/// have something to keep first.
pub fn perform<M: Send + 'static>(action: Action) -> Task<M> {
    window::latest().and_then(move |id| match action {
        Action::Move => window::drag(id),
        Action::Resize(direction) => window::drag_resize(id, direction),
        Action::Minimize => window::minimize(id, true),
        Action::Maximize => window::toggle_maximize(id),
        Action::Close => Task::none(),
    })
}

/// `content` under the bar, with the edges that resize the window over both.
/// `button` makes each button, as each window has its own kind of them.
pub fn framed<'a, M: Clone + 'static>(
    title: &'a str,
    content: impl Into<Element<'a, M>>,
    on: fn(Action) -> M,
    button: impl Fn(Action, &'static str, Element<'a, M>) -> Element<'a, M>,
) -> Element<'a, M> {
    let name = row![Icon::Cube.view(MARK), text(title).size(13)]
        .spacing(10)
        .align_y(Center);
    let held = container(name)
        .padding([0, 12])
        .width(Fill)
        .height(Fill)
        .align_y(Center);
    let grip = mouse_area(held)
        .on_press(on(Action::Move))
        .on_double_click(on(Action::Maximize));
    let mut bar = row![grip];
    for (action, icon, said) in BUTTONS {
        let glyph = container(icon.view(theme::colors().text)).center(Fill);
        bar = bar.push(button(action, said, glyph.into()));
    }
    let bar = container(bar)
        .width(Fill)
        .height(HEIGHT)
        .style(|_| theme::surface(theme::colors().title));
    stack![column![bar, content.into()], edges(on)].into()
}

/// A button of the bar has no body until the pointer is over it.
pub fn style(action: Action) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let colors = theme::colors();
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = over.then_some(match action {
            Action::Close => CLOSE,
            _ => colors.raised,
        });
        button::Style {
            background: background.map(Into::into),
            text_color: colors.text,
            ..button::Style::default()
        }
    }
}

/// The strips along the sides and corners that resize the window.
fn edges<'a, M: Clone + 'a>(on: fn(Action) -> M) -> Element<'a, M> {
    let thin = Length::from(EDGE);
    let at = |direction, width, height| edge(on, direction, width, height);
    column![
        row![
            at(Direction::NorthWest, thin, thin),
            at(Direction::North, Fill, thin),
            at(Direction::NorthEast, thin, thin),
        ],
        row![
            at(Direction::West, thin, Fill),
            space().width(Fill),
            at(Direction::East, thin, Fill),
        ]
        .height(Fill),
        row![
            at(Direction::SouthWest, thin, thin),
            at(Direction::South, Fill, thin),
            at(Direction::SouthEast, thin, thin),
        ],
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

fn edge<'a, M: Clone + 'a>(
    on: fn(Action) -> M,
    direction: Direction,
    width: Length,
    height: Length,
) -> Element<'a, M> {
    let pointer = match direction {
        Direction::North | Direction::South => mouse::Interaction::ResizingVertically,
        Direction::East | Direction::West => mouse::Interaction::ResizingHorizontally,
        Direction::NorthEast | Direction::SouthWest => mouse::Interaction::ResizingDiagonallyUp,
        Direction::NorthWest | Direction::SouthEast => mouse::Interaction::ResizingDiagonallyDown,
    };
    mouse_area(space().width(width).height(height))
        .on_press(on(Action::Resize(direction)))
        .interaction(pointer)
        .into()
}
