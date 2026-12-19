//! What went wrong while the game ran, in the words of the graph. The game
//! says the kind of a fault and the number of its place; what generated the
//! game knows the node, and the input, that the number stands for.

use crate::studio::Studio;
use crate::studio::build::{Line, Target, target_of};
use builder::Level;
use compiler::Origin;
use std::collections::BTreeMap;

const MARK: &str = "Frameworks fault ";
const PLACE: &str = " at site ";

/// One fault as the game says it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Fault<'l> {
    site: u32,
    kind: &'l str,
    /// What the author wrote for it.
    said: &'l str,
}

fn read(line: &str) -> Option<Fault<'_>> {
    let (_, fault) = line.split_once(MARK)?;
    let (kind, place) = fault.split_once(PLACE)?;
    let digits = place.bytes().take_while(u8::is_ascii_digit).count();
    let (site, rest) = place.split_at_checked(digits)?;
    Some(Fault {
        site: site.parse().ok()?,
        kind,
        said: rest.strip_prefix(": ").map_or("", |said| said),
    })
}

/// What happened and what to do about it.
fn told(kind: &str) -> &'static str {
    match kind {
        "Overflow" => "The result does not fit an Integer. Limit the values, or use Float.",
        "NotFinite" => "This number has no finite value. Check what it is worked out from.",
        "DivideByZero" => {
            "The divisor is zero. Check it before, or use the division that has a fallback."
        }
        "OutOfRange" => "The number does not fit where it goes. Limit it before.",
        "Null" => "There is no object here. Connect one, or check with Is Valid before.",
        "Freed" => {
            "The object was already freed. Check with Is Valid before, or stop using it when it goes."
        }
        "WrongClass" => {
            "The object is not of the class this needs. Give another, or use Cast and its failed output."
        }
        "Capacity" => {
            "Too many waits of this node are running at once. Cancel some, or wait for them."
        }
        "Depth" => {
            "Functions and signals called each other too many times without ending. Look for a call that never stops."
        }
        "Stack" => "The call needs more memory than is left. Look for a call that never stops.",
        "Signal" => {
            "The engine refused the signal. Check that the object still has it and takes these values."
        }
        "InvalidEnum" => "The value is no case of this enumeration.",
        "WrongType" => {
            "The value is not of the type this needs. Check what the script or the file gives."
        }
        "Failed" => "The graph stopped here as its author asked.",
        "MissingMethod" => {
            "The object has nothing with this name. Check the script or the class it has."
        }
        "Duplicate" => "The list has an item twice, and a set holds each once.",
        "OutsidePhysics" => {
            "This can be asked only during the physics step. Ask it from Physics Process."
        }
        "OutsidePlace" => {
            "The path leaves the folder of saved files. Use a name without folders above it."
        }
        _ => "The compiled code did not hold. This is a defect of the compiler.",
    }
}

impl Studio {
    /// The node whose message `line` is: a warning or an error of the author
    /// ends with the number of its place.
    pub(super) fn written_at(&self, line: &str) -> Option<Target> {
        let (_, place) = line.rsplit_once("(site ")?;
        let site = place.strip_suffix(')')?.parse().ok()?;
        self.run.sites.origin(site).and_then(target_of)
    }

    /// Where `origin` is, as the open documents name it.
    fn named(&self, origin: &Origin) -> String {
        let mut documents = self.workspace.documents().iter();
        let Some(open) = documents.find(|held| held.id().number() == origin.document()) else {
            return String::from(" · in a document that is not open");
        };
        let mut text = [" · ", open.name()].concat();
        let Origin::Node {
            graph, node, pin, ..
        } = origin
        else {
            return text;
        };
        let authoring = open.authoring();
        if let Some(name) = authoring.name(*graph) {
            text.extend([" · ", name]);
        }
        let session = authoring.session(*graph);
        if let Some(held) = session.and_then(|session| session.graph().node(*node)) {
            text.extend([" · ", held.title()]);
            let mut inputs = held.inputs().iter();
            if let Some(input) = inputs.find(|held| Some(held.pin) == *pin) {
                text.extend([", input ", input.label()]);
            }
        }
        text
    }

    /// The faults `log` tells of, each once, in the order they first happened.
    pub(super) fn faults(&self, log: &str) -> Vec<Line> {
        let mut times: BTreeMap<Fault<'_>, usize> = BTreeMap::new();
        let mut order = Vec::new();
        for fault in log.lines().filter_map(read) {
            let count = times.entry(fault).or_insert(0);
            if *count == 0 {
                order.push(fault);
            }
            *count += 1;
        }
        let each = order.into_iter().map(|fault| {
            let origin = self.run.sites.origin(fault.site);
            let mut text = String::from(told(fault.kind));
            if !fault.said.is_empty() {
                text = [fault.said, " · ", &text].concat();
            }
            text.extend(origin.map(|origin| self.named(origin)));
            if let Some(count) = times.get(&fault).filter(|count| **count > 1) {
                text.extend([" · ", &count.to_string(), " times"]);
            }
            Line {
                level: Level::Error,
                text,
                target: origin.and_then(target_of),
            }
        });
        let mut lines: Vec<Line> = each.collect();
        if !lines.is_empty() {
            lines.insert(
                0,
                Line {
                    level: Level::Note,
                    text: String::from(
                        "The game had faults. Each ended the function it happened in, and what had called it got the value a result has by default:",
                    ),
                    target: None,
                },
            );
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::{Fault, read, told};

    #[test]
    fn a_fault_is_read_out_of_what_the_engine_writes() {
        let plain = "ERROR: Frameworks fault Null at site 12";
        let fault = Fault {
            site: 12,
            kind: "Null",
            said: "",
        };
        assert_eq!(read(plain), Some(fault));
        let said = read("Frameworks fault Failed at site 3: no door: none");
        assert_eq!(said.map(|held| held.said), Some("no door: none"));
        assert_eq!(read("ERROR: something else at site 4"), None);
    }

    #[test]
    fn every_kind_the_game_can_say_has_words_of_its_own() {
        let template = include_str!("../../../../compiler/src/emit/templates/support.rs.tmpl");
        let names = template.lines().filter_map(|line| {
            let (kind, name) = line.trim().strip_prefix("Self::")?.split_once(" => \"")?;
            Some((kind, name.strip_suffix("\",")?))
        });
        let names: Vec<_> = names.collect();
        assert_eq!(names.len(), 20);
        let unnamed = names.iter().filter(|(kind, name)| {
            assert_eq!(kind, name);
            told(name).contains("defect of the compiler")
        });
        let unnamed: Vec<_> = unnamed.map(|(_, name)| *name).collect();
        assert_eq!(unnamed, ["Invariant", "Gone"], "the last is never told");
    }
}
