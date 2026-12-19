//! The game of a project, built and exported by the program from a command
//! line, in both profiles, with and without code written by hand.
//!
//! It needs the official export templates of the engine version, under
//! `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

mod game {
    /// The visual check runs no engine and leaves this out.
    mod with_engine {
        use crate::corpus;
        use crate::support::{Fixture, Made, Outcome};
        use std::fs;
        use std::path::{Path, PathBuf};
        use std::process::{Command, Output, Stdio};
        use std::sync::atomic::AtomicBool;
        use visual::authoring::{Inherited, Refactor};
        use visual::catalog::Form;
        use visual::document::encode;
        use visual::graph::{Kind, Literal, Pin};

        const ENGINE: &str = "GDRUST_GODOT_BIN";
        const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Delivery\"\nrun/main_scene=\"res://main.tscn\"\n";
        const CODED: &str = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://main.gd\" id=\"1\"]\n\n[node name=\"Main\" type=\"Node\"]\nscript = ExtResource(\"1\")\n";
        const VISUAL: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Greeter\"]\n";
        const MIXED: &str =
            "extends Node\nfunc _ready():\n\tprint(\"MIXED \", Functions.add(40, 2))\n";
        const ALONE: &str = "extends Node\nfunc _ready():\n\tprint(\"CODE \", 40 + 2)\n";

        struct Desk {
            root: PathBuf,
            engine: PathBuf,
            templates: PathBuf,
        }

        /// What a run of a program said and whether it ended well.
        struct Said {
            well: bool,
            text: String,
        }

        fn said(output: &Output) -> Said {
            let texts = [&output.stdout, &output.stderr].map(|held| String::from_utf8_lossy(held));
            Said {
                well: output.status.success(),
                text: texts.concat().replace("\r\n", "\n"),
            }
        }

        fn slashes(path: &Path) -> String {
            path.to_string_lossy().replace('\\', "/")
        }

        impl Desk {
            fn open() -> Made<Self> {
                let target = std::path::absolute(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
                )?;
                let root = target.join("editor-delivery");
                for name in ["code", "visual", "mixed", "out"] {
                    let folder = root.join(name);
                    if folder.exists() {
                        fs::remove_dir_all(&folder)?;
                    }
                    fs::create_dir_all(folder)?;
                }
                fs::create_dir_all(root.join("state/build"))?;
                let templates = std::env::var_os("FRAMEWORKS_AOT_TEMPLATES");
                Ok(Self {
                    root,
                    engine: std::env::var_os(ENGINE)
                        .ok_or("GDRUST_GODOT_BIN is not set")?
                        .into(),
                    templates: templates.map_or_else(|| target.join("templates"), PathBuf::from),
                })
            }

            fn project(&self, name: &str, scene: &str, files: &[(&str, &str)]) -> Outcome {
                let folder = self.root.join(name);
                let mut preset = String::from(
                    "[preset.0]\nname=\"Game\"\nplatform=\"Windows Desktop\"\nrunnable=true\nexport_filter=\"all_resources\"\nexport_path=\"\"\nscript_export_mode=2\n\n[preset.0.options]\nbinary_format/architecture=\"x86_64\"\n",
                );
                for kind in ["debug", "release"] {
                    let file = ["windows_", kind, "_x86_64.exe"].concat();
                    let file = slashes(&self.templates.join(file));
                    preset.extend(["custom_template/", kind, "=\"", &file, "\"\n"]);
                }
                let fixed = [
                    ("project.godot", PROJECT),
                    ("main.tscn", scene),
                    ("export_presets.cfg", &*preset),
                ];
                for (file, text) in fixed.iter().chain(files) {
                    fs::write(folder.join(file), text)?;
                }
                Ok(())
            }

            /// The program itself, with the folder of this test as its own.
            fn editor(&self, command: &str, project: &str, more: &[&str]) -> Made<Said> {
                let mut editor = Command::new(env!("CARGO_BIN_EXE_editor"));
                editor.arg(command).arg("--project");
                editor.arg(self.root.join(project)).arg("--godot");
                editor.arg(&self.engine).args(more).stdin(Stdio::null());
                editor.env("FRAMEWORKS_STATE", self.root.join("state"));
                editor.current_dir(&self.root);
                Ok(said(&editor.output()?))
            }

            fn exported(&self, project: &str, profile: &str) -> Made<Said> {
                let output = self.game(project, profile);
                let output = output.to_string_lossy().into_owned();
                let more = [
                    "--profile",
                    profile,
                    "--preset",
                    "Game",
                    "--output",
                    &output,
                    "--trust",
                ];
                self.editor("export", project, &more)
            }

            fn game(&self, project: &str, profile: &str) -> PathBuf {
                let name = [project, "-", profile].concat();
                self.root.join("out").join(name).join("game.exe")
            }

            /// Play what was exported with the project out of its reach.
            fn played(&self, project: &str, profile: &str) -> Made<Said> {
                let [here, away] = [project, "away"].map(|name| self.root.join(name));
                fs::rename(&here, &away)?;
                let game = self.game(project, profile);
                let folder = game.parent().ok_or("no folder")?;
                let log = folder.join("run.log");
                let played = Command::new(&game)
                    .args(["--headless", "--quit-after", "4", "--log-file"])
                    .arg(&log)
                    .current_dir(folder)
                    .env_remove(ENGINE)
                    .output();
                fs::rename(&away, &here)?;
                Ok(Said {
                    well: played?.status.success(),
                    text: fs::read_to_string(log)?.replace("\r\n", "\n"),
                })
            }
        }

