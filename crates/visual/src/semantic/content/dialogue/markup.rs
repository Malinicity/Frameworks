//! The lines of a dialogue as they are translated. What a mark is, the dialogue core
//! says: the same file reads it here and in the words of a translator.

use super::{Beat, Dialogue};

#[path = "../../../../../dialogue_core/src/marks.rs"]
mod marks;
pub use marks::Mark;

impl Dialogue {
    /// The line split at its marks; what is between braces and is no mark stays in the words.
    /// The last part carries no mark. A line names itself once: later key marks are words.
    pub fn marked(text: &str) -> Vec<(String, Option<Mark<'_>>)> {
        let mut found = Vec::new();
        let (mut from, mut named) = (0, false);
        let takes = |mark, named: bool| !(named && matches!(mark, Mark::Key(_)));
        while let Some((open, end, mark)) = marks::find(text, from, |mark| takes(mark, named)) {
            named |= matches!(mark, Mark::Key(_));
            let words = text.get(from..open).map_or_else(String::new, String::from);
            found.push((words, Some(mark)));
            from = end;
        }
        let rest = text.get(from..).map_or_else(String::new, String::from);
        found.push((rest, None));
        found
    }

    /// The name the line gives itself, and the template a translation is made from: its words
    /// with each mark written the one way, and no key mark.
    pub fn template(text: &str) -> (Option<String>, String) {
        let mut key = None;
        let mut out = String::new();
        for (words, mark) in Self::marked(text) {
            out.push_str(&words);
            match mark {
                Some(Mark::Key(name)) => key = Some(String::from(name)),
                Some(mark) => marks::write(&mut out, mark),
                None => {}
            }
        }
        (key, out)
    }

    /// Whether `name` can be the name of a line.
    pub fn is_line_key(name: &str) -> bool {
        marks::is_line_key(name)
    }

    /// Whether the line holds a key mark with no name.
    pub fn names_nothing(text: &str) -> bool {
        marks::names_nothing(text)
    }

    /// Every line and answer it says, as the key a translation is asked by and the words it
    /// is translated from: a line that names itself is asked by that name, any other by its
    /// template.
    pub fn lines(&self) -> Vec<(String, String)> {
        let line = |text: &str| {
            let (key, template) = Self::template(text);
            match key {
                Some(name) => (name, template),
                None => (template.clone(), template),
            }
        };
        let mut found = Vec::new();
        for beat in &self.beats {
            match beat {
                Beat::Say { text, .. } => found.push(line(text)),
                Beat::Offer { options } => {
                    for offer in options {
                        found.push(line(&offer.text));
                        found.extend(offer.disabled.as_deref().map(line));
                    }
                }
                _ => {}
            }
        }
        found.retain(|(_, words)| !words.is_empty());
        found
    }
}

/// The line without its key mark, everything else as written, and the name it gave itself,
/// empty when it gave none.
pub(super) fn unkeyed(text: &str) -> (String, String) {
    let named = marks::find(text, 0, |mark| matches!(mark, Mark::Key(_)));
    let Some((open, end, Mark::Key(name))) = named else {
        return (String::from(text), String::new());
    };
    let around = [text.get(..open), text.get(end..)];
    let words = around.into_iter().flatten().collect();
    (words, String::from(name))
}
