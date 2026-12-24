//! The instances of the run: those that reached a breakpoint and those the
//! game says ran, each by its class, the document that declares it, its
//! identity and the run it is of.

use super::INSTANCES;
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
    /// The row of the picker that stands for `instance`.
    pub(in crate::studio) fn instance_name(&self, instance: u64) -> String {
        let known = self.run.known.get(&instance);
        let class = known.and_then(|held| held.class.as_ref());
        let mut said = match class {
            Some((class, document)) => {
                let mut open = self.workspace.documents().iter();
                let found = open.find(|held| held.id().number() == *document);
                let document = found.map_or("unopened document", |held| held.name());
                [class, " · ", document].concat()
            }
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
            said.push_str(&self.run.number.to_string());
        }
        if self.run.freed(instance) {
            said.push_str(" · freed");
        }
        said
    }

    /// The instances whose row holds what the filter says, in any case.
    pub(in crate::studio) fn listed_instances(&self) -> Vec<u64> {
        let wanted = self.run.filter.trim().to_lowercase();
        let held = self.run.instances.iter().copied();
        held.filter(|instance| {
            let row = self.instance_name(*instance);
            wanted.is_empty() || row.to_lowercase().contains(&wanted)
        })
        .collect()
    }
}