        /// A document with one class that greets when it enters the tree.
        fn greeter(desk: &Desk) -> Made<String> {
            let store = desk.root.join("state/build");
            let cancel = AtomicBool::new(false);
            let held = builder::stored(&store, Some(&desk.engine), &cancel);
            let catalog = match held.filter(|held| held.current) {
                Some(held) => held.catalog,
                None => builder::refresh(&store, Some(&desk.engine), &cancel)?,
            };
            let found =
                catalog.member("Node", "_ready", |form| matches!(form, Form::Method { .. }));
            let (owner, entry) = found.ok_or("no method")?;
            let offer = catalog.offer(owner, entry).ok_or("not offered")?;
            let mut fixture = Fixture::new(77)?;
            let class = fixture.class("Greeter")?;
            let made = fixture.commit(&Refactor::Override {
                class,
                inherited: Inherited::Offered(Box::new(offer)),
            })?;
            let graph = made.graph.ok_or("nothing was overridden")?;
            let session = fixture.authoring.session(graph).ok_or("no graph")?;
            let mut nodes = session.graph().nodes();
            let entry = nodes.find(|node| matches!(node.kind(), Kind::Entry(_)));
            let entry = entry.map(|node| node.id());
            drop(nodes);
            let entry = entry.ok_or("no entry")?;
            let hello = fixture.literal_in(graph, Literal::Text("VISUAL 42".into()))?;
            let print = fixture.place_in(graph, Kind::Print)?;
            fixture.connect_in(graph, (hello, Pin::Value), (print, Pin::Message))?;
            fixture.connect_in(graph, (entry, Pin::Next), (print, Pin::Enter))?;
            let data = fixture
                .authoring
                .snapshot()
                .map_err(|error| error.message())?;
            Ok(encode(&data).map_err(|error| error.problem.message())?)
        }

        #[test]
        fn games_are_delivered_whole_or_not_at_all() -> Outcome {
            let desk = Desk::open()?;
            let corpus = corpus::document()?.snapshot();
            let corpus = corpus.map_err(|error| error.message())?;
            let corpus = encode(&corpus).map_err(|error| error.problem.message())?;
            desk.project("code", CODED, &[("main.gd", ALONE)])?;
            desk.project("visual", VISUAL, &[("greeter.fwdoc", &greeter(&desk)?)])?;
            let files = [("main.gd", MIXED), ("corpus.fwdoc", &*corpus)];
            desk.project("mixed", CODED, &files)?;

            // Nobody allowed this project to run.
            let refused = desk.editor("compile", "mixed", &["--profile", "debug"])?;
            assert!(
                !refused.well && refused.text.contains("--trust"),
                "{}",
                refused.text
            );
            assert!(!desk.root.join("mixed/frameworks_generated").exists());

            let trusted = ["--profile", "debug", "--trust"];
            let compiled = desk.editor("compile", "mixed", &trusted)?;
            assert!(compiled.well, "{}", compiled.text);
            for (project, profile, word) in [
                ("mixed", "debug", "MIXED 42"),
                ("mixed", "release", "MIXED 42"),
                ("visual", "debug", "VISUAL 42"),
                ("visual", "release", "VISUAL 42"),
                ("code", "debug", "CODE 42"),
                ("code", "release", "CODE 42"),
            ] {
                let made = desk.exported(project, profile)?;
                assert!(made.well, "{project} {profile}: {}", made.text);
                let played = desk.played(project, profile)?;
                assert!(played.well, "{project} {profile}: {}", played.text);
                let lines: Vec<_> = played.text.lines().collect();
                assert!(
                    lines.contains(&word),
                    "{project} {profile}: {}",
                    played.text
                );
                let wrong = lines.iter().any(|line| line.contains("ERROR"));
                assert!(!wrong, "{project} {profile}: {}", played.text);
            }

            // A game that is there is not replaced unless it is asked for, and
            // one that fails leaves it.
            let game = desk.game("mixed", "debug");
            let before = fs::read(&game)?;
            let again = desk.exported("mixed", "debug")?;
            assert!(
                !again.well && again.text.contains("already"),
                "{}",
                again.text
            );
            let document = desk.root.join("mixed/corpus.fwdoc");
            fs::write(&document, "not a document")?;
            let output = game.to_string_lossy().into_owned();
            let replacing = [
                "--profile",
                "debug",
                "--preset",
                "Game",
                "--output",
                &output,
                "--trust",
                "--replace",
            ];
            let broken = desk.editor("export", "mixed", &replacing)?;
            assert!(
                !broken.well && broken.text.contains("corpus.fwdoc"),
                "{}",
                broken.text
            );
            fs::write(&document, &corpus)?;
            let project = desk.root.join("mixed/export_presets.cfg");
            let presets = fs::read_to_string(&project)?;
            fs::write(&project, presets.replace("_debug_", "_absent_"))?;
            let lacking = desk.editor("export", "mixed", &replacing)?;
            assert!(
                !lacking.well && lacking.text.contains("template"),
                "{}",
                lacking.text
            );
            assert!(
                fs::read(&game)? == before,
                "a failed export changed the game"
            );
            assert!(desk.played("mixed", "debug")?.text.contains("MIXED 42"));
            let left = fs::read_dir(game.parent().ok_or("no folder")?)?;
            for entry in left {
                let name = entry?.file_name();
                assert!(
                    !name.to_string_lossy().starts_with('.'),
                    "{name:?} was left"
                );
            }
            fs::write(&project, presets)?;
            let replaced = desk.editor("export", "mixed", &replacing)?;
            assert!(replaced.well, "{}", replaced.text);
            Ok(())
        }
    }
}
