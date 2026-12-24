//! The instances of the run: those that reached a breakpoint and those the
//! game says ran, each by its class, the document that declares it, its
//! identity and the run it is of. With several games, each also says the game
//! it is of and the arguments that game was started with.

use super::INSTANCES;
use super::peers::Told;
use crate::studio::Studio;
use compiler::Instanced;
use debugger::Lived;

/// What is known of one instance.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Known {
    /// Its class and the document that declares it; none until the game says.
    class: Option<(String, u128)>,
    pub(super) freed: bool,
}

/// One instance of one game, as a row of the picker.
#[derive(Debug, Eq, PartialEq)]
pub(in crate::studio) struct Listed {
    pub game: u32,
    pub instance: u64,
    pub name: String,
    /// Whether its game stops for it alone.
    pub chosen: bool,
}

impl super::State {
    pub(super) fn saw(&mut self, instance: u64) {
        if !self.instances.contains(&instance) {
            if self.instances.len() == INSTANCES {
                let dropped = self.instances.remove(0);
                self.known.remove(&dropped);
            }
            self.instances.push(instance);
        }
    }

    /// Take what the game says of the instances that ran; `classes` are those
    /// of the program that runs.
    pub(super) fn lived(&mut self, classes: &[Instanced], lived: &[Lived]) {
        for held in lived {
            self.saw(held.instance);
            let found = usize::try_from(held.class).ok();
            let class = found.and_then(|at| classes.get(at));
            let known = Known {
                class: class.map(|class| (class.name.clone(), class.document)),
                freed: !held.alive,
            };
            self.known.insert(held.instance, known);
        }
    }

    /// Whether the game said `instance` is freed.
    pub(in crate::studio) fn freed(&self, instance: u64) -> bool {
        self.known.get(&instance).is_some_and(|held| held.freed)
    }
}

impl Studio {
    /// A class with the document that declares it.
    pub(in crate::studio) fn class_name(&self, class: &str, document: u128) -> String {
        let found = self.known_document(document);
        let document = found.map_or("unopened document", |(name, _)| name);
        [class, " · ", document].concat()
    }

    /// The row that stands for `instance` of the selected game.
    pub(in crate::studio) fn instance_name(&self, instance: u64) -> String {
        self.row_of(&self.run.told_here(), instance)
    }

    fn row_of(&self, game: &Told<'_>, instance: u64) -> String {
        let known = game.known.get(&instance);
        let class = known.and_then(|held| held.class.as_ref());
        let mut said = match class {
            Some((class, document)) => self.class_name(class, *document),
            None => String::from("Class not told"),
        };
        for part in [
            " · #",
            &instance.to_string(),
            " · run ",
            &self.run.runs.to_string(),
        ] {
            said.push_str(part);
        }
        if self.run.several() {
            said.push_str(" · game ");
            said.push_str(&game.number.to_string());
            if !game.arguments.is_empty() {
                said.push_str(" (");
                said.push_str(game.arguments);
                said.push(')');
            }
        }
        if known.is_some_and(|held| held.freed) {
            said.push_str(" · freed");
        }
        said
    }

    /// The instances of every game of the run that the filter asks for: `#`
    /// and a number is that identity alone; any other text is what their row
    /// holds, in any case, such as a class, a game or its arguments.
    pub(in crate::studio) fn listed_instances(&self) -> Vec<Listed> {
        let wanted = self.run.filter.trim().to_lowercase();
        let identity = wanted.strip_prefix('#');
        let identity = identity.and_then(|number| number.parse::<u64>().ok());
        let mut listed = Vec::new();
        for game in self.run.told_by_games() {
            for &instance in game.instances {
                let name = self.row_of(&game, instance);
                let asked = match identity {
                    Some(identity) => identity == instance,
                    None => name.to_lowercase().contains(&wanted),
                };
                if asked {
                    listed.push(Listed {
                        game: game.number,
                        instance,
                        name,
                        chosen: game.only == Some(instance),
                    });
                }
            }
        }
        listed
    }
}
