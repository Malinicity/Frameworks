//! The games Run starts on this computer and, once they run, the choice of the
//! one whose session is shown and driven.

use crate::studio::run::{GAMES, Msg};
use crate::studio::view::{action, chip};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, row, text, text_input};
use iced::{Element, Fill};

impl Studio {
    /// One button for each game of the last run; nothing when it had only one.
    /// `stacked` puts the buttons under their name, over the whole column.
    pub(super) fn game_choice(&self, stacked: bool) -> Option<Element<'_, Message>> {
        let games = self.run.games();
        if games.len() < 2 {
            return None;
        }
        let chosen = games.into_iter().map(|game| {
            let label = [&game.number.to_string(), " · ", game.standing].concat();
            let choose = Message::Run(Msg::Game(game.number));
            chip(label, Some(choose), game.selected)
        });
        let stop = self
            .run
            .active_here()
            .then_some(Message::Run(Msg::StopGame));
        let buttons = uniform(chosen).push(action("Stop this game", stop));
        let name = text("Game").size(12);
        Some(if stacked {
            column![name, buttons.fill()].spacing(4).into()
        } else {
            row![name, buttons]
                .spacing(6)
                .align_y(iced::alignment::Vertical::Center)
                .into()
        })
    }

    /// What the next Run starts: each game with the arguments it is given.
    pub(super) fn launch_list(&self) -> Element<'_, Message> {
        let launches = &self.run.launches;
        let mut body = column![text("Games on this computer").size(13)].spacing(6);
        for (at, written) in launches.iter().enumerate() {
            let input = text_input("Arguments, such as --server", written)
                .on_input(move |typed| Message::Run(Msg::Arguments(at, typed)))
                .padding([4, 8])
                .size(12);
            let number = text(["Game ", &(at + 1).to_string()].concat()).size(12);
            let mut line = row![
                number.width(56),
                crate::access::field("Arguments of a game", input)
            ]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center);
            if launches.len() > 1 {
                let remove = Message::Run(Msg::RemoveGame(at));
                line = line.push(chip("Remove", Some(remove), false));
            }
            body = body.push(line);
        }
        let more = (launches.len() < GAMES).then_some(Message::Run(Msg::AddGame));
        body = body.push(action("Add a game", more).width(Fill));
        body.push(
            text("Each game has its own debugger session. Its arguments follow -- and take effect at the next Run.")
                .size(12)
                .color(theme::colors().muted),
        )
        .into()
    }
}
