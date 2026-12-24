use super::*;
use crate::studio::run::sites::Sites;
use crate::studio::run::worker::Before;
use debugger::{Frame, Launch};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn session() -> std::io::Result<Handle> {
    let launch = Launch {
        program: PathBuf::from("cmd"),
        arguments: ["/c", "exit 0"].iter().map(Into::into).collect(),
        log: PathBuf::from("NUL"),
        library: None,
        symbols: Vec::new(),
        pause: Arc::new(AtomicBool::new(false)),
    };
    Handle::start(
        launch,
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before::default(),
        None,
    )
}

/// Two running games, the first selected, and the token of each.
fn two_games() -> Result<(Studio, u64, u64), Box<dyn std::error::Error>> {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let mut tokens = Vec::new();
    for number in 1..=2 {
        if number > 1 {
            studio.run.add_game(number);
        }
        studio.run.worker = Some(session()?);
        studio.run.standing = Standing::Running;
        studio.run.token = studio.run.issue();
        tokens.push(studio.run.token);
    }
    studio.run.choose(1);
    let mut tokens = tokens.into_iter();
    let first = tokens.next().ok_or("no first")?;
    let second = tokens.next().ok_or("no second")?;
    Ok((studio, first, second))
}

fn stopped(stop: Stop, instance: Option<u64>) -> Event {
    Event::Stopped {
        stop,
        instance,
        levels: Vec::new(),
        lived: Vec::new(),
        passed: Vec::new(),
        unresolved: Vec::new(),
    }
}

fn held(instance: u64) -> Event {
    let frame = Frame {
        thread: 1,
        address: 1,
        function: None,
        file: None,
        line: None,
        library: None,
    };
    stopped(Stop::Stepped { frame }, Some(instance))
}

fn shown(studio: &Studio) -> Vec<(u32, &'static str, bool)> {
    let games = studio.run.games().into_iter();
    games
        .map(|game| (game.number, game.standing, game.selected))
        .collect()
}

#[test]
fn what_one_session_says_is_of_its_game_alone() -> Outcome {
    let (mut studio, first, second) = two_games()?;
    // A game that comes to a stop while the selected one runs is selected.
    drop(studio.heard_of(second, held(7)));
    assert_eq!(
        shown(&studio),
        [(1, "Running", false), (2, "Stopped", true)]
    );
    assert_eq!(studio.run.instances, [7]);
    drop(studio.update(Message::Run(Msg::Instance(Some(7)))));
    // Another stop leaves what is being looked at where it is.
    drop(studio.heard_of(first, held(9)));
    assert_eq!(
        shown(&studio),
        [(1, "Stopped", false), (2, "Stopped", true)]
    );
    assert_eq!(studio.run.instances, [7]);
    assert_eq!(studio.status, ANOTHER_HELD);
    drop(studio.update(Message::Run(Msg::Game(1))));
    assert_eq!(studio.run.instances, [9]);
    assert_eq!(studio.run.only, None);
    let place = studio.run.stopped.as_ref().ok_or("not held")?;
    assert_eq!(place.instance, Some(9));
    drop(studio.update(Message::Run(Msg::Game(2))));
    assert_eq!(studio.run.only, Some(7));
    Ok(())
}

#[test]
fn going_on_or_stopping_one_game_leaves_the_other() -> Outcome {
    let (mut studio, first, second) = two_games()?;
    drop(studio.heard_of(first, held(1)));
    drop(studio.heard_of(second, held(2)));
    drop(studio.update(Message::Run(Msg::Game(2))));
    drop(studio.update(Message::Run(Msg::StepOver)));
    assert_eq!(
        shown(&studio),
        [(1, "Stopped", false), (2, "Running", true)]
    );
    drop(studio.update(Message::Run(Msg::StopGame)));
    assert_eq!(shown(&studio), [(1, "Stopped", false), (2, "Ended", true)]);
    assert!(studio.run.active(), "one game is still there");
    // Asked again of the game that ended, nothing else is touched.
    drop(studio.update(Message::Run(Msg::StopGame)));
    assert_eq!(shown(&studio), [(1, "Stopped", false), (2, "Ended", true)]);
    // What the ended session still had to say reaches nobody.
    drop(studio.heard_of(second, held(5)));
    assert_eq!(shown(&studio), [(1, "Stopped", false), (2, "Ended", true)]);
    // Run does not build over a game that is running.
    drop(studio.update(Message::Run(Msg::Start)));
    assert_eq!(
        studio.status,
        "Other games are still running · Stop ends them all"
    );
    drop(studio.update(Message::Run(Msg::Stop)));
    assert!(!studio.run.active());
    assert_eq!(shown(&studio), [(1, "Ended", false), (2, "Ended", true)]);
    Ok(())
}

#[test]
fn a_game_that_ends_keeps_what_another_said_as_it_ended() -> Outcome {
    let (mut studio, first, second) = two_games()?;
    drop(studio.heard_of(second, stopped(Stop::Exited(3), None)));
    assert_eq!(shown(&studio), [(1, "Running", true), (2, "Ended", false)]);
    drop(studio.heard_of(first, stopped(Stop::Exited(0), None)));
    let said = studio.build.lines.iter().map(|line| line.text.as_str());
    let said: Vec<&str> = said.filter(|line| line.starts_with("Game ")).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(!studio.run.active());
    Ok(())
}

#[test]
fn arguments_are_apart_at_spaces_and_quotes_hold_them() {
    assert!(arguments("   ").is_empty());
    assert_eq!(
        arguments(" --server  --port=7000"),
        ["--server", "--port=7000"]
    );
    assert_eq!(
        arguments("--name \"Player one\" --tag=\"\" \"\""),
        ["--name", "Player one", "--tag=", ""]
    );
}

#[test]
fn a_run_starts_at_least_one_game_and_no_more_than_its_limit() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    drop(studio.update(Message::Run(Msg::RemoveGame(0))));
    assert_eq!(studio.run.launches.len(), 1);
    for _ in 0..GAMES + 2 {
        drop(studio.update(Message::Run(Msg::AddGame)));
    }
    assert_eq!(studio.run.launches.len(), GAMES);
    drop(studio.update(Message::Run(Msg::Arguments(1, String::from("--a")))));
    drop(studio.update(Message::Run(Msg::RemoveGame(0))));
    let first = studio.run.launches.first().map(String::as_str);
    assert_eq!(first, Some("--a"));
    Ok(())
}
