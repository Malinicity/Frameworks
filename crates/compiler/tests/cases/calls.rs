//! What a function may be to those who call it from elsewhere.

use super::support::{Fixture, Outcome};
use compiler::{Input, Origin, compile};
use visual::authoring::{Authoring, Refactor};
use visual::document::{decode, encode};
use visual::graph::{GraphError, Kind, Pin, SymbolId};
use visual::semantic::{Dispatch, Purity};

fn refused(fixture: &Fixture) -> Option<String> {
    let input = Input::capture(&fixture.authoring, |_| None).ok()?;
    let refusal = compile(&input).err()?;
    Some(String::from(refusal.all().first()?.reason.id()))
}

/// Read the document back as one saved while scripts could replace `id`.
fn marked(fixture: &mut Fixture, id: SymbolId) -> Outcome {
    let mut data = fixture.authoring.snapshot().map_err(GraphError::message)?;
    for function in &mut data.symbols.functions {
        if function.id == id {
            function.dispatch = Dispatch::Scripts;
        }
    }
    let text = encode(&data).map_err(|error| error.problem.message())?;
    let data = decode(&text).map_err(|error| error.problem.message())?;
    fixture.authoring = Authoring::restore(&data).map_err(|_| "it did not open")?;
    Ok(())
}

#[test]
fn a_function_left_open_to_scripts_is_refused_where_it_is_declared() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Open")?;
    let hear = fixture.method(class, "hear", vec![], vec![])?;
    let told = fixture.method(class, "told", vec![], vec![])?;
    marked(&mut fixture, hear.id)?;
    marked(&mut fixture, told.id)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let refusal = compile(&input).err().ok_or("it compiled")?;
    let first = refusal.all().first().ok_or("nothing was said")?;
    assert_eq!(first.reason.id(), "FC0024");
    let at = |id| Origin::declaration(fixture.authoring.id(), id);
    assert_eq!(first.origin, Some(at(hear.id)));
    assert_eq!(first.others, [at(told.id)]);
    for id in [hear.id, told.id] {
        let dispatch = Dispatch::Project;
        fixture.commit(&Refactor::SetDispatch { id, dispatch })?;
    }
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let files = compile(&input)?.files;
    let text: String = files.into_iter().map(|file| file.text).collect();
    assert!(text.contains("fn hear"));
    assert!(!text.contains("_hear"));
    assert!(!text.contains("fn scripted"));
    Ok(())
}

#[test]
fn a_function_that_waits_is_nothing_until_a_handler_calls_it() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Sleeper")?;
    let done = fixture.signal(class, "done", vec![])?;
    let nap = fixture.method(class, "nap", vec![], vec![])?;
    let purity = Purity::Waits;
    fixture.commit(&Refactor::SetPurity { id: nap.id, purity })?;
    let delay = fixture.place_in(nap.graph, Kind::Delay)?;
    fixture.connect_in(nap.graph, (nap.entry, Pin::Next), (delay, Pin::Enter))?;
    let text = |fixture: &Fixture| -> Result<String, Box<dyn std::error::Error>> {
        let input = Input::capture(&fixture.authoring, |_| None)?;
        let files = compile(&input)?.files;
        Ok(files.into_iter().map(|file| file.text).collect())
    };
    assert!(!text(&fixture)?.contains("fn nap"));
    let calm = fixture.method(class, "calm", vec![], vec![])?;
    let handler = fixture.place_in(calm.graph, Kind::Handler(done))?;
    let call = fixture.place_in(calm.graph, Kind::Call(nap.id))?;
    fixture.connect_in(calm.graph, (handler, Pin::Next), (call, Pin::Enter))?;
    let with = text(&fixture)?;
    assert!(!with.contains("fn nap"), "it runs where it is called");
    fixture.connect_in(calm.graph, (calm.entry, Pin::Next), (call, Pin::Enter))?;
    assert_eq!(refused(&fixture).as_deref(), Some("FC0007"));
    Ok(())
}
