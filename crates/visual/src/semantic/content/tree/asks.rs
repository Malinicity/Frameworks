//! What a state asks of the tags of its actor: tags, and groups of conditions
//! nested among them, as a tag query is a tree of expressions. They are typed
//! and shown as `Is.Armed, any(Is.Hurt, none(Is.Scared))`.

use super::{MAX_STATE_TAGS, is_tag};

/// How the tags a state asks of its actor are matched.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TagAsk {
    #[default]
    All,
    Any,
    Absent,
}

/// The ways tags are asked, as their words.
pub const TAG_ASKS: [&str; 3] = ["all", "any", "none"];

impl TagAsk {
    pub const fn word(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Any => "any",
            Self::Absent => "none",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Some(match word {
            "all" => Self::All,
            "any" => Self::Any,
            "none" => Self::Absent,
            _ => return None,
        })
    }
}

/// Conditions on tags nested among those a state asks for.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TagGroup {
    pub matching: TagAsk,
    pub tags: Vec<Box<str>>,
    pub groups: Vec<TagGroup>,
}

const WRITTEN: &str = "Write tags between commas, with all( ), any( ) or none( ) around some";

type Asked = (Vec<Box<str>>, Vec<TagGroup>);

/// The tags and the groups a text says.
pub(super) fn typed(mut text: &str) -> Result<Asked, &'static str> {
    let asked = list(&mut text, 0)?;
    if text.is_empty() {
        Ok(asked)
    } else {
        Err(WRITTEN)
    }
}

/// Read up to the end of the text or of the group being read.
fn list(rest: &mut &str, depth: usize) -> Result<Asked, &'static str> {
    let (mut tags, mut groups) = (Vec::new(), Vec::new());
    loop {
        let (head, tail) = match rest.find([',', '(', ')']) {
            Some(end) => rest.split_at(end),
            None => (*rest, ""),
        };
        let word = head.trim();
        *rest = tail;
        if let Some(inner) = tail.strip_prefix('(') {
            let matching = TagAsk::of(word).filter(|_| depth < MAX_STATE_TAGS);
            let matching = matching.ok_or(WRITTEN)?;
            *rest = inner;
            let (tags, inner) = list(rest, depth + 1)?;
            let after = rest.strip_prefix(')').ok_or(WRITTEN)?.trim_start();
            let ended = after.is_empty() || after.starts_with([',', ')']);
            if !ended || (tags.is_empty() && inner.is_empty()) {
                return Err(WRITTEN);
            }
            *rest = after;
            groups.push(TagGroup {
                matching,
                tags,
                groups: inner,
            });
        } else if !word.is_empty() {
            tags.push(word.into());
        }
        match rest.strip_prefix(',') {
            Some(after) => *rest = after,
            None => return Ok((tags, groups)),
        }
    }
}

/// The text of tags and groups, as it is typed.
pub(super) fn shown(tags: &[Box<str>], groups: &[TagGroup]) -> String {
    let tags = tags.iter().map(|tag| String::from(&**tag));
    let groups = groups.iter().map(TagGroup::written);
    tags.chain(groups).collect::<Vec<_>>().join(", ")
}

impl TagGroup {
    /// The group as `any(A, B)`.
    pub fn written(&self) -> String {
        [
            self.matching.word(),
            "(",
            &shown(&self.tags, &self.groups),
            ")",
        ]
        .concat()
    }

    /// The one group a text says.
    pub fn read(text: &str) -> Option<Self> {
        let (tags, mut groups) = typed(text).ok()?;
        let one = tags.is_empty() && groups.len() == 1;
        groups.pop().filter(|_| one)
    }
}

/// Whether what a state asks is tags, and no more than a state holds.
pub(super) fn admitted(tags: &[Box<str>], groups: &[TagGroup]) -> bool {
    let mut left = (MAX_STATE_TAGS, MAX_STATE_TAGS);
    fits(tags, groups, &mut left)
}

/// Take what is written from the tags and the groups that are left.
fn fits(tags: &[Box<str>], groups: &[TagGroup], left: &mut (usize, usize)) -> bool {
    let (Some(spare_tags), Some(spare_groups)) = (
        left.0.checked_sub(tags.len()),
        left.1.checked_sub(groups.len()),
    ) else {
        return false;
    };
    *left = (spare_tags, spare_groups);
    tags.iter().all(|tag| is_tag(tag))
        && groups.iter().all(|group| {
            let holds = !group.tags.is_empty() || !group.groups.is_empty();
            holds && fits(&group.tags, &group.groups, left)
        })
}
