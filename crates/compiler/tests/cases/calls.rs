//! What a function may be to those who call it from elsewhere.

use super::support::{Fixture, Outcome, port};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{Kind, Literal, Pin};
use visual::semantic::{Dispatch, Purity};

fn refused(fixture: &Fixture) -> Option<String> {
    let input = Input::capture(&fixture.authoring, |_| None).ok()?;
    let refusal = compile(&input).err()?;
    Some(String::from(refusal.all().first()?.reason.id()))
}

#[test]
fn a_structure_cannot_reach_the_function_of_a_script() -> Outcome {
    let mut fixture = Fixture::new(3)?;
    let class = fixture.class("Open")?;
    let fields = Box::new([]);
    let of = fixture.declare(&Refactor::CreateStructure)?;
    let given = vec![port("whole", Literal::Record { of, fields })];
    let hear = fixture.method(class, "hear", given, vec![])?;
    assert_eq!(refused(&fixture), None);
    fixture.commit(&Refactor::SetDispatch {
        id: hear.id,
        dispatch: Dispatch::Scripts,
    })?;
    assert_eq!(refused(&fixture).as_deref(), Some("FC0024"));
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
