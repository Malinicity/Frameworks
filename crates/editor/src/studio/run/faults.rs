//! What went wrong while the game ran, in the words of the graph. The game
//! says the kind of a fault and the number of its place; what generated the
//! game knows the node, and the input, that the number stands for.

use crate::studio::Studio;
use crate::studio::build::{Line, Target, node_place, target_of};
use builder::Level;
use compiler::{Generated, Origin, Position};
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
            "The value is not of the type this needs. Check what the class or the file gives."
        }
        "Failed" => "The graph stopped here as its author asked.",
        "MissingMethod" => "The object has nothing with this name. Check the class it has.",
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

/// Where in the generated source the code of `origin` begins. A pin has no
/// text of its own: it is in that of its node. `None` when none was written.
fn written(generated: &Generated, positions: &[Position<'_>], origin: &Origin) -> Option<String> {
    let mut whole = origin.clone();
    if let Origin::Node { pin, .. } = &mut whole {
        *pin = None;
    }
    let held = positions.iter();
    let held = held.filter(|at| generated.map.sites.get(at.site) == Some(&whole));
    let first = held.min_by_key(|at| (at.file, at.line))?;
    let line = first.line.to_string();
    Some([" · generated ", first.file, ":", &line].concat())
}

impl Studio {
    /// A line of the game as it is shown, and the node it is about. A warning or
    /// an error of the author ends with the number of its place, which is shown
    /// as that place.
    pub(super) fn told_at(&self, line: &str) -> (String, Option<Target>) {
        let found = line.rsplit_once("(site ").and_then(|(said, place)| {
            let site = place.strip_suffix(')')?.parse().ok()?;
            self.run.sites.origin(site).map(|origin| (said, origin))
        });
        match found {
            Some((said, origin)) => {
                let text = [said.trim_end(), &self.named(origin)].concat();
                (text, target_of(origin))
            }
            None => (line.to_owned(), None),
        }
    }

    /// Where `origin` is, as the open documents name it, else as the running
    /// build read them.
    fn named(&self, origin: &Origin) -> String {
        let Some((name, authoring)) = self.known_document(origin.document()) else {
            return String::from(" · in a document that is not open");
        };
        let mut text = [" · ", name].concat();
        let Origin::Node {
            graph,
            node,
            through,
            pin,
            ..
        } = origin
        else {
            return text;
        };
        // The uses it was reached through come first, as the author reads them.
        for used in through {
            node_place(&mut text, authoring, (used.graph, used.node), None);
        }
        node_place(&mut text, authoring, (*graph, *node), *pin);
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
        // Every line of the source is found once, and only when something faulted.
        let source = self.run.generated.as_deref().filter(|_| !order.is_empty());
        let source = source.map(|held| (held, held.positions()));
        let each = order.into_iter().map(|fault| {
            let origin = self.run.sites.origin(fault.site);
            let mut text = String::from(told(fault.kind));
            if !fault.said.is_empty() {
                text = [fault.said, " · ", &text].concat();
            }
            text.extend(origin.map(|origin| self.named(origin)));
            let held = source.as_ref().zip(origin);
            text.extend(held.and_then(|((generated, positions), origin)| {
                written(generated, positions, origin)
            }));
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
    use crate::studio::Studio;
    use crate::studio::draft::{Draft, Made};
    use crate::studio::run::sites::Sites;
    use compiler::{Input, Origin, compile};
    use std::path::Path;
    use std::sync::Arc;
    use visual::authoring::{PortDraft, Refactor};
    use visual::graph::{DataType, Kind, Literal, Pin};
    use visual::semantic::Scope;

    #[test]
    fn a_fault_says_the_node_the_input_and_the_generated_line() -> Made<()> {
        let mut draft = Draft::new(9)?;
        let (id, graph, entry) = draft.function("share")?;
        let part = PortDraft {
            id: None,
            name: "part".into(),
            default: Literal::Integer(0),
        };
        draft.commit(&Refactor::SetSignature {
            id,
            inputs: Vec::new(),
            outputs: vec![part],
        })?;
        let held = draft.authoring.symbols().function(id);
        let part = held.and_then(|held| held.outputs.first());
        let part = Pin::Port(part.ok_or("no output")?.id);
        let scope = Scope::Local(id);
        let ty = DataType::Integer;
        let made = draft.commit(&Refactor::CreateVariable { scope, ty })?;
        let parts = made.symbol.ok_or("no variable")?;
        let get = draft.place(graph, Kind::Get(parts))?;
        let divide = draft.place(graph, Kind::DivideInteger)?;
        let ret = draft.place(graph, Kind::Return(id))?;
        draft.connect(graph, (get, Pin::Value), (divide, Pin::Right))?;
        draft.connect(graph, (divide, Pin::Result), (ret, part))?;
        draft.connect(graph, (entry, Pin::Next), (ret, Pin::Enter))?;
        let generated = Arc::new(compile(&Input::capture(&draft.authoring, |_| None)?)?);
        let mut sites = generated.map.sites.iter();
        let divisor = sites.find(|(_, origin)| {
            matches!(origin, Origin::Node { node, pin, .. }
                if *node == divide && *pin == Some(Pin::Right))
        });
        let (site, _) = divisor.ok_or("the divisor has no place")?;
        let mut files = generated.files.iter();
        let file = files.find(|held| held.path == "src/functions.rs");
        let mut lines = file.ok_or("no functions")?.text.lines();
        let line = lines.position(|line| line.contains("support::divide("));
        let line = (line.ok_or("no division")? + 1).to_string();

        let mut studio = Studio::new().map_err(|error| error.message())?;
        let data = draft.authoring.snapshot();
        let data = data.map_err(|_| "it did not save")?;
        studio
            .workspace
            .adopt(&data, String::from("sums"), None)
            .map_err(|_| "it was not opened")?;
        studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
        studio.run.generated = Some(Arc::clone(&generated));
        let number = site.number().to_string();
        let log = ["Frameworks fault DivideByZero at site ", &number].concat();
        let said = studio.faults(&log);
        let fault = said.get(1).ok_or("no fault was told")?;
        let held = draft.authoring.session(graph).ok_or("no graph")?;
        let title = held.graph().node(divide).ok_or("no node")?.title();
        let inputs = held.graph().node(divide).ok_or("no node")?.inputs();
        let input = inputs.iter().find(|spec| spec.pin == Pin::Right);
        let input = input.ok_or("no divisor")?.label();
        let node = divide.number().to_string();
        let expected = [
            " · sums · share · ",
            title,
            " (node ",
            &node,
            ") · input ",
            input,
            " · generated src/functions.rs:",
            &line,
        ]
        .concat();
        assert!(
            fault.text.ends_with(&expected),
            "{} · {expected}",
            fault.text
        );
        Ok(())
    }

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
