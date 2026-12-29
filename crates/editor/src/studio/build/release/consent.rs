//! The changes the scenes need for a new library: how they are listed, and
//! what answers for them without a window.

use builder::{Migration, Use};
use compiler::Fnv;

/// What was said about those changes before being asked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Consent {
    /// Nothing: they are listed and refused.
    Unasked,
    /// Yes to whatever they are: the flag a person types on the command line.
    Any,
    /// Yes to the list a refusal showed, named by its digest, and to no other.
    Listed(String),
}

impl Consent {
    pub(super) fn covers(&self, made: &Migration) -> bool {
        match self {
            Self::Unasked => false,
            Self::Any => true,
            Self::Listed(seen) => *seen == digest(&made.uses),
        }
    }
}

const SCENES_BROKEN: &str = "Scenes of the project use something this library changes. Build the project in the editor, which shows what would change and asks, or pass --accept-changes to make those changes. They are:";
const UNSEEN: &str = "Some files that may use what this library changes could not be read, so nothing is changed. Fix them and build again. These are:";
const DIGEST: &str = "\nThe digest of this list is ";

/// What tells one list of changes from another.
fn digest(uses: &[Use]) -> String {
    let mut rows: Vec<_> = uses
        .iter()
        .map(|held| {
            let proposed = held.proposed.as_deref();
            let lost = if proposed.is_some() { "to" } else { "lost" };
            let proposed = proposed.map_or("", |held| held);
            [held.file.as_str(), &held.place, &held.held, lost, proposed]
        })
        .collect();
    rows.sort_unstable();
    let mut sum = Fnv::new();
    for word in rows.iter().flatten() {
        sum.field(word.as_bytes());
    }
    sum.finish().to_string()
}

/// One change: where it is, what it says now and what it would say.
pub(super) fn stated(held: &Use) -> String {
    let now = match &held.proposed {
        Some(now) => [" → ", now].concat(),
        None => String::from(" → removed"),
    };
    [&held.file, " · ", &held.place, " · ", &held.held, &now].concat()
}

/// Why nothing was published, with what stands in the way.
pub(super) fn refusal(made: &Migration) -> String {
    let why = if made.blocked() {
        UNSEEN
    } else {
        SCENES_BROKEN
    };
    let mut text = String::from(why);
    for held in &made.uses {
        text.extend(["\n", &stated(held)]);
    }
    let others = [("Named in ", &made.mentions), ("Not read: ", &made.unread)];
    for (title, held) in others {
        for line in held {
            text.extend(["\n", title, line]);
        }
    }
    if !made.blocked() {
        text.extend([DIGEST, &digest(&made.uses)]);
    }
    text
}

/// The digest of the list a [`refusal`] shows, when it is one that can be accepted.
pub(crate) fn listed(why: &str) -> Option<&str> {
    let held = why.strip_prefix(SCENES_BROKEN)?;
    held.rsplit_once(DIGEST).map(|(_, digest)| digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(held: &str) -> Migration {
        Migration {
            uses: Vec::from([Use {
                file: String::from("res://main.tscn"),
                place: String::from("Main"),
                held: String::from(held),
                proposed: Some(String::from("pace")),
            }]),
            ..Migration::default()
        }
    }

    #[test]
    fn a_digest_accepts_the_list_it_was_shown_with_and_no_other() -> Result<(), &'static str> {
        let seen = made("speed");
        let why = refusal(&seen);
        let digest = listed(&why).ok_or("no digest")?;
        let consent = Consent::Listed(String::from(digest));
        assert!(
            why.contains("res://main.tscn · Main · speed → pace"),
            "{why}"
        );
        assert!(consent.covers(&seen));
        assert!(!consent.covers(&made("speed_2")));
        assert!(!Consent::Unasked.covers(&seen));
        assert!(Consent::Any.covers(&made("speed_2")));
        Ok(())
    }

    #[test]
    fn what_could_not_be_read_has_no_digest_to_accept() {
        let unread = Migration {
            unread: Vec::from([String::from("res://torn.scn")]),
            ..made("speed")
        };
        assert_eq!(listed(&refusal(&unread)), None);
    }
}
