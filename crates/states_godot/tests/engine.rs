//! The runner in a running engine, linked into a game's library that has no
//! content of the other cores.

/// The visual check runs no engine and leaves this out.
mod with_engine {
    use std::error::Error;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    type Made = Result<(), Box<dyn Error>>;

    const ENGINE: &str = "GDRUST_GODOT_BIN";
    const COST: &str = "STATES_CHECK_COST";
    const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"StatesCheck\"\nrun/main_scene=\"res://main.tscn\"\n";
    const EXTENSION: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = 4.8\n\n[libraries]\nwindows.x86_64 = \"res://states_check.dll\"\n";
    const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Guard\"\nauto_start = false\nauto_tick = false\n\n[node name=\"Timer\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Timer\"\nauto_start = false\nauto_tick = false\n\n[node name=\"Doomed\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Doomed\"\nauto_start = false\nauto_tick = false\n\n[node name=\"Asking\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Asking\"\nauto_start = false\nauto_tick = false\n\n[node name=\"Watch\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Guard\"\nauto_start = false\nauto_tick = false\n";
    const TRADE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\n[node name=\"Dialogue\" type=\"DialogueRunner\" parent=\"Hero\"]\nbag = NodePath(\"../Bag\")\njournal = NodePath(\"../Journal\")\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Stall\"\nauto_start = false\nauto_tick = false\nbag = NodePath(\"../Bag\")\njournal = NodePath(\"../Journal\")\ndialogue = NodePath(\"../Dialogue\")\n";
    const LOOK: &str = "[gd_scene load_steps=3 format=3]\n\n[sub_resource type=\"BoxShape3D\" id=\"wall\"]\nsize = Vector3(0.2, 4, 5.5)\n\n[sub_resource type=\"NavigationMesh\" id=\"ground\"]\nvertices = PackedVector3Array(-20, 0, -20, 20, 0, -20, 20, 0, 20, -20, 0, 20)\npolygons = [PackedInt32Array(0, 1, 2, 3)]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Ground\" type=\"NavigationRegion3D\" parent=\".\"]\nnavigation_mesh = SubResource(\"ground\")\n\n[node name=\"Wall\" type=\"StaticBody3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1.5, 1, -3.75)\ncollision_layer = 2\n\n[node name=\"Shape\" type=\"CollisionShape3D\" parent=\"Wall\"]\nshape = SubResource(\"wall\")\n\n[node name=\"Foe\" type=\"Node3D\" parent=\".\" groups=[\"foes\"]]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, -5)\n\n[node name=\"Hero\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Scout\"\nauto_start = false\nshow_queries = true\n";
    /// A look that is also offered a damaged record.
    const LOOKING: [&str; 2] = ["a query is still looking", "the saved state was refused"];
    /// Two more askers for the crowd.
    const MORE: &str = "\n[node name=\"Second\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Second\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Second\"]\ntree_name = \"Scout\"\nauto_start = false\n\n[node name=\"Third\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Third\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Third\"]\ntree_name = \"Scout\"\nauto_start = false\n";
    const GROUND: &str = "[node name=\"Ground\" type=\"NavigationRegion3D\" parent=\".\"]\nnavigation_mesh = SubResource(\"ground\")\n\n";
    const FLAT: &str = "[gd_scene load_steps=4 format=3]\n\n[sub_resource type=\"RectangleShape2D\" id=\"blind\"]\nsize = Vector2(10, 30)\n\n[sub_resource type=\"CircleShape2D\" id=\"post\"]\nradius = 5.0\n\n[sub_resource type=\"NavigationPolygon\" id=\"ground\"]\nvertices = PackedVector2Array(-1000, -1000, 1000, -1000, 1000, 1000, -1000, 1000)\npolygons = [PackedInt32Array(0, 1, 2, 3)]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Ground\" type=\"NavigationRegion2D\" parent=\".\"]\nnavigation_polygon = SubResource(\"ground\")\n\n[node name=\"Blind\" type=\"StaticBody2D\" parent=\".\"]\nposition = Vector2(100, 0)\ncollision_layer = 2\n\n[node name=\"Shape\" type=\"CollisionShape2D\" parent=\"Blind\"]\nshape = SubResource(\"blind\")\n\n[node name=\"Post\" type=\"StaticBody2D\" parent=\".\"]\nposition = Vector2(229, 71)\ncollision_layer = 2\n\n[node name=\"Shape\" type=\"CollisionShape2D\" parent=\"Post\"]\nshape = SubResource(\"post\")\n\n[node name=\"Foe\" type=\"Node2D\" parent=\".\" groups=[\"foes\"]]\nposition = Vector2(300, 0)\n\n[node name=\"Hero\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Stalk\"\nauto_start = false\n";

    /// The library as its sources are now.
    fn built(release: bool) -> Result<PathBuf, Box<dyn Error>> {
        let status = Command::new(env!("CARGO"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "build",
                "--offline",
                "-p",
                "states_godot",
                "--example",
                "states_check",
            ])
            .args(release.then_some("--release"))
            .status()?;
        if !status.success() {
            return Err("the check library did not build".into());
        }
        // Where the build above wrote, which the environment may move.
        let workspace = || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(workspace, PathBuf::from);
        let profile = if release { "release" } else { "debug" };
        Ok(std::path::absolute(target)?.join(profile).join("examples"))
    }

    /// Run the library on `scene` in a project of its own, and read that every
    /// check held.
    fn run(
        name: &str,
        scene: &str,
        mode: Option<(&str, &str)>,
        expected: &[&str],
    ) -> Result<String, Box<dyn Error>> {
        let engine = std::env::var_os(ENGINE).ok_or("GDRUST_GODOT_BIN names no engine")?;
        let measuring = mode.is_some_and(|(name, _)| name == COST);
        // Costs are those of the library a game ships.
        let built = built(measuring)?;
        let project = built.join(name);
        fs::create_dir_all(project.join(".godot"))?;
        fs::copy(
            built.join("states_check.dll"),
            project.join("states_check.dll"),
        )?;
        for (file, text) in [
            ("project.godot", PROJECT),
            ("states_check.gdextension", EXTENSION),
            // Listed up front: the first import of a library crashes Godot.
            (
                ".godot/extension_list.cfg",
                "res://states_check.gdextension\n",
            ),
            ("main.tscn", scene),
        ] {
            fs::write(project.join(file), text)?;
        }
        let mut command = Command::new(engine);
        // One physics frame a frame, however fast the machine runs.
        command.args([
            "--headless",
            "--fixed-fps",
            "60",
            "--quit-after",
            match mode {
                _ if measuring => "4000",
                // Each round of the tree takes a frame a tick.
                Some(("STATES_CHECK_SAID", _)) => "1000",
                // It watches for seconds on end.
                Some((_, "watch")) | Some(("STATES_CHECK_PREY", _)) => "600",
                _ => "100",
            },
            "--path",
        ]);
        command.arg(&project);
        command
            .env_remove("STATES_CHECK_TRADE")
            .env_remove("STATES_CHECK_LOOK")
            .env_remove("STATES_CHECK_REENTRY")
            .env_remove("STATES_CHECK_SAID")
            .env_remove("STATES_CHECK_CAST")
            .env_remove("STATES_CHECK_ALONE")
            .env_remove("STATES_CHECK_PREY")
            .env_remove(COST);
        if let Some((mode, value)) = mode {
            command.env(mode, value);
        }
        let output = command.output()?;
        let said = [&output.stdout, &output.stderr].map(|held| String::from_utf8_lossy(held));
        let said = said.concat();
        assert!(said.contains("ok states_passed"), "{said}");
        assert!(!said.contains("FAIL "), "{said}");
        let unexpected = |line: &str| !expected.iter().any(|expected| line.contains(expected));
        let errors = said
            .lines()
            .filter(|line| line.contains("ERROR:") && unexpected(line));
        assert_eq!(errors.count(), 0, "{said}");
        assert!(output.status.success(), "{said}");
        Ok(said)
    }

    #[test]
    fn a_query_keeps_the_actor_it_found_in_the_engine() -> Made {
        const HUNT: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Hunt\"\nauto_start = false\n\n[node name=\"Far\" type=\"Node3D\" parent=\".\" groups=[\"prey\"]]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 30, 0, 0)\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Far\"]\n\n[node name=\"Near\" type=\"Node3D\" parent=\".\" groups=[\"prey\"]]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, 0)\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Near\"]\n\n[node name=\"Stone\" type=\"Node3D\" parent=\".\"]\n";
        let refused = ["a query found a node of no actor"];
        let mode = Some(("STATES_CHECK_PREY", "1"));
        run("states_check_prey", HUNT, mode, &refused)?;
        Ok(())
    }

    #[test]
    fn a_runner_works_in_the_engine_without_the_other_cores() -> Made {
        let refused = [
            "this frame has advanced the tree",
            "the saved state was refused",
            "there is no running tree to save",
            "a state could not look for a place",
            "the runner could not look for a place",
        ];
        let said = run("states_check_project", SCENE, None, &refused)?;
        for told in [
            "STATES: a state could not look for a place: query \"Nowhere\": no query has that name.",
            "STATES: the runner could not look for a place: query \"Nowhere\": no query has that name.",
            "STATES: the runner could not look for a place: query \"Flank\": no 3D node is the runner or above it.",
            "STATES: the runner could not look for a place: query \"Surround\": no 2D node is the runner or above it.",
        ] {
            assert!(said.contains(told), "not said: {told}");
        }
        Ok(())
    }

    #[test]
    fn a_tree_talks_pays_and_starts_a_quest_in_the_engine() -> Made {
        let mode = Some(("STATES_CHECK_TRADE", "1"));
        // A value read from the game refuses to be written.
        // So do a damaged record and a save before an ended talk is taken.
        let refused = [
            "the variable could not be written",
            "the saved state was refused",
            "there is no running tree to save",
            "the tree reads items and there is no ItemBag",
            "the tree reads quests and there is no QuestJournal",
        ];
        run("states_trade_project", TRADE, mode, &refused)?;
        Ok(())
    }

    #[test]
    fn a_state_waits_for_the_cast_it_aimed() -> Made {
        const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Prey\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Prey\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Hunt\"\nauto_start = false\nauto_tick = false\n";
        let mode = Some(("STATES_CHECK_CAST", "1"));
        run("states_cast_project", SCENE, mode, &[])?;
        Ok(())
    }

    /// With nobody connected the signals of the cores' nodes build nothing; a receiver costs
    /// the one block of the engine binding.
    #[test]
    fn a_signal_costs_nothing_with_nobody_connected() -> Made {
        const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\n[node name=\"Dialogue\" type=\"DialogueRunner\" parent=\"Hero\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Guard\"\nauto_start = false\nauto_tick = false\n";
        let mode = Some(("STATES_CHECK_SAID", "1"));
        // The tree may refuse nothing, and a stopped run says so of its event.
        run("states_said_project", SCENE, mode, &[])?;
        Ok(())
    }

    #[test]
    fn listeners_call_back_while_the_game_is_at_work() -> Made {
        const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\nbag = NodePath(\"../Bag\")\n\n[node name=\"Dialogue\" type=\"DialogueRunner\" parent=\"Hero\"]\nbag = NodePath(\"../Bag\")\njournal = NodePath(\"../Journal\")\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Guard\"\nauto_start = false\nauto_tick = false\nbag = NodePath(\"../Bag\")\njournal = NodePath(\"../Journal\")\ndialogue = NodePath(\"../Dialogue\")\n";
        // A body for each node that a listener frees from under it.
        const LEAVING: &str = "\n[node name=\"Packed\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Packed\"]\n\n[node name=\"Bag\" type=\"ItemBag\" parent=\"Packed\"]\n\n[node name=\"Logged\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Logged\"]\n\n[node name=\"Journal\" type=\"QuestJournal\" parent=\"Logged\"]\n\n[node name=\"Spoken\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Spoken\"]\n\n[node name=\"Dialogue\" type=\"DialogueRunner\" parent=\"Spoken\"]\n\n[node name=\"Thinking\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Thinking\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Thinking\"]\ntree_name = \"Guard\"\nauto_start = false\nauto_tick = false\n\n[node name=\"Shared\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Shared\"]\n\n[node name=\"Bag\" type=\"ItemBag\" parent=\"Shared\"]\n\n[node name=\"Dialogue\" type=\"DialogueRunner\" parent=\"Shared\"]\nbag = NodePath(\"../Bag\")\n";
        let mode = Some(("STATES_CHECK_REENTRY", "1"));
        // What is asked to write while the game is at work says so, and so does
        // the engine binding asked to free a node from under its own signal.
        let refused = [
            "RPG: the bag is already at work.",
            "RPG: the journal is already at work.",
            "RPG: the conversation is at work and cannot be saved.",
            "gd.rs:909]",
            "Error calling from signal 'items_changed' to callable: 'ItemBag::'",
            "Error calling from signal 'quest_state_changed' to callable: 'QuestJournal::'",
            "Error calling from signal 'dialogue_ended' to callable: 'DialogueRunner::'",
        ];
        let scene = [SCENE, LEAVING].concat();
        let said = run("states_reentry_project", &scene, mode, &refused)?;
        // Nothing but that refusal is raised at that place of the binding.
        let told = said.matches("called free() while a bind() or bind_mut() call is active");
        let told = told.count();
        assert!(told >= 3, "{said}");
        assert_eq!(said.matches("gd.rs:909]").count(), told, "{said}");
        Ok(())
    }

    #[test]
    fn a_tree_looks_for_a_place_in_a_3d_world() -> Made {
        let mode = Some(("STATES_CHECK_LOOK", "1"));
        run("states_look_project", LOOK, mode, &LOOKING)?;
        Ok(())
    }

    #[test]
    fn a_tree_looks_for_a_place_in_a_flat_world() -> Made {
        let refused = ["a query is still looking"];
        let mode = Some(("STATES_CHECK_LOOK", "flat"));
        run("states_flat_project", FLAT, mode, &refused)?;
        Ok(())
    }

    #[test]
    fn two_queries_of_one_runner_each_look_at_their_own_nodes() -> Made {
        let friend = "\n[node name=\"Friend\" type=\"Node2D\" parent=\".\" groups=[\"friends\"]]\nposition = Vector2(-300, 0)\n";
        let refused = ["a query is still looking"];
        let mode = Some(("STATES_CHECK_LOOK", "two"));
        run(
            "states_two_project",
            &[FLAT, friend].concat(),
            mode,
            &refused,
        )?;
        Ok(())
    }

    #[test]
    fn askers_share_a_slower_physics_clock_and_one_leaves() -> Made {
        let refused = ["a query is still looking"];
        let mode = Some(("STATES_CHECK_LOOK", "crowd"));
        let scene = [LOOK, MORE].concat();
        let first = run("states_crowd_project", &scene, mode, &refused)?;
        let again = run("states_crowd_project", &scene, mode, &refused)?;
        // The same world and inputs give the same places.
        let points = |said: &str| {
            said.lines()
                .filter(|line| line.starts_with("points "))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(points(&first), points(&again));
        Ok(())
    }

    #[test]
    fn a_query_is_asked_by_name_from_outside_the_tree() -> Made {
        let scout = "tree_name = \"Scout\"\nauto_start = false\nshow_queries = true\n";
        let guard = "tree_name = \"Guard\"\nauto_start = false\n";
        assert!(LOOK.contains(scout));
        let scene = LOOK.replace(scout, guard);
        let mode = Some(("STATES_CHECK_LOOK", "asked"));
        let refused = [
            "a runner looks only while its tree runs",
            "a query is still looking",
            "the saved state was refused",
            "the runner could not look for a place",
        ];
        // Asking twice at once is refused too.
        let said = run("states_asked_project", &scene, mode, &refused)?;
        for told in [
            "STATES: the runner could not look for a place: query \"Flank\": no node is in its target group \"foes\".",
            "STATES: the runner could not look for a place: query \"Flank\": the query service takes no more requests or cannot place the asker.",
        ] {
            assert!(said.contains(told), "not said: {told}");
        }
        Ok(())
    }

    #[test]
    fn a_seed_and_its_ordinal_repeat_a_drawn_answer() -> Made {
        let scout = "tree_name = \"Scout\"\nauto_start = false\nshow_queries = true\n";
        let guard = "tree_name = \"Guard\"\nauto_start = false\n";
        assert!(LOOK.contains(scout));
        let mode = Some(("STATES_CHECK_LOOK", "seeded"));
        let scene = LOOK.replace(scout, guard);
        run("states_seeded_project", &scene, mode, &[])?;
        Ok(())
    }

    #[test]
    fn a_state_that_keeps_looking_reads_what_it_sees() -> Made {
        let scout = "tree_name = \"Scout\"\nauto_start = false\nshow_queries = true\n";
        let lookout = "tree_name = \"Lookout\"\nauto_start = false\n";
        assert!(LOOK.contains(scout));
        let mode = Some(("STATES_CHECK_LOOK", "watch"));
        let scene = LOOK.replace(scout, lookout);
        run("states_watch_project", &scene, mode, &[])?;
        Ok(())
    }

    #[test]
    fn a_query_and_a_distance_need_no_query_task() -> Made {
        const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n\n[node name=\"Hero\" type=\"Node3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0, 3)\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\n[node name=\"Asker\" type=\"QueryRunner\" parent=\"Hero\"]\nquery_name = \"Circle\"\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Hero\"]\ntree_name = \"Tether\"\nauto_start = false\nauto_tick = false\n\n[node name=\"Bodiless\" type=\"Node\" parent=\".\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Bodiless\"]\n\n[node name=\"Runner\" type=\"StateTreeRunner\" parent=\"Bodiless\"]\ntree_name = \"Tether\"\nauto_start = false\n";
        let mode = Some(("STATES_CHECK_ALONE", "1"));
        let refused = [
            "no node with a place is the runner or above it",
            "query \"Nowhere\": no query has that name",
        ];
        run("states_alone_project", SCENE, mode, &refused)?;
        Ok(())
    }

    /// The ground of `LOOK`, and the same cut in two with a gap too wide to cross.
    const WHOLE: &str =
        "20, 0, -20, 20, 0, 20, -20, 0, 20)\npolygons = [PackedInt32Array(0, 1, 2, 3)]";
    const SPLIT: &str = "3, 0, -20, 3, 0, 20, -20, 0, 20, 3.6, 0, -20, 20, 0, -20, 20, 0, 20, 3.6, 0, 20)\npolygons = [PackedInt32Array(0, 1, 2, 3), PackedInt32Array(4, 5, 6, 7)]";

    #[test]
    fn a_place_with_no_way_to_it_is_left_out() -> Made {
        let refused = ["a query is still looking"];
        let mode = Some(("STATES_CHECK_LOOK", "island"));
        assert!(LOOK.contains(WHOLE));
        run(
            "states_island_project",
            &LOOK.replace(WHOLE, SPLIT),
            mode,
            &refused,
        )?;
        Ok(())
    }

    #[test]
    fn a_world_with_nowhere_to_walk_fails_the_task() -> Made {
        let refused = ["a query is still looking"];
        let mode = Some(("STATES_CHECK_LOOK", "lost"));
        run(
            "states_lost_project",
            &LOOK.replace(GROUND, ""),
            mode,
            &refused,
        )?;
        Ok(())
    }

    /// What the probe calls cost here, which the published work profile is made
    /// from. It keeps its samples and is run by hand, outside the gates.
    #[test]
    #[ignore = "a measurement: run it by name with --ignored"]
    fn what_the_probe_calls_cost() -> Made {
        const EMPTY: &str = "[gd_scene format=3]\n\n[node name=\"Check\" type=\"StatesCheck\"]\n";
        let kept =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/retest/states/probes");
        let kept = std::path::absolute(kept)?;
        fs::create_dir_all(&kept)?;
        let into = kept
            .to_str()
            .ok_or("the folder of the samples is not text")?;
        run("states_cost_project", EMPTY, Some((COST, into)), &[])?;
        assert!(fs::metadata(kept.join("summary.csv"))?.len() > 0);
        Ok(())
    }
}
