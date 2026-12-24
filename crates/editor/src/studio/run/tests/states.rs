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

/// A tree with a number, its second state marked, and a tree with a number of
/// its own that runs it, so that the two are kept in different places.
fn counted() -> Result<
    (
        Studio,
        compiler::Generated,
        crate::studio::build::Target,
        visual::graph::Watched,
    ),
    Box<dyn std::error::Error>,
> {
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
        say(studio, TreeMsg::AddVariable);
        studio.content().map(|held| held.id).ok_or("no tree")
    };
    let step = tree(&mut studio)?;
    tree(&mut studio)?;
    say(&mut studio, TreeMsg::PickRuns(Some(step)));
    drop(studio.update(Message::Declare(Act::Select(step))));
    say(&mut studio, TreeMsg::Open(1));
    say(&mut studio, TreeMsg::Breakpoint(true));
    let held = studio.content().and_then(|held| held.state_tree());
    let variable = held.and_then(|held| held.variables.first());
    let identity = variable.ok_or("no variable")?.id;
    let watched = visual::graph::Watched::Variable(visual::graph::SymbolId::new(identity));
    let document = studio.workspace.document().ok_or("no document")?;
    let target = Target::State {
        document: document.id().number(),
        symbol: step,
        state: 1,
    };
    let input = compiler::Input::capture(document.authoring(), |_| None)?;
    let generated = compiler::compile(&input)?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    Ok((studio, generated, target, watched))
}

/// Whether the game is held at each writing of the state, in turn, when the
/// frame holds `value` in the local of that writing.
fn reached(studio: &mut Studio, value: f64) -> Result<Vec<bool>, Box<dyn std::error::Error>> {
    let groups = studio.breakpoints();
    let group = groups.first().ok_or("no group")?;
    let (notice, _noticed) = iced::futures::channel::mpsc::channel(1);
    let rules = Arc::clone(&studio.run.rules);
    let sites = Arc::clone(&studio.run.sites);
    let mut judge = super::super::judge::judge(rules, sites, notice);
    let mut held = Vec::new();
    for writing in group {
        let point = writing.first().ok_or("no line")?;
        let frame = debugger::Frame {
            thread: 0,
            address: 0,
            function: None,
            file: Some(point.file.clone()),
            line: Some(point.line),
            library: None,
        };
        let asked = studio.run.sites.asked(&point.file, point.line);
        let local = asked.first().ok_or("nothing to read")?.local;
        held.push(judge(&frame, &[group], &|name, _| match name == local {
            true => debugger::Local::Known(value.to_bits()),
            false => debugger::Local::Unavailable,
        }));
    }
    Ok(held)
}

#[test]
fn a_release_build_neither_calls_nor_holds_what_a_debugger_reads() -> Outcome {
    let (_, generated, ..) = counted()?;
    let content = generated
        .files
        .iter()
        .find(|file| file.path == "src/content.rs");
    let lines: Vec<&str> = content.ok_or("no content")?.text.lines().collect();
    let mut held = 0;
    for (at, line) in lines.iter().enumerate() {
        if line.contains("reached(state") {
            let before = at.checked_sub(1).and_then(|at| lines.get(at));
            assert_eq!(
                before.map(|line| line.trim()),
                Some("#[cfg(debug_assertions)]")
            );
            held += 1;
        }
    }
    // One function and one call in each of the two trees.
    assert_eq!(held, 4);
    // Each tree reads its variables, and only from that function.
    let mut inside = false;
    for line in &lines {
        inside = line.starts_with("fn reached") || inside && *line != "}";
        assert!(inside || !line.contains("board.value("), "{line}");
    }
    Ok(())
}

#[test]
fn a_state_breakpoint_asks_counts_and_logs_as_a_node_does() -> Outcome {
    use crate::studio::contents::{Msg as ContentMsg, TreeMsg};
    use crate::studio::run::form::{HitRule, Msg as Written};
    use crate::studio::run::points::Standing;
    use visual::graph::Compare;
    let (mut studio, _, target, watched) = counted()?;
    let write = |studio: &mut Studio, message| {
        drop(studio.update(Message::Run(Msg::Points(message))));
    };
    for message in [
        Written::Open(target),
        Written::Value(Some(watched)),
        Written::Compare(Compare::Greater),
        Written::Against("two".into()),
        Written::Apply,
    ] {
        write(&mut studio, message);
    }
    let problem = studio.run.form.as_ref().and_then(|held| held.problem);
    assert_eq!(problem, Some("Compare it with a decimal number"));
    for message in [
        Written::Against("2".into()),
        Written::Hits(HitRule::From),
        Written::Count("2".into()),
        Written::Apply,
    ] {
        write(&mut studio, message);
    }
    assert!(studio.run.form.is_none());
    let name = studio.watched_name(target, watched).ok_or("no name")?;
    let does = ["when ", &name, " > 2 · from hit 2 · stops"].concat();
    let points = studio.points();
    let point = points.first().ok_or("not listed")?;
    assert_eq!((point.target, &point.does), (target, &does));

    // Both writings count together, and only hits that satisfy it.
    assert_eq!(reached(&mut studio, 1.0)?, [false, false]);
    assert_eq!(reached(&mut studio, 3.0)?, [false, true]);

    for message in [
        Written::Open(target),
        Written::Hits(HitRule::Always),
        Written::Logs(true),
        Written::Text("entered".into()),
        Written::Shows(watched),
        Written::Apply,
    ] {
        write(&mut studio, message);
    }
    assert_eq!(reached(&mut studio, 3.0)?, [false, false]);
    studio.take_logged();
    let said = ["Log · StateTree · State · entered · ", &name, " = 3"].concat();
    let logged: Vec<&str> = studio.run.logged.iter().map(|held| &*held.text).collect();
    assert_eq!(logged, [said.as_str(), said.as_str()]);

    // It is saved with its state, and read back the same.
    let document = studio.workspace.document().ok_or("no document")?;
    let data = document.authoring().snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let text = visual::document::encode(&data).map_err(|error| error.problem.message())?;
    let written = " > float 2 log \"entered\" show variable ";
    assert!(text.contains("breakpoint when variable "), "{text}");
    assert!(text.contains(written), "{text}");
    let read = visual::document::decode(&text).map_err(|error| error.problem.message())?;
    assert_eq!(read.symbols, data.symbols);

    write(&mut studio, Written::Switch(target, false));
    let standing = studio.points().first().map(|held| held.standing);
    assert_eq!(standing, Some(Standing::Off));
    assert!(studio.breakpoints().is_empty());
    write(&mut studio, Written::All(true));
    assert_eq!(studio.breakpoints().len(), 1);

    let say = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(ContentMsg::Tree(message))));
    };
    say(&mut studio, TreeMsg::RemoveVariable(0));
    let standing = studio.points().first().map(|held| held.standing);
    let gone = Standing::Invalid("it reads a value that is gone");
    assert_eq!(standing, Some(gone));
    say(&mut studio, TreeMsg::Breakpoint(false));
    let state = studio.state_at(target).map(|(_, state)| state);
    assert!(state.is_some_and(|state| state.trigger.is_none()));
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
