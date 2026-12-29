//! The nodes that go over a list with a function of the project, and those
//! that take as many values as their author decides.

use super::Element;

/// What is done with what a pure function answers for each item.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Gather {
    /// The answers, in order.
    Map,
    /// The items it answers true for.
    Filter,
    /// What it answers for the last item, each time given what it answered
    /// for the one before.
    Reduce,
    Any,
    All,
    /// The items, from the least answer to the greatest.
    Sort,
}

impl Gather {
    pub const ALL: [Self; 6] = [
        Self::Map,
        Self::Filter,
        Self::Reduce,
        Self::Any,
        Self::All,
        Self::Sort,
    ];

    /// What comes before the name of the function in a title.
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Map => "Map with ",
            Self::Filter => "Filter with ",
            Self::Reduce => "Reduce with ",
            Self::Any => "Any ",
            Self::All => "All ",
            Self::Sort => "Sort by ",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Map => "What the function gives for each item of the list, in order.",
            Self::Filter => "The items of the list the function gives true for.",
            Self::Reduce => {
                "Goes over the list with the function: it takes what it gave for the item before, or Start, and the item."
            }
            Self::Any => {
                "True when the function gives true for some item. It stops at the first one."
            }
            Self::All => {
                "True when the function gives true for every item. It stops at the first that is not."
            }
            Self::Sort => {
                "The items from the least to the greatest of what the function gives. Equals keep their order."
            }
        }
    }
}

/// The most values a node of several takes.
pub const MAX_SEVERAL: u8 = 32;

/// Whether `template` names a place that `count` texts do not fill. It reads
/// braces as the game does: `{{` and `}}` are one brace each and name none.
pub fn lacks_text(template: &str, count: u8) -> bool {
    let mut rest = template;
    while let Some((_, from)) = rest
        .find(['{', '}'])
        .and_then(|at| rest.split_at_checked(at))
    {
        let doubled = from.strip_prefix("{{").or_else(|| from.strip_prefix("}}"));
        if let Some(then) = doubled {
            rest = then;
            continue;
        }
        let place = from.strip_prefix('{').and_then(|held| held.split_once('}'));
        let place = place.and_then(|(at, then)| Some((at.parse::<usize>().ok()?, then)));
        if let Some((at, then)) = place {
            if at >= usize::from(count) {
                return true;
            }
            rest = then;
        } else {
            let mut kept = from.chars();
            kept.next();
            rest = kept.as_str();
        }
    }
    false
}

/// What is put together from several values.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Several {
    List(Element, u8),
    /// A text from a template and the texts that go in it.
    Text(u8),
}

impl Several {
    pub const fn count(self) -> u8 {
        match self {
            Self::List(_, count) | Self::Text(count) => count,
        }
    }

    /// The same with another number of values, when a node may have it.
    pub const fn counting(self, count: u8) -> Option<Self> {
        if count == 0 || count > MAX_SEVERAL {
            return None;
        }
        Some(match self {
            Self::List(of, _) => Self::List(of, count),
            Self::Text(_) => Self::Text(count),
        })
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::List(..) => "A list with the values on the inputs, in order.",
            Self::Text(_) => {
                "The template with {0}, {1} and so on replaced by the texts on the inputs. {{ and }} give one brace each."
            }
        }
    }
}
