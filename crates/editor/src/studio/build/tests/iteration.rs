//! Edit → Compile → Play, measured through the editor's own request pipeline
//! on a disposable game whose main node calls the generated function, checks
//! its result and says so. It is a measurement and runs on request:
//!
//! `cargo test --release --locked -p editor edit_compile_play -- --ignored --nocapture`
//!
//! As shipped, with `frameworks_development.dll` beside the test binary.
//!
//! `FRAMEWORKS_ITERATION` holds `size:profile:samples` items separated by
//! commas; without it, the exploratory baseline is taken. What differs from the
//! interface is that no event loop delivers the replies of the workers.

#[path = "../../../../../builder/tests/engine/fixtures.rs"]
mod consumers;
mod fixtures;
mod window;

use crate::studio::build::timing::{self, End, Timed, Timings};
use crate::studio::build::{Msg, Next};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::files::Action;
use crate::studio::{Message, Studio, run};
use fixtures::{Fixture, Made, Size};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use visual::graph::{Edit, Literal, Position, SymbolId};

const PLAN: &str = "small:debug:5,medium:debug:5,large:debug:5,medium:release:5";

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Frameworks iteration\"\nrun/main_scene=\"res://main.tscn\"\n\n[display]\nwindow/size/mode=1\nwindow/size/no_focus=true\n";

/// Added for a run that must not show a window: the game draws nothing, opens no
/// audio device and still runs its code. The protocol keeps the window.
const HIDDEN: &str =
    "display_server/driver.windows=\"headless\"\n\n[audio]\ndriver/driver=\"Dummy\"\n";

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"IterationProbe\"]\n";

/// Longer than any build measured here.
const PATIENCE: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// The first build, into an empty store.
    Cold,
    /// Another literal inside one function.
    Logic,
    /// Another function declared in place of the last one declared.
    Structural,
    /// Nothing changed.
    None,
    /// A node moved.
    Layout,
    /// A value of the placed node changed in its scene, as an inspector does.
    Inspector,
}

impl Change {
    /// Whether a run after this change takes the build as it stands.
    const fn reuses(self) -> bool {
        matches!(self, Self::None | Self::Layout | Self::Inspector)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Logic => "logic",
            Self::Structural => "structural",
            Self::None => "none",
            Self::Layout => "layout",
            Self::Inspector => "inspector",
        }
    }
}

/// One document open in an editor, with the game that runs what it builds.
struct Bench {
    studio: Studio,
    fixture: Fixture,
    state: PathBuf,
    /// What `probe` answers, as the document stands.
    expected: i64,
    declared: Option<SymbolId>,
    sample: u32,
}

/// The microseconds of every stage of one attempt.
type Attempt = BTreeMap<String, Option<u128>>;

impl Bench {
    fn open(size: Size, release: bool, state: PathBuf, engine: &Path, extra: &str) -> Made<Self> {
        match fs::remove_dir_all(&state) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let game = state.join("game");
        fs::create_dir_all(&game)?;
        fs::write(game.join("project.godot"), [PROJECT, extra].concat())?;
        fs::write(game.join("main.tscn"), SCENE)?;
        consumers::place(&game)?;
        let fixture = fixtures::build(size)?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.build.store = Some(state.join("build"));
        studio.build.timings = Timings(Some(state.join("timings.tsv")));
        studio.prefs.engine = Some(engine.to_path_buf());
        studio.choose_project(Some(game.clone()));
        studio.allow_project()?;
        let key = studio
            .workspace
            .adopt(&fixture.data, String::from("iteration"), None)
            .map_err(|error| error.message())?;
        let tab = studio.workspace.tab(key, fixture.graph.number());
        studio.workspace.open(tab);
        // Only a document of the project is built into it.
        super::housed(&mut studio, &game)?;
        if release {
            drop(studio.update(Message::Build(Msg::Profile)));
        }
        Ok(Self {
            studio,
            fixture,
            state,
            expected: fixtures::FIRST,
            declared: None,
            sample: 0,
        })
    }

    /// Make the change and say how long the editor took to take it.
    fn edit(&mut self, change: Change) -> Made<Duration> {
        self.sample += 1;
        let started = Instant::now();
        match change {
            Change::Cold | Change::None => {}
            Change::Logic => {
                self.expected = 1_000 + i64::from(self.sample);
                let value = Literal::Integer(self.expected);
                self.on_probe(Edit::Literal(self.fixture.literal, value))?;
            }
            Change::Layout => {
                let to = Position::new(40, 40 + i32::try_from(self.sample)?);
                self.on_probe(Edit::Move(self.fixture.literal, to))?;
            }
            Change::Inspector => {
                let value = ["process_priority = ", &self.sample.to_string(), "\n"].concat();
                fs::write(self.state.join("game/main.tscn"), [SCENE, &value].concat())?;
            }
            Change::Structural => self.redeclare()?,
        }
        Ok(started.elapsed())
    }

