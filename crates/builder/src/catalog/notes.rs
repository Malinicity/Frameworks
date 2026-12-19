//! What the reference of the engine says of each member besides its text:
//! whether it is deprecated or may still change. Only the files that
//! `--doctool` writes have it.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

/// A remark for each owner and member; the owner itself has no member name.
#[derive(Clone, Debug, Default)]
pub(super) struct Notes(BTreeMap<(String, String), String>);

/// The marks an element can have, with what is said of it.
const MARKS: [(&str, &str); 2] = [
    ("deprecated", "Deprecated"),
    ("experimental", "Experimental"),
];
/// The elements that declare a member.
const MEMBERS: [&str; 5] = ["method", "member", "signal", "constant", "theme_item"];

/// The text of an attribute, without the references XML writes.
fn plain(text: &str) -> String {
    [
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(String::from(text), |held, (from, to)| {
        held.replace(from, to)
    })
}

/// The value of `name` in the head of an element.
fn attribute(head: &str, name: &str) -> Option<String> {
    let key = [" ", name, "=\""].concat();
    let (_, rest) = head.split_once(&key)?;
    Some(plain(rest.split_once('"')?.0))
}

impl Notes {
    pub fn of(&self, owner: &str, member: &str) -> Option<&str> {
        let key = (String::from(owner), String::from(member));
        self.0.get(&key).map(String::as_str)
    }

    /// Take the marks of one file of the reference.
    fn read(&mut self, text: &str) {
        let mut owner = String::new();
        for head in text.split('<').filter_map(|part| part.split('>').next()) {
            let Some(tag) = head.split_whitespace().next() else {
                continue;
            };
            let name: String = attribute(head, "name").into_iter().collect();
            let member = if tag == "class" {
                owner = name;
                String::new()
            } else if MEMBERS.contains(&tag) {
                name
            } else {
                continue;
            };
            let marks = MARKS.iter().filter_map(|(mark, word)| {
                let said = attribute(head, mark)?;
                Some(if said.is_empty() {
                    [word, "."].concat()
                } else {
                    [word, ": ", &said].concat()
                })
            });
            let marks: Vec<String> = marks.collect();
            if !marks.is_empty() {
                self.0.insert((owner.clone(), member), marks.join(" "));
            }
        }
    }

    /// The marks of every file of the reference under `dir`.
    pub fn under(dir: &Path) -> io::Result<Self> {
        let mut notes = Self::default();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir)? {
                let path = entry?.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|held| held == "xml") {
                    notes.read(&fs::read_to_string(path)?);
                }
            }
        }
        Ok(notes)
    }
}

#[cfg(test)]
mod tests {
    use super::Notes;

    #[test]
    fn marks_are_taken_with_their_owner_and_their_text() {
        let mut notes = Notes::default();
        notes.read(
            "<class name=\"Old\" deprecated=\"Use [New] &amp; go.\"><methods>\
             <method name=\"run\" experimental=\"\"></method>\
             <method name=\"stay\"><param name=\"run\" deprecated=\"no\"/></method></methods></class>",
        );
        assert_eq!(notes.of("Old", ""), Some("Deprecated: Use [New] & go."));
        assert_eq!(notes.of("Old", "run"), Some("Experimental."));
        assert_eq!(notes.of("Old", "stay"), None);
    }
}
