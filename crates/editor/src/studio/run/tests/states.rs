//! Stops in what a state tree was written from: the state, its rules and
//! tasks, and the tests of a query.

use super::*;

#[test]
fn a_breakpoint_on_a_state_is_set_wherever_the_state_was_written() -> Outcome {
    use crate::studio::build::Target;
    use crate::studio::contents::{Msg as ContentMsg, TreeMsg};
    use crate::studio::declare::{Act, NewSymbol};
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let say = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(ContentMsg::Tree(message))));
    };
    let tree = |studio: &mut Studio| {
        drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
        drop(studio.update(Message::Search(String::new())));
        say(studio, TreeMsg::AddState);
        studio.content().map(|held| held.id).ok_or("no tree")
    };
    let step = tree(&mut studio)?;
    tree(&mut studio)?;
    say(&mut studio, TreeMsg::PickRuns(Some(step)));
    drop(studio.update(Message::Declare(Act::Select(step))));
    say(&mut studio, TreeMsg::Open(1));

    let document = studio.workspace.document().ok_or("no document")?;
    let number = document.id().number();
    let input = compiler::Input::capture(document.authoring(), |_| None)?;
    let generated = compiler::compile(&input)?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    assert!(studio.breakpoints().is_empty());
    say(&mut studio, TreeMsg::Breakpoint(true));
    let groups = studio.breakpoints();
    // One state, written in its own tree and in the tree that runs it.
    assert_eq!(groups.len(), 1);
    let writings = groups.first().ok_or("no group")?;
    assert_eq!(writings.len(), 2);
    let point = writings.first().and_then(|held| held.first());
    let point = point.ok_or("no line")?;
    let stopped = studio.run.sites.targets(&point.file, point.line);
    let state = Target::State {
        document: number,
        symbol: step,
        state: 1,
    };
    assert_eq!(stopped, [state]);
    // The stop is told in the words of the tree.
    let said = studio.state_title(state);
    assert_eq!(said.as_deref(), Some("StateTree · State"));
    let frame = debugger::Frame {
        thread: 0,
        address: 0,
        function: None,
        file: Some(point.file.clone()),
        line: Some(point.line),
        library: None,
    };
    drop(studio.heard(Event::Stopped {
        stop: Stop::Breakpoint { index: 0, frame },
        instance: None,
        levels: Vec::new(),
        lived: Vec::new(),
        passed: Vec::new(),
        unresolved: Vec::new(),
    }));
    let held = "Stopped · the game is held before the state acts";
    assert_eq!(studio.status, held);
    Ok(())
}

/// A studio with a query, a tree whose child state has a rule and a task that
/// runs it, and a second tree that runs the first.
fn parted()
-> Result<(Studio, compiler::Generated, visual::graph::SymbolId), Box<dyn std::error::Error>> {
    use crate::studio::contents::{Msg as ContentMsg, QueryMsg, TreeMsg};
    use crate::studio::declare::{Act, NewSymbol};
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let say = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(message)));
    };
    let make = |studio: &mut Studio, kind| {
        drop(studio.update(Message::Declare(Act::Create(kind))));
        drop(studio.update(Message::Search(String::new())));
        studio
            .content()
            .map(|held| held.id)
            .ok_or("nothing was made")
    };
    let query = make(&mut studio, NewSymbol::Query)?;
    say(
        &mut studio,
        ContentMsg::Query(QueryMsg::AddTest("distance")),
    );
    let step = make(&mut studio, NewSymbol::StateTree)?;
    for message in [
        TreeMsg::AddState,
        TreeMsg::AddRule,
        TreeMsg::AddTask("query"),
        TreeMsg::Query(0, query),
    ] {
        say(&mut studio, ContentMsg::Tree(message));
    }
    make(&mut studio, NewSymbol::StateTree)?;
    say(&mut studio, ContentMsg::Tree(TreeMsg::AddState));
    say(&mut studio, ContentMsg::Tree(TreeMsg::PickRuns(Some(step))));
    let document = studio.workspace.document().ok_or("no document")?;
    let input = compiler::Input::capture(document.authoring(), |_| None)?;
    let generated = compiler::compile(&input)?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    Ok((studio, generated, step))
}

/// Every generated line that stands for a part, with what the debugger calls it.
fn part_lines(studio: &Studio, generated: &compiler::Generated) -> Vec<(String, u32, String)> {
    let mut out = Vec::new();
    for file in &generated.files {
        for line in (1u32..).take(file.text.lines().count()) {
            for target in studio.run.sites.targets(&file.path, line) {
                if let Some(said) = studio.state_title(target) {
                    out.push((file.path.clone(), line, said));
                }
            }
        }
    }
    out
}

#[test]
fn a_stop_in_a_rule_a_task_or_a_query_test_names_it() -> Outcome {
    let (mut studio, generated, step) = parted()?;
    let lines = part_lines(&studio, &generated);
    let text = |path: &str, line: u32| {
        let file = generated.files.iter().find(|file| file.path == path)?;
        let at = usize::try_from(line).ok()?.checked_sub(1)?;
        file.text.lines().nth(at)
    };
    let said = |wanted: &str| -> Vec<&str> {
        let held = lines.iter().filter(|(_, _, said)| said == wanted);
        held.filter_map(|(path, line, _)| text(path, *line))
            .collect()
    };
    // A rule and a task, in the tree of their own and in the one that runs it.
    let rule = said("StateTree · State · rule 1");
    let asked = rule.iter().filter(|line| line.contains("select.event()"));
    assert_eq!(asked.count(), 2, "{lines:?}");
    let task = said("StateTree · State · task 1");
    let opened = task.iter().filter(|line| line.contains("board.open_duty"));
    assert_eq!(opened.count(), 2, "{task:?}");
    let asked = task.iter().filter(|line| line.contains("Duty::Query"));
    assert_eq!(asked.count(), 2, "{task:?}");
    let test = said("Query · test 1 · Distance");
    assert!(
        test.iter().any(|line| line.contains("distance(")),
        "{test:?}"
    );
    // A rule moved since the game was built is named by where it is now.
    use crate::studio::contents::{Msg as ContentMsg, TreeMsg};
    drop(studio.update(Message::Declare(crate::studio::declare::Act::Select(step))));
    for message in [
        TreeMsg::Open(1),
        TreeMsg::AddRule,
        TreeMsg::ShiftRule(1, true),
    ] {
        drop(studio.update(Message::Content(ContentMsg::Tree(message))));
    }
    let moved = part_lines(&studio, &generated);
    assert!(
        moved
            .iter()
            .any(|(.., said)| said == "StateTree · State · rule 2")
    );
    assert!(!moved.iter().any(|(.., said)| said.ends_with("rule 1")));
    // Parts are no new breakpoints.
    assert!(studio.breakpoints().is_empty());
    Ok(())
}