    fn on_probe(&mut self, edit: Edit) -> Made<()> {
        let document = self.studio.workspace.document().ok_or("no document")?;
        let tab = self
            .studio
            .workspace
            .tab(document.key(), self.fixture.graph.number());
        self.studio.workspace.open(tab);
        let revision = self.studio.workspace.session().revision();
        let editing = self
            .studio
            .workspace
            .edit()
            .map_err(|error| error.message())?;
        editing
            .apply(revision, edit)
            .map_err(|error| error.message())?;
        Ok(())
    }

    /// Declare a function of a name never used, in place of the last one.
    fn redeclare(&mut self) -> Made<()> {
        if let Some(previous) = self.declared.take() {
            drop(self.studio.update(Message::Declare(Act::Delete(previous))));
            if self.studio.files.dialog.is_some() {
                drop(self.studio.update(Message::File(Action::Confirm)));
            }
        }
        let act = Act::Create(NewSymbol::Function);
        drop(self.studio.update(Message::Declare(act)));
        let made = self.studio.declarations.selected();
        self.declared = Some(made.ok_or("no function was declared")?);
        let name = ["step_", &self.sample.to_string()].concat();
        drop(self.studio.update(Message::Declare(Act::Name(name))));
        drop(self.studio.update(Message::Declare(Act::CommitName)));
        Ok(())
    }

