//! Format Text: what the game gives for a template, and the templates that are
//! refused because the document itself shows that a text is lacking.

#[path = "cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

/// What the runtime of texts takes from the runtime of collections.
mod collections {
    #[allow(clippy::manual_unwrap_or, reason = "the other way is disallowed")]
    pub fn length_i64(count: usize) -> i64 {
        match i64::try_from(count) {
            Ok(value) => value,
            Err(_) => i64::MAX,
        }
    }
}

/// The text functions a game is given, as they are written into it.
#[path = "../src/emit/templates/texts.rs.tmpl"]
#[allow(dead_code, reason = "only the template function runs here")]
#[allow(
    clippy::unnecessary_option_map_or_else,
    reason = "the game is built without this lint"
)]
mod texts;

use compiler::{Input, Reason, compile};
use support::{Fixture, Made, Outcome, port};
use visual::authoring::Code;
use visual::graph::{
    DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Pin, Several, lacks_text,
};

fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

/// Where the template of the node comes from.
enum Template<'a> {
    Written(&'a str),
    Constant(&'a str),
    Rerouted(&'a str),
    Passed,
}

/// A function that gives the Format Text of `count` parameters.
fn formatting(template: &Template, count: u8) -> Made<(Fixture, NodeId)> {
    let mut fixture = Fixture::new(3)?;
    let names = ["template", "first", "second", "third"];
    let taken = names.iter().take(usize::from(count) + 1);
    let inputs = taken.map(|name| port(name, text(""))).collect();
    let mut f = fixture.function("say", inputs, vec![port("said", text(""))])?;
    let ret = fixture.returns(&mut f)?;
    let node = fixture.place_in(f.graph, Kind::Several(Several::Text(count)))?;
    for at in 0..count {
        let from = (f.entry, fixture.port_of(f.id, true, usize::from(at) + 1)?);
        fixture.connect_in(f.graph, from, (node, Pin::Slot(at)))?;
    }
    match template {
        Template::Written(held) => {
            let input = Endpoint {
                node,
                pin: Pin::Value,
            };
            let session = fixture.authoring.session(f.graph).ok_or("no body")?;
            let revision = session.revision();
            fixture
                .authoring
                .edit(f.graph)
                .apply(revision, Edit::Give(input, Some(text(held))))
                .map_err(GraphError::message)?;
        }
        Template::Constant(held) => {
            let literal = fixture.literal_in(f.graph, text(held))?;
            fixture.connect_in(f.graph, (literal, Pin::Value), (node, Pin::Value))?;
        }
        Template::Rerouted(held) => {
            let literal = fixture.literal_in(f.graph, text(held))?;
            let kind = Kind::Relay(Some(DataType::Text));
            let relay = fixture.place_in(f.graph, kind)?;
            fixture.connect_in(f.graph, (literal, Pin::Value), (relay, Pin::In))?;
            fixture.connect_in(f.graph, (relay, Pin::Out), (node, Pin::Value))?;
        }
        Template::Passed => {
            let from = (f.entry, fixture.port_of(f.id, true, 0)?);
            fixture.connect_in(f.graph, from, (node, Pin::Value))?;
        }
    }
    let out = fixture.port_of(f.id, false, 0)?;
    fixture.connect_in(f.graph, (node, Pin::Result), (ret, out))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
    Ok((fixture, node))
}

/// The source the game is built from, or the node and code of the refusal.
fn built(fixture: &Fixture) -> Made<Result<String, (Code, bool)>> {
    let told = match Input::capture(&fixture.authoring, |_| None) {
        Ok(input) => match compile(&input) {
            Ok(generated) => {
                let files = generated.files.iter();
                return Ok(Ok(files.map(|file| &*file.text).collect()));
            }
            Err(told) => told,
        },
        Err(told) => told,
    };
    let refusal = told.all().first().ok_or("nothing was said")?;
    let Reason::Finding(code) = refusal.reason else {
        return Err(refusal.reason.id().into());
    };
    Ok(Err((code, refusal.origin.is_some())))
}

#[test]
fn the_text_is_the_concatenation_of_the_parts() -> Outcome {
    let parts = ["Ana".to_owned(), "{1}".to_owned(), "gold".to_owned()];
    let [name, amount, coin] = &parts;
    let said = texts::fill("{0} has {1} {2}.", &parts);
    assert_eq!(said, [name, " has ", amount, " ", coin, "."].concat());
    assert_eq!(texts::fill("{0}{1}{2}", &parts), parts.concat());
    assert_eq!(texts::fill("{2}: {0}", &parts), [coin, ": ", name].concat());
    assert_eq!(texts::fill("{{0}} {{{0}}} }}{{", &parts), "{0} {Ana} }{");
    assert_eq!(texts::fill("{3} {x} { } {", &parts), "{3} {x} { } {");

    let (fixture, _) = formatting(&Template::Passed, 3)?;
    let source = built(&fixture)?.map_err(|(code, _)| code.id())?;
    assert!(source.contains("texts::fill("), "{source}");
    Ok(())
}

#[test]
fn a_literal_template_that_lacks_an_input_is_refused_at_the_node() -> Outcome {
    let lacking = [
        Template::Written("{0} {1}"),
        Template::Constant("{1}"),
        Template::Rerouted("{1}"),
    ];
    for template in lacking {
        let (fixture, node) = formatting(&template, 1)?;
        let found = fixture.authoring.diagnostics();
        let at = found.iter().find(|held| held.node == Some(node));
        let at = at.map(|held| (held.code.id(), held.pin));
        assert_eq!(at, Some(("FW0056", Some(Pin::Value))));
        assert_eq!(
            built(&fixture)?.err(),
            Some((Code::UnfilledPlaceholder, true))
        );
    }
    let taken = [
        Template::Written("{0} {{1}} {x}"),
        Template::Constant("{0}{0}"),
        Template::Passed,
    ];
    for template in taken {
        let (fixture, _) = formatting(&template, 1)?;
        assert!(built(&fixture)?.is_ok());
    }
    Ok(())
}

#[test]
fn the_checker_reads_braces_as_the_game_does() {
    let three = ["a".to_owned(), "b".to_owned(), "c".to_owned()];
    let two = three.get(..2).map_or(&[][..], |held| held);
    let templates = [
        "", "{0}{1}", "{2}", "{{2}}", "{{{2}}}", "}}{2}", "{x}{2}", "{ {2}", "{2", "a}b{1}",
    ];
    for template in templates {
        // A third text changes the result exactly when the template names it.
        let named = texts::fill(template, two) != texts::fill(template, &three);
        assert_eq!(lacks_text(template, 2), named, "{template}");
    }
}
