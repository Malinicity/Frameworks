//! What the engine offers for what is typed in the palette.

use super::{catalog_item, section};
use crate::icons::Icon;
use crate::storage::preferences::Favorite;
use crate::studio::reference::{Msg, Pick};
use crate::studio::view::icon_action;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, space, text, tooltip};
use iced::{Element, Fill};

/// How much of the help of an entry its tip shows.
const TIP: usize = 320;
const TIP_WIDTH: f32 = 320.0;

/// `content` with the beginning of `help` beside it while it is pointed at.
pub(super) fn explained<'a>(
    content: impl Into<Element<'a, Message>>,
    help: &'a str,
) -> Element<'a, Message> {
    if help.is_empty() {
        return content.into();
    }
    let end = help.char_indices().nth(TIP).map(|(at, _)| at);
    let shown = end.and_then(|at| help.get(..at)).map_or(help, |cut| cut);
    let tip = container(text(shown).size(11)).padding(8).width(TIP_WIDTH);
    tooltip(content, tip.style(theme::popup), tooltip::Position::Left).into()
}

/// The room of the star, which entries without one keep so that all end alike.
const STAR: f32 = 32.0;

/// `item` with the star that keeps it at hand.
pub(super) fn starred<'a>(
    item: impl Into<Element<'a, Message>>,
    entry: Favorite,
    kept: bool,
) -> Element<'a, Message> {
    let toggle = Some(Message::Reference(Msg::Favorite(entry)));
    let star = icon_action(Icon::Star, "", toggle, kept, false).width(STAR);
    row![item.into(), star]
        .spacing(2)
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

/// `item` that no star keeps, as wide as those that have one.
pub(super) fn unstarred<'a>(item: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![item.into(), space::horizontal().width(STAR)]
        .spacing(2)
        .into()
}

impl Studio {
    pub(super) fn engine_catalog(&self, add: bool) -> Element<'_, Message> {
        let state = &self.reference;
        let mut items = column![section(state.told())].spacing(4);
        if state.busy() {
            let cancel = Some(Message::Reference(Msg::Cancel));
            items = items.push(row![
                space::horizontal(),
                crate::studio::view::action("Cancel", cancel)
            ]);
        }
        if let Some(error) = &state.failed {
            items = items.push(text(error).size(11).color(theme::colors().red));
        }
        if let Some(trouble) = state.held().and_then(|held| held.reading.trouble()) {
            items = items.push(text(trouble).size(11).color(theme::colors().red));
        }
        for (at, pick) in state.picks.iter().enumerate() {
            let Pick {
                label, owner, help, ..
            } = pick;
            let usable = add && pick.is_usable();
            let chosen = usable.then_some(Message::Reference(Msg::Pick(at)));
            let item = catalog_item(label.clone(), owner.clone(), chosen);
            let kept = self.prefs.favorites.contains(&pick.favorite());
            items = items.push(starred(explained(item, help), pick.favorite(), kept));
        }
        if state.held().is_some() && self.search.trim().is_empty() {
            items = items.push(
                text("Type above to search every member of the engine")
                    .size(11)
                    .width(Fill)
                    .color(theme::colors().muted),
            );
        }
        items.into()
    }
}