    /// Ask to run what stands, and wait until the game says it is ready.
    fn run(&mut self) -> Made<Duration> {
        let game = self.state.join("game");
        fs::write(game.join("expected.txt"), self.expected.to_string())?;
        let log = self.state.join("engine.log");
        match fs::remove_file(&log) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let started = Instant::now();
        self.studio.run.start_waiting();
        let work = self.studio.admit(true).ok_or("no request was taken")?;
        let token = work.token();
        let finished = work.run();
        let Next::Commit(committal) = self.studio.conclude(token, finished) else {
            return Err(self.said("the build was not accepted"));
        };
        let activated = committal.run();
        let Next::Install(installation) = self.studio.committed(token, activated) else {
            return Err(self.said("the library was not activated"));
        };
        let installed = installation.run();
        let Next::Launch(library) = self.studio.installed(token, installed) else {
            return Err(self.said("the library was not installed"));
        };
        let lease = Arc::downgrade(&library);
        let session = self.studio.launch_run(library);
        let ready = self.ready(&log, started);
        drop(self.studio.update(Message::Run(run::Msg::Stop)));
        drop(session);
        // The project stays locked until the game has really ended.
        let ending = Instant::now();
        while lease.upgrade().is_some() {
            if ending.elapsed() > PATIENCE {
                return Err("the game did not end".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        ready
    }

    fn said(&self, what: &str) -> Box<dyn std::error::Error> {
        let lines: Vec<&str> = self
            .studio
            .build
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        [what, " · ", self.studio.status, " · ", &lines.join(" | ")]
            .concat()
            .into()
    }

    fn ready(&self, log: &Path, started: Instant) -> Made<Duration> {
        let marker = ["READY ", &self.expected.to_string()].concat();
        while started.elapsed() < PATIENCE {
            let said: String = fs::read_to_string(log).into_iter().collect();
            if said.lines().any(|line| line.trim() == marker) {
                return Ok(started.elapsed());
            }
            if said.contains("WRONG ") || said.contains("SCRIPT ERROR") {
                return Err(["the game answered otherwise · ", &said].concat().into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Err("the game never said it was ready".into())
    }

    /// The rows the editor wrote for its newest request.
    fn stages(&self) -> Made<Attempt> {
        let token = self.studio.build.request().to_string();
        let written = fs::read_to_string(self.state.join("timings.tsv"))?;
        let mut held = Attempt::new();
        for row in written.lines() {
            let mut columns = row.split('\t');
            if columns.next() != Some(token.as_str()) {
                continue;
            }
            let stage = columns.next().ok_or("a row without a stage")?;
            let value = columns.next().ok_or("a row without a value")?;
            if stage != timing::END {
                held.insert(stage.to_owned(), value.parse().ok());
            } else if value != End::Launched.name() {
                return Err(["the request ended as ", value].concat().into());
            }
        }
        Ok(held)
    }

    fn attempt(&mut self, change: Change) -> Made<Attempt> {
        let edit = self.edit(change)?;
        let total = self.run()?;
        let mut held = self.stages()?;
        held.insert(String::from("edit"), Some(edit.as_micros()));
        held.insert(String::from("total"), Some(total.as_micros()));
        Ok(held)
    }
}

/// The value at `percent` by nearest rank.
fn percentile(sorted: &[u128], percent: usize) -> Option<u128> {
    let rank = (sorted.len() * percent).div_ceil(100);
    sorted.get(rank.checked_sub(1)?).copied()
}

/// p50 and p95 of every stage, in milliseconds, with how many samples had it
/// and how many reused a generation.
fn summary(attempts: &[Attempt]) -> String {
    let mut stages: BTreeMap<&str, Vec<u128>> = BTreeMap::new();
    for attempt in attempts {
        for (stage, value) in attempt {
            stages.entry(stage).or_default().extend(*value);
        }
    }
    let compiled = attempts
        .iter()
        .filter(|held| held.get(Timed::Cargo.name()).copied().flatten().is_some())
        .count();
    let mut out = [
        "  n ",
        &attempts.len().to_string(),
        ", built by Cargo ",
        &compiled.to_string(),
        "\n",
    ]
    .concat();
    for (stage, mut values) in stages {
        values.sort_unstable();
        let milliseconds = |percent| {
            percentile(&values, percent)
                .map_or_else(|| String::from("N/A"), |value| (value / 1_000).to_string())
        };
        out.push_str(
            &[
                "  ",
                stage,
                " p50 ",
                &milliseconds(50),
                " ms, p95 ",
                &milliseconds(95),
                " ms\n",
            ]
            .concat(),
        );
    }
    out
}

fn measure(plan: &str, root: &Path, engine: &Path, extra: &str) -> Made<()> {
    let mut rows = fs::File::create(root.join("results.tsv"))?;
    let mut report = fs::File::create(root.join("summary.txt"))?;
    rows.write_all(b"size\tprofile\tchange\tsample\tstage\tmicroseconds\n")?;
    // The editor's own stages depend on how it was built.
    report.write_all(if cfg!(debug_assertions) {
        b"editor: unoptimized, not the application as shipped\n"
    } else {
        b"editor: release, as shipped\n"
    })?;
    if !extra.is_empty() {
        report.write_all(b"headless game, outside the protocol: a reference\n")?;
    }
    for item in plan.split(',') {
        let mut fields = item.split(':');
        let (Some(name), Some(profile), Some(samples), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err("an item is size:profile:samples".into());
        };
        let size = Size::named(name).ok_or("a size is small, medium or large")?;
        let samples: u32 = samples.parse()?;
        let release = match profile {
            "debug" => false,
            "release" => true,
            _ => return Err("a profile is debug or release".into()),
        };
        let state = root.join([name, "-", profile].concat());
        let mut bench = Bench::open(size, release, state, engine, extra)?;
        report.write_all(
            [name, " ", profile, " · ", &bench.fixture.counts, "\n"]
                .concat()
                .as_bytes(),
        )?;
        let changes = [
            (Change::Cold, 1),
            (Change::Logic, samples),
            (Change::Structural, samples),
            (Change::None, 1),
            (Change::Layout, 1),
            (Change::Inspector, 1),
        ];
        for (change, times) in changes {
            let mut attempts = Vec::new();
            for sample in 0..times {
                let held = bench.attempt(change)?;
                for (stage, value) in &held {
                    let value = value.map_or_else(|| String::from("N/A"), |held| held.to_string());
                    let row = [
                        name,
                        profile,
                        change.name(),
                        &sample.to_string(),
                        stage,
                        &value,
                    ]
                    .join("\t");
                    rows.write_all([&row, "\n"].concat().as_bytes())?;
                }
                let cargo = held.get(Timed::Cargo.name()).copied().flatten();
                if change.reuses() && cargo.is_some() {
                    return Err("a change that reuses the build ran Cargo".into());
                }
                attempts.push(held);
            }
            let block = [
                name,
                " ",
                profile,
                " ",
                change.name(),
                "\n",
                &summary(&attempts),
            ]
            .concat();
            report.write_all(block.as_bytes())?;
            rows.flush()?;
            report.flush()?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "a measurement, run on request"]
fn edit_compile_play_is_measured() -> Made<()> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let engine = PathBuf::from(engine);
    let (folder, extra) = match std::env::var_os("FRAMEWORKS_ITERATION_HEADLESS") {
        Some(_) => ("../../target/iteration-reference", HIDDEN),
        None => ("../../target/iteration", ""),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    fs::create_dir_all(&root)?;
    let root = std::path::absolute(root)?;
    let plan = match std::env::var("FRAMEWORKS_ITERATION") {
        Ok(held) => held,
        Err(_) => PLAN.to_owned(),
    };
    measure(&plan, &root, &engine, extra)
}

#[test]
fn percentiles_are_taken_by_nearest_rank() {
    let twenty: Vec<u128> = (1..=20).collect();
    assert_eq!(percentile(&twenty, 50), Some(10));
    assert_eq!(percentile(&twenty, 95), Some(19));
    assert_eq!(percentile(&[7, 9, 11, 13, 15], 95), Some(15));
    assert_eq!(percentile(&[], 50), None);
}
