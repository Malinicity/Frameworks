//! Every command the menus offer, found by typing part of its name, and the
//! keys that run them.

use super::{Command, Entry, Submenu, entries, subentries};
use crate::studio::{Menu, Studio};

#[cfg(test)]
mod tests;

const MENUS: [(&str, Menu); 9] = [
    ("File", Menu::File),
    ("Edit", Menu::Edit),
    ("Graph", Menu::Graph),
    ("Refactor", Menu::Refactor),
    ("Build", Menu::Build),
    ("Debug", Menu::Debug),
    ("View", Menu::View),
    ("Tools", Menu::Tools),
    ("Help", Menu::Help),
];

/// One entry of a menu that does something.
#[derive(Clone, Copy)]
pub struct Listed {
    pub menu: &'static str,
    pub label: &'static str,
    pub keys: &'static str,
    pub command: Command,
}

fn gather(menu: &'static str, held: &'static [Entry], out: &mut Vec<Listed>) {
    for entry in held {
        match *entry {
            Entry::Action(label, keys, Some(command)) => {
                // One that stands in two menus is listed once.
                if !out.iter().any(|listed| listed.label == label) {
                    out.push(Listed {
                        menu,
                        label,
                        keys,
                        command,
                    });
                }
            }
            Entry::Group(_, submenu) => gather(menu, under(submenu), out),
            Entry::Action(_, _, None) | Entry::Divider => {}
        }
    }
}

fn under(submenu: Submenu) -> &'static [Entry] {
    subentries(submenu)
}

fn listed() -> Vec<Listed> {
    let mut out = Vec::new();
    for (name, menu) in MENUS {
        gather(name, entries(menu), &mut out);
    }
    out
}

impl Studio {
    /// The commands that can be done now and whose menu and name hold every
    /// word of `query`.
    pub(in crate::studio) fn commands(&self, query: &str) -> Vec<Listed> {
        let query = query.to_lowercase();
        let mut found = listed();
        found.retain(|held| {
            let name = [held.menu, " ", held.label].concat().to_lowercase();
            query.split_whitespace().all(|word| name.contains(word))
                && held.command.message(self).is_some()
        });
        found
    }
}

/// Each command that has keys, a line each.
pub(in crate::studio) fn shortcuts() -> String {
    let mut out = String::new();
    for held in listed().iter().filter(|held| !held.keys.is_empty()) {
        let name = held.label.trim_end_matches('…');
        out.extend([held.keys, "  —  ", held.menu, " · ", name, "\n"]);
    }
    out
}
