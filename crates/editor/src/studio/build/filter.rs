//! Which lines the Output panel lists. Only the listing is affected: what is
//! counted and what marks the nodes is every line.

use super::Line;
use builder::Level;

/// How many lines of each level the Output panel lists. It makes a row of
/// each, and fixing the first ones brings the rest.
const LISTED: usize = 128;

/// The lines the panel lists, in their order, and how many of the levels that
/// are not turned off it leaves out.
pub(in crate::studio) fn listed(
    lines: &[Line],
    filter: Filter,
) -> (impl Iterator<Item = &Line>, usize) {
    let kept = move |line: &&Line| filter.shows(Group::of(line.level));
    let listed = |level| {
        let held = lines.iter().filter(kept);
        held.filter(|line| line.level == level).count()
    };
    let levels = [Level::Error, Level::Warning, Level::Note, Level::Help];
    let left = levels.map(|level| listed(level).saturating_sub(LISTED));
    let mut taken = [0; 4];
    let shown = lines.iter().filter(kept).filter(move |line| {
        let [errors, warnings, notes, helps] = &mut taken;
        let held = match line.level {
            Level::Error => errors,
            Level::Warning => warnings,
            Level::Note => notes,
            Level::Help => helps,
        };
        *held += 1;
        *held <= LISTED
    });
    (shown, left.into_iter().sum())
}

/// Levels that are listed or left out together.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Group {
    Errors,
    Warnings,
    /// Notes, helps and what the running game prints.
    Notes,
}

impl Group {
    pub(in crate::studio) const ALL: [Self; 3] = [Self::Errors, Self::Warnings, Self::Notes];

    pub(in crate::studio) const fn of(level: Level) -> Self {
        match level {
            Level::Error => Self::Errors,
            Level::Warning => Self::Warnings,
            Level::Note | Level::Help => Self::Notes,
        }
    }

    pub(in crate::studio) const fn label(self) -> &'static str {
        match self {
            Self::Errors => "Errors",
            Self::Warnings => "Warnings",
            Self::Notes => "Notes",
        }
    }
}

/// What is left out; nothing to begin with.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::studio) struct Filter {
    errors: bool,
    warnings: bool,
    notes: bool,
}

impl Filter {
    pub(in crate::studio) const fn shows(self, group: Group) -> bool {
        !match group {
            Group::Errors => self.errors,
            Group::Warnings => self.warnings,
            Group::Notes => self.notes,
        }
    }

    pub(super) fn toggle(&mut self, group: Group) {
        let hidden = match group {
            Group::Errors => &mut self.errors,
            Group::Warnings => &mut self.warnings,
            Group::Notes => &mut self.notes,
        };
        *hidden = !*hidden;
    }
}

#[cfg(test)]
mod tests {
    use super::Group;
    use crate::studio::build::{Line, Msg, listed};
    use crate::studio::{Message, Studio};
    use builder::Level;
    use visual::graph::GraphError;

    #[test]
    fn a_level_that_is_turned_off_is_not_listed_until_it_is_turned_on_again()
    -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let levels = [Level::Error, Level::Warning, Level::Note, Level::Help];
        studio.build.lines = levels
            .map(|level| Line {
                level,
                text: String::new(),
                target: None,
            })
            .into();
        let shown = |studio: &Studio| {
            let (shown, _) = listed(&studio.build.lines, studio.build.filter);
            shown.map(|line| line.level).collect::<Vec<_>>()
        };
        let toggle = |studio: &mut Studio, group| {
            drop(studio.update(Message::Build(Msg::Show(group))));
        };
        assert_eq!(shown(&studio), levels);
        toggle(&mut studio, Group::Notes);
        assert_eq!(shown(&studio), [Level::Error, Level::Warning]);
        toggle(&mut studio, Group::Errors);
        assert_eq!(shown(&studio), [Level::Warning]);
        toggle(&mut studio, Group::Notes);
        toggle(&mut studio, Group::Errors);
        assert_eq!(shown(&studio), levels);
        assert_eq!(studio.build.lines.len(), 4, "nothing is thrown away");
        Ok(())
    }
}
