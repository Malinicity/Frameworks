//! Operating the menu bar from the keyboard: Ctrl+M opens it, arrows move,
//! Enter activates and Escape closes.

use super::{Entry, entries};
use crate::graph::Direction;
use crate::studio::navigate::Nav;
use crate::studio::{DockTab, Menu, Message, Studio};
use iced::Task;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuKey {
    Open,
    Move(Direction),
    Activate,
}

fn reachable(studio: &Studio, entry: &Entry) -> bool {
    matches!(entry, Entry::Group(..))
        || entry
            .command()
            .and_then(|command| command.message(studio))
            .is_some()
}

impl Studio {
    fn open_entries(&self) -> Option<Cow<'static, [Entry]>> {
        match self.submenu {
            Some(submenu) => Some(self.nested(submenu)),
            None => self.menu.map(|menu| Cow::Borrowed(entries(menu))),
        }
    }

    fn step_menu_cursor(&mut self, reverse: bool) {
        let Some(list) = self.open_entries() else {
            return;
        };
        let count = list.len();
        let mut index = match (self.menu_cursor, reverse) {
            (Some(index), _) => index,
            (None, false) => count.saturating_sub(1),
            (None, true) => 0,
        };
        for _ in 0..count {
            index = if reverse {
                match index.checked_sub(1) {
                    Some(previous) => previous,
                    None => count.saturating_sub(1),
                }
            } else if index.saturating_add(1) >= count {
                0
            } else {
                index.saturating_add(1)
            };
            if list.get(index).is_some_and(|entry| reachable(self, entry)) {
                self.menu_cursor = Some(index);
                return;
            }
        }
        self.menu_cursor = None;
    }

    fn show_menu(&mut self, menu: Menu) {
        self.context = None;
        self.offer = None;
        self.given = None;
        self.menu = Some(menu);
        self.submenu = None;
        self.menu_cursor = None;
        self.step_menu_cursor(false);
    }

    fn cursor_entry(&self) -> Option<Entry> {
        self.open_entries()?.get(self.menu_cursor?).copied()
    }

    fn neighbour_menu(&mut self, reverse: bool) {
        let Some(current) = self.menu else {
            return;
        };
        let all = Menu::ALL;
        let Some(index) = all.iter().position(|menu| *menu == current) else {
            return;
        };
        let count = all.len();
        let offset = if reverse { count.saturating_sub(1) } else { 1 };
        let next = index.saturating_add(offset).checked_rem(count);
        if let Some(menu) = next.and_then(|next| all.get(next)) {
            self.show_menu(*menu);
        }
    }

    pub(in crate::studio) fn menu_key(&mut self, key: MenuKey) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        if key == MenuKey::Open {
            if self.menu.is_some() {
                self.menu = None;
                self.submenu = None;
                self.menu_cursor = None;
            } else {
                self.show_menu(Menu::File);
            }
            return Task::none();
        }
        if self.menu.is_none() {
            let searching = self.dock == DockTab::Search && self.diagnostics;
            if let (true, MenuKey::Move(way @ (Direction::Up | Direction::Down))) = (searching, key)
            {
                return self.update(Message::Nav(Nav::Step(way == Direction::Up)));
            }
            return Task::none();
        }
        match key {
            MenuKey::Move(Direction::Up) => self.step_menu_cursor(true),
            MenuKey::Move(Direction::Down) => self.step_menu_cursor(false),
            MenuKey::Move(Direction::Left) => match self.submenu.take() {
                Some(_) => {
                    self.menu_cursor = None;
                    self.step_menu_cursor(false);
                }
                None => self.neighbour_menu(true),
            },
            MenuKey::Move(Direction::Right) => match self.cursor_entry() {
                Some(Entry::Group(_, submenu)) => {
                    self.submenu = Some(submenu);
                    self.menu_cursor = None;
                    self.step_menu_cursor(false);
                }
                _ => self.neighbour_menu(false),
            },
            MenuKey::Activate => match self.cursor_entry() {
                Some(Entry::Group(_, submenu)) => {
                    self.submenu = Some(submenu);
                    self.menu_cursor = None;
                    self.step_menu_cursor(false);
                }
                entry => {
                    let message = entry
                        .and_then(Entry::command)
                        .and_then(|command| command.message(self));
                    if let Some(message) = message {
                        self.menu = None;
                        self.submenu = None;
                        self.menu_cursor = None;
                        return self.update(message);
                    }
                }
            },
            MenuKey::Open => {}
        }
        self.follow_cursor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::build::tests::gates::tooled;
    use crate::studio::build::tools::Kit;
    use crate::studio::files::{Action, Dialog, FileCommand as F, Files};
    use crate::studio::menu::Submenu;

    fn studio() -> Result<Studio, visual::graph::GraphError> {
        let mut studio = Studio::new()?;
        studio.files = Files::new(None, None);
        Ok(studio)
    }

    fn press(studio: &mut Studio, key: MenuKey) {
        drop(studio.update(Message::MenuKey(key)));
    }

    #[test]
    fn opening_lands_on_the_first_available_entry_and_toggles_closed()
    -> Result<(), visual::graph::GraphError> {
        let mut studio = studio()?;
        press(&mut studio, MenuKey::Open);
        assert_eq!(studio.menu, Some(Menu::File));
        assert_eq!(studio.menu_cursor, Some(0));
        press(&mut studio, MenuKey::Open);
        assert_eq!(studio.menu, None);
        Ok(())
    }

    #[test]
    fn arrows_skip_unavailable_entries_and_cross_menus() -> Result<(), visual::graph::GraphError> {
        let mut studio = studio()?;
        press(&mut studio, MenuKey::Open);
        for _ in 0..40 {
            press(&mut studio, MenuKey::Move(Direction::Down));
            let entry = studio.cursor_entry();
            assert!(entry.is_some_and(|entry| reachable(&studio, &entry)));
        }
        press(&mut studio, MenuKey::Move(Direction::Left));
        assert_eq!(studio.menu, Some(Menu::Help));
        Ok(())
    }

    #[test]
    fn enter_activates_the_entry_under_the_cursor() -> Result<(), visual::graph::GraphError> {
        let mut studio = studio()?;
        let before = studio.workspace.documents().len();
        press(&mut studio, MenuKey::Open);
        // Past New Project, which asks where before it makes anything.
        press(&mut studio, MenuKey::Move(Direction::Down));
        drop(studio.update(Message::File(Action::Default)));
        assert_eq!(studio.menu, None);
        assert_eq!(studio.workspace.documents().len(), before + 1);
        Ok(())
    }

    #[test]
    fn a_submenu_opens_to_the_right_and_closes_to_the_left() -> Result<(), visual::graph::GraphError>
    {
        let mut studio = studio()?;
        press(&mut studio, MenuKey::Open);
        press(&mut studio, MenuKey::Move(Direction::Right));
        press(&mut studio, MenuKey::Move(Direction::Right));
        assert_eq!(studio.menu, Some(Menu::Graph));
        for _ in 0..24 {
            if matches!(studio.cursor_entry(), Some(Entry::Group("Graphs", _))) {
                break;
            }
            press(&mut studio, MenuKey::Move(Direction::Down));
        }
        press(&mut studio, MenuKey::Move(Direction::Right));
        assert!(studio.submenu.is_some());
        press(&mut studio, MenuKey::Move(Direction::Left));
        assert!(studio.submenu.is_none());
        assert_eq!(studio.menu, Some(Menu::Graph));
        Ok(())
    }

    #[test]
    fn run_tool_lists_the_tools_of_the_last_build_and_enter_opens_one()
    -> Result<(), Box<dyn std::error::Error>> {
        let scratch = crate::storage::tests::Scratch::named("run-tool")?;
        std::fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        let mut studio = studio().map_err(|error| error.message())?;
        studio.choose_project(Some(scratch.path().to_path_buf()));
        assert!(matches!(
            *studio.nested(Submenu::RunTool),
            [Entry::Action("Build the project to list its tools", None)]
        ));
        tooled(&mut studio, scratch.path(), &scratch.file("store"))?;
        assert!(matches!(
            *studio.nested(Submenu::RunTool),
            [Entry::Action("The last build has no tools", None)]
        ));
        let product = studio.build.product.as_mut().ok_or("no product")?;
        let Kit::Built(_, generated) = &mut product.tools else {
            return Err("no tools".into());
        };
        std::sync::Arc::make_mut(generated).offered = Vec::from([compiler::Tool {
            class: String::from("Level"),
            function: String::from("move_all"),
            params: Vec::new(),
        }]);

        drop(studio.update(Message::Menu(Menu::Tools)));
        for _ in 0..12 {
            if matches!(studio.cursor_entry(), Some(Entry::Group("Run Tool", _))) {
                break;
            }
            press(&mut studio, MenuKey::Move(Direction::Down));
        }
        press(&mut studio, MenuKey::Move(Direction::Right));
        assert!(matches!(studio.cursor_entry(), Some(Entry::Tool(0))));
        // A list longer than the window scrolls, and the row under the cursor is brought in.
        let moved = studio.menu_key(MenuKey::Move(Direction::Down));
        assert!(moved.units() > 0);
        press(&mut studio, MenuKey::Activate);
        assert_eq!((studio.menu, studio.submenu), (None, None));
        let Some(Dialog::ResourceTools(form)) = &studio.files.dialog else {
            return Err("no dialog".into());
        };
        let run = form.run.as_ref().ok_or("no tool")?;
        assert_eq!((run.label.as_str(), &run.on), ("Move all", &None));
        Ok(())
    }

    #[test]
    fn menu_keys_do_nothing_while_a_dialog_owns_the_keyboard()
    -> Result<(), visual::graph::GraphError> {
        let mut studio = studio()?;
        drop(studio.update(Message::File(Action::Command(F::Recent))));
        press(&mut studio, MenuKey::Open);
        assert_eq!(studio.menu, None);
        Ok(())
    }
}
