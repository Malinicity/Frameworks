use super::{failure, lines};
use crate::studio::build::Target;
use crate::studio::draft::{Draft, Made, Outcome};
use builder::{Diagnostic, Level, Located, Place};
use compiler::{Generated, Input, Origin, compile};
use visual::authoring::{Extraction, Refactor};
use visual::document::GraphId;
use visual::graph::{Kind, Pin};

/// A document with a node of its own in one function and one inside a macro
/// used by another.
struct Built {
    generated: Generated,
    plain: (Place, Target),
    expanded: (Place, Target),
    usage: Target,
}

fn printing(draft: &mut Draft, name: &str) -> Made<(GraphId, visual::graph::NodeId)> {
    let (_, graph, entry) = draft.function(name)?;
    let print = draft.place(graph, Kind::Print)?;
    draft.connect(graph, (entry, Pin::Next), (print, Pin::Enter))?;
    Ok((graph, print))
}

/// Where the text of the first span of functions.rs that `wanted` takes is.
fn place(generated: &Generated, wanted: impl Fn(&Origin) -> bool) -> Made<(Place, Target)> {
    let span = generated.map.spans.iter().find(|span| {
        let file = usize::try_from(span.file).ok();
        let file = file.and_then(|at| generated.files.get(at));
        let origin = generated.map.sites.get(span.site);
        file.is_some_and(|held| held.path == "src/functions.rs") && origin.is_some_and(&wanted)
    });
    let span = span.ok_or("no span")?;
    let origin = generated.map.sites.get(span.site).ok_or("no origin")?;
    let target = crate::studio::build::target::target_of(origin);
    let line = generated
        .positions()
        .iter()
        .find(|held| held.site == span.site)
        .map(|held| held.line);
    let place = Place {
        start: span.start,
        end: span.end,
        line: line.ok_or("no line")?,
    };
    Ok((place, target.ok_or("no target")?))
}

fn built() -> Made<Built> {
    let mut draft = Draft::new(6)?;
    let (plain, first) = printing(&mut draft, "first")?;
    let (graph, print) = printing(&mut draft, "second")?;
    draft.commit(&Refactor::Extract {
        graph,
        nodes: vec![print],
        into: Extraction::Macro,
    })?;
    let held = draft.authoring.symbols().macros.first();
    let id = held.map(|held| held.id).ok_or("no macro was made")?;
    let used = draft.node(graph, |kind| kind == Kind::Expand(id))?;
    let generated = compile(&Input::capture(&draft.authoring, |_| None)?)?;
    // Not the beginning of the function, whose line is the function's too.
    let at = |wanted: GraphId, inside: bool| {
        place(&generated, |origin| {
            matches!(origin, Origin::Node { graph, node, through, .. }
                if through.is_empty() != inside
                    && (inside || *graph == wanted && *node == first))
        })
    };
    Ok(Built {
        plain: at(plain, false)?,
        expanded: at(graph, true)?,
        usage: Target::Node {
            document: 6,
            graph,
            node: used,
        },
        generated,
    })
}

const FILE: &str = "src/functions.rs";

fn message(level: Level, text: &str, place: Option<Place>) -> Diagnostic {
    Diagnostic {
        level,
        code: None,
        message: text.into(),
        rendered: text.into(),
        file: place.map(|_| FILE.into()),
        place,
        secondary: Vec::new(),
        children: Vec::new(),
    }
}

#[test]
fn every_place_and_every_note_of_an_error_is_a_line_that_leads_there() -> Outcome {
    let built = built()?;
    let (plain, expanded) = (built.plain.0, built.expanded.0);
    let elsewhere = |label: Option<&str>| Located {
        file: r"src\functions.rs".into(),
        place: expanded,
        label: label.map(String::from),
    };
    let mut error = message(Level::Error, "mismatched types\nnote: shown", Some(plain));
    error.secondary = vec![
        elsewhere(Some("expected this")),
        elsewhere(Some("expected this")),
        elsewhere(Some("found that")),
    ];
    error.children = vec![
        message(Level::Note, "shown", Some(expanded)),
        message(Level::Help, "try another way", None),
        message(Level::Note, "shown", None),
    ];
    let lines = lines(&built.generated, std::iter::once(&error));
    let read: Vec<(Level, &str, Option<Target>)> = lines
        .iter()
        .map(|held| (held.level, held.text.as_str(), held.target))
        .collect();
    let there = Some(built.expanded.1);
    let used = Some(built.usage);
    let macro_line = "in this use of the macro";
    let position = ["src/functions.rs:", &expanded.line.to_string()].concat();
    assert_eq!(
        read,
        [
            (Level::Error, error.rendered.as_str(), Some(built.plain.1)),
            (Level::Note, "expected this", there),
            (Level::Note, macro_line, used),
            (Level::Note, "found that", there),
            (Level::Note, position.as_str(), there),
            (Level::Help, "try another way", None),
        ]
    );
    Ok(())
}

#[test]
fn what_cargo_says_beyond_the_messages_is_kept() -> Outcome {
    let built = built()?;
    let linker = message(Level::Error, "error: linking with `link.exe` failed", None);
    let note = message(Level::Note, "a note of its own", None);
    let stderr = "   Compiling frameworks_game v0.1.0\n\
                  LINK : fatal error LNK1104\n\
                  warning: `frameworks_game` (lib) generated 1 warning\n\
                  error: could not compile `frameworks_game` (lib)\n";
    let held = failure(&built.generated, &[note.clone(), linker], stderr);
    let read: Vec<&str> = held.iter().map(|held| held.text.as_str()).collect();
    assert_eq!(
        read,
        [
            "error: linking with `link.exe` failed",
            "LINK : fatal error LNK1104"
        ]
    );
    let alone = failure(&built.generated, &[note], "");
    let read: Vec<&str> = alone.iter().map(|held| held.text.as_str()).collect();
    assert_eq!(read, ["a note of its own"]);
    let silent = failure(&built.generated, &[], stderr);
    assert!(silent.iter().all(|held| held.text == stderr.trim_end()));
    assert_eq!(silent.len(), 1);
    Ok(())
}
