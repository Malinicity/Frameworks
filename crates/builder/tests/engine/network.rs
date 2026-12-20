//! A game of two, exported: one machine hosts, the other joins. What each may
//! ask of the other, who decides, and coming back after leaving.

use crate::desk::Desk;
use crate::support::{Made, Outcome, port};
use crate::{TURN, expect, launch, pack, repository, store_of};
use builder::{Profile, connect, install};
use compiler::{Input, compile};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use visual::authoring::{Refactor, Usage};
use visual::document::GraphId;
use visual::graph::{
    Audience, Carrier, DataType, Kind, Listen, Literal, NodeId, Pin, Relation, Service, SymbolId,
    Tie,
};
use visual::semantic::{Caller, Exported, Purity, Remote, Transfer};

const MAIN: &str = r#"extends Node

var match_
var board
var port

func until(what: Callable, seconds := 20.0) -> bool:
	var end = Time.get_ticks_msec() + int(seconds * 1000)
	while not what.call():
		if Time.get_ticks_msec() > end:
			print("LATE ", what)
			return false
		await get_tree().process_frame
	return true

func _ready():
	var asked = OS.get_cmdline_user_args()
	port = int(asked[1])
	match_ = Match.new()
	match_.name = "Match"
	add_child(match_)
	match_.watch()
	board = $Board
	print("CONFIG ", match_.get_node_rpc_config() if match_.has_method("get_node_rpc_config") else "")
	if asked[0] == "host":
		await host()
	else:
		await join()
	get_tree().quit()

func host():
	match_.score = 7
	var opened: bool = match_.open(port)
	print("OPEN ", opened, " ", match_.who(), " ", match_.decides())
	if not opened:
		get_tree().quit(1)
		return
	print("HOST_READY")
	print("TWICE ", match_.open(70000))
	print("OPEN ", match_.open(port))
	await until(func(): return match_.score == 11)
	print("SCORE ", match_.score)
	board.points = 5
	match_.hand_over(multiplayer.get_peers()[0])
	await until(func(): return match_.score == 20)
	print("SCORE ", match_.score, " ", match_.decides())
	await until(func(): return match_.left == 1)
	print("ALONE ", match_.decides())
	await until(func(): return match_.came == 2)
	await until(func(): return match_.left == 2)
	print("END ", match_.score)

func join():
	# Nobody answers there.
	print("NOWHERE ", match_.enter_web("ws://127.0.0.1:1"))
	await until(func(): return match_.failed == 1)
	print("FAILED ", match_.failed)
	print("ENTER ", match_.enter(port))
	await until(func(): return match_.score == 7)
	print("SCORE ", match_.score, " ", match_.decides(), " ", match_.who() > 1)
	# Without authority nothing is sent, and the host refuses who insists.
	print("CLAIM ", match_.claim(99), " ", match_.score)
	match_.rpc_id(1, "set_score", 99)
	# The check says no, a text is no number, and nobody is there.
	print("ASK ", match_.ask_for(-3))
	match_.rpc_id(1, "ask", "many")
	var spare = Match.new()
	spare.name = "Spare"
	add_child(spare)
	spare.ask_for(50)
	print("ASK ", match_.ask_for(11))
	await until(func(): return match_.score == 11)
	print("SCORE ", match_.score)
	await until(func(): return board.points == 5)
	print("SHARED ", board.points, " ", board.heard > 0)
	await until(func(): return match_.decides())
	print("CLAIM ", match_.claim(20), " ", match_.score)
	await get_tree().create_timer(0.5).timeout
	match_.quit_game()
	print("OUT ", match_.who(), " ", match_.decides(), " ", match_.claim(5), " ", match_.score)
	print("ENTER ", match_.enter(port))
	await until(func(): return match_.score == 20)
	print("SCORE ", match_.score, " ", match_.decides())
	await get_tree().create_timer(0.3).timeout
	match_.quit_game()
"#;

const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"match\"\nrun/main_scene=\"res://main.tscn\"\n\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/frameworks_bridge/plugin.cfg\")\n";
const SCENE: &str = r#"[gd_scene load_steps=3 format=3]

[ext_resource type="Script" path="res://main.gd" id="1"]

[sub_resource type="SceneReplicationConfig" id="2"]
properties/0/path = NodePath(".:points")
properties/0/spawn = true
properties/0/replication_mode = 2

[node name="Main" type="Node"]
script = ExtResource("1")

[node name="Board" type="Board" parent="."]

[node name="Shared" type="MultiplayerSynchronizer" parent="Board"]
replication_config = SubResource("2")
"#;

/// A method with its body begun: its declaration, its graph and its entry.
type Body = (SymbolId, GraphId, NodeId);

struct Game {
    desk: Desk,
    class: SymbolId,
}

impl Game {
    fn method(&mut self, name: &str, takes: &[(&str, Literal)]) -> Made<Body> {
        let takes = takes.iter().map(|(name, held)| port(name, held.clone()));
        let takes = takes.collect();
        let made = self
            .desk
            .fixture
            .method(self.class, name, takes, Vec::new())?;
        Ok((made.id, made.graph, made.entry))
    }

    fn answers(&mut self, name: &str, takes: &[(&str, Literal)], gives: Literal) -> Made<Body> {
        let takes = takes.iter().map(|(name, held)| port(name, held.clone()));
        let takes = takes.collect();
        let gives = Vec::from([port("result", gives)]);
        let made = self.desk.fixture.method(self.class, name, takes, gives)?;
        Ok((made.id, made.graph, made.entry))
    }

    /// End a path of a function that gives what `from` holds.
    fn answer(
        &mut self,
        (id, graph, _): Body,
        from: NodeId,
        out: Pin,
        value: (NodeId, Pin),
    ) -> Outcome {
        let end = self.desk.put(graph, Kind::Return(id))?;
        self.desk.wire(graph, (from, out), (end, Pin::Enter))?;
        self.desk.give(graph, value, end, 0)
    }

    /// Answer whether a job went well.
    fn went(&mut self, body: Body, job: NodeId) -> Outcome {
        for (out, held) in [(Pin::Next, true), (Pin::False, false)] {
            let value = self.desk.value(body.1, Literal::Boolean(held))?;
            self.answer(body, job, out, value)?;
        }
        Ok(())
    }

    fn remote(&mut self, id: SymbolId, remote: Remote) -> Outcome {
        let remote = Some(remote);
        self.desk
            .fixture
            .commit(&Refactor::SetRemote { id, remote })?;
        Ok(())
    }

    fn job(&mut self, graph: GraphId, service: Service) -> Made<NodeId> {
        let of = match service {
            Service::Rules | Service::Entrust => Some(self.desk.taken("Node")?),
            _ => None,
        };
        self.desk.put(graph, Kind::Service(service, of))
    }

    /// Count in `name` each time `signal` of the multiplayer object is heard.
    fn counts(&mut self, name: &str, (signal, carries): (&str, bool)) -> Made<(SymbolId, Body)> {
        let count = self.desk.exported(self.class, name, Literal::Integer(0))?;
        let heard = ["on_", signal].concat();
        let takes = [("peer", Literal::Integer(0))];
        let body = self.method(&heard, if carries { &takes } else { &[] })?;
        let desk = &mut self.desk;
        let held = desk.put(body.1, Kind::Get(count))?;
        let more = desk.put(body.1, Kind::AddInteger)?;
        let set = desk.put(body.1, Kind::Set(count))?;
        desk.give(body.1, (held, Pin::Value), more, 0)?;
        desk.fixed(body.1, Literal::Integer(1), more, 1)?;
        desk.give(body.1, (more, Pin::Result), set, 0)?;
        desk.chain(body.1, &[body.2, set])?;
        Ok((count, (body.0, body.1, set)))
    }
}

const ZERO: Literal = Literal::Integer(0);
const NO: Literal = Literal::Boolean(false);

fn document() -> Made<Desk> {
    let mut desk = Desk::new(0x18)?;
    let class = desk.class("Match", "Node")?;
    let score = desk.exported(class, "score", ZERO)?;
    let mut game = Game { desk, class };
    let takes = [("value", ZERO)];

    // What only who decides may say, to everybody at once.
    let set = game.method("set_score", &takes)?;
    let write = game.desk.put(set.1, Kind::Set(score))?;
    let value = game.desk.pin(set.1, set.2, true, 0)?;
    game.desk.give(set.1, value, write, 0)?;
    game.desk.chain(set.1, &[set.2, write])?;
    let everybody = Remote {
        local: true,
        ..Remote::default()
    };
    game.remote(set.0, everybody)?;

    // What anyone may ask for, when it is not less than nothing.
    let allows = game.answers("allows", &takes, NO)?;
    let least = game.desk.put(
        allows.1,
        Kind::Relate(Relation::GreaterOrEqual, DataType::Integer),
    )?;
    let value = game.desk.pin(allows.1, allows.2, true, 0)?;
    game.desk.give(allows.1, value, least, 0)?;
    game.desk.fixed(allows.1, ZERO, least, 1)?;
    game.answer(allows, allows.2, Pin::Next, (least, Pin::Result))?;
    let purity = Purity::Pure;
    game.desk.fixture.commit(&Refactor::SetPurity {
        id: allows.0,
        purity,
    })?;
    let ask = game.method("ask", &takes)?;
    let tells = game.desk.put(ask.1, Kind::Send(Audience::Everyone, set.0));
    let tells = tells?;
    let value = game.desk.pin(ask.1, ask.2, true, 0)?;
    game.desk.give(ask.1, value, tells, 0)?;
    let from = game.job(ask.1, Service::Sender)?;
    let says = game.desk.put(ask.1, Kind::Print)?;
    let shows = visual::graph::Operation::Show;
    let shown = game
        .desk
        .put(ask.1, Kind::Collection(shows, DataType::Boolean))?;
    let known = game
        .desk
        .put(ask.1, Kind::Relate(Relation::Greater, DataType::Integer))?;
    let sender = game.desk.pin(ask.1, from, true, 0)?;
    game.desk.give(ask.1, sender, known, 0)?;
    game.desk.fixed(ask.1, Literal::Integer(1), known, 1)?;
    game.desk.give(ask.1, (known, Pin::Result), shown, 0)?;
    let text = game.desk.pin(ask.1, shown, true, 0)?;
    game.desk.give(ask.1, text, says, 0)?;
    game.desk.chain(ask.1, &[ask.2, from, says, tells])?;
    let asked = Remote {
        caller: Caller::Anyone,
        transfer: Transfer::Ordered,
        channel: 2,
        check: Some(allows.0),
        local: false,
    };
    game.remote(ask.0, asked)?;

    let hand = game.method("hand", &[("peer", ZERO)])?;
    let entrust = game.job(hand.1, Service::Entrust)?;
    let this = game.desk.this(hand.1, class)?;
    game.desk.give(hand.1, this, entrust, 0)?;
    let peer = game.desk.pin(hand.1, hand.2, true, 0)?;
    game.desk.give(hand.1, peer, entrust, 1)?;
    game.desk.chain(hand.1, &[hand.2, entrust])?;
    game.remote(hand.0, everybody)?;

    // What the script of each side calls.
    for (name, to, function) in [
        ("claim", Audience::Everyone, set.0),
        ("ask_for", Audience::One, ask.0),
    ] {
        let body = game.answers(name, &takes, NO)?;
        let send = game.desk.put(body.1, Kind::Send(to, function))?;
        let mut at = 0;
        if to == Audience::One {
            game.desk.fixed(body.1, Literal::Integer(1), send, at)?;
            at += 1;
        }
        let value = game.desk.pin(body.1, body.2, true, 0)?;
        game.desk.give(body.1, value, send, at)?;
        game.desk.chain(body.1, &[body.2, send])?;
        let sent = game.desk.pin(body.1, send, true, 0)?;
        game.answer(body, send, Pin::Next, sent)?;
    }
    let over = game.method("hand_over", &[("peer", ZERO)])?;
    let send = game
        .desk
        .put(over.1, Kind::Send(Audience::Everyone, hand.0))?;
    let peer = game.desk.pin(over.1, over.2, true, 0)?;
    game.desk.give(over.1, peer, send, 0)?;
    game.desk.chain(over.1, &[over.2, send])?;

    let open = game.answers("open", &[("port", ZERO)], NO)?;
    let enter = game.answers("enter", &[("port", ZERO)], NO)?;
    let text = [("address", Literal::Text("".into()))];
    let web = game.answers("enter_web", &text, NO)?;
    let here = Literal::Text("127.0.0.1".into());
    for (body, service, at) in [
        (open, Service::Host(Carrier::Direct), 0),
        (enter, Service::Join(Carrier::Direct), 1),
        (web, Service::Join(Carrier::Web), 0),
    ] {
        let job = game.job(body.1, service)?;
        let given = game.desk.pin(body.1, body.2, true, 0)?;
        game.desk.give(body.1, given, job, at)?;
        if at == 1 {
            game.desk.fixed(body.1, here.clone(), job, 0)?;
        }
        game.desk.chain(body.1, &[body.2, job])?;
        game.went(body, job)?;
    }

    let who = game.answers("who", &[], ZERO)?;
    let peer = game.job(who.1, Service::Peer)?;
    game.desk.chain(who.1, &[who.2, peer])?;
    let held = game.desk.pin(who.1, peer, true, 0)?;
    game.answer(who, peer, Pin::Next, held)?;

    let decides = game.answers("decides", &[], NO)?;
    let rules = game.job(decides.1, Service::Rules)?;
    let this = game.desk.this(decides.1, class)?;
    game.desk.give(decides.1, this, rules, 0)?;
    game.desk.chain(decides.1, &[decides.2, rules])?;
    let held = game.desk.pin(decides.1, rules, true, 0)?;
    game.answer(decides, rules, Pin::Next, held)?;

    // Going out gives the authority back to the first, and forgets.
    let quit = game.method("quit_game", &[])?;
    let leave = game.job(quit.1, Service::Leave)?;
    let entrust = game.job(quit.1, Service::Entrust)?;
    let this = game.desk.this(quit.1, class)?;
    game.desk.give(quit.1, this, entrust, 0)?;
    game.desk.fixed(quit.1, Literal::Integer(1), entrust, 1)?;
    game.desk.chain(quit.1, &[quit.2, leave, entrust])?;

    // Who comes is told the score by who decides it; who goes decides no more.
    let (_, came) = game.counts("came", ("peer_connected", true))?;
    let rules = game.job(came.1, Service::Rules)?;
    let this = game.desk.this(came.1, class)?;
    game.desk.give(came.1, this, rules, 0)?;
    let branch = game.desk.put(came.1, Kind::Branch)?;
    let held = game.desk.pin(came.1, rules, true, 0)?;
    game.desk.give(came.1, held, branch, 0)?;
    let tell = game.desk.put(came.1, Kind::Send(Audience::One, set.0))?;
    let entry = game.desk.node(came.1, |kind| kind == Kind::Entry(came.0))?;
    let peer = game.desk.pin(came.1, entry, true, 0)?;
    game.desk.give(came.1, peer, tell, 0)?;
    let now = game.desk.put(came.1, Kind::Get(score))?;
    game.desk.give(came.1, (now, Pin::Value), tell, 1)?;
    game.desk.chain(came.1, &[came.2, rules, branch])?;
    game.desk
        .wire(came.1, (branch, Pin::True), (tell, Pin::Enter))?;
    let (_, left) = game.counts("left", ("peer_disconnected", true))?;
    let entrust = game.job(left.1, Service::Entrust)?;
    let this = game.desk.this(left.1, class)?;
    game.desk.give(left.1, this, entrust, 0)?;
    game.desk.fixed(left.1, Literal::Integer(1), entrust, 1)?;
    game.desk.chain(left.1, &[left.2, entrust])?;
    let (_, failed) = game.counts("failed", ("connection_failed", false))?;

    let watch = game.method("watch", &[])?;
    let graph = watch.1;
    let all = game.desk.uses(graph, ("Node", "multiplayer"), Usage::Get)?;
    let all = game.desk.pin(graph, all, true, 0)?;
    let mut before = watch.2;
    for (signal, body) in [
        ("peer_connected", came),
        ("peer_disconnected", left),
        ("connection_failed", failed),
    ] {
        let tie = Tie::Connect {
            deferred: false,
            once: false,
        };
        let usage = Usage::Listen(tie);
        let joins = game.desk.uses(graph, ("MultiplayerAPI", signal), usage)?;
        let session = game
            .desk
            .fixture
            .authoring
            .session(graph)
            .ok_or("no body")?;
        let kind = session.graph().node(joins).ok_or("no node")?.kind();
        let Kind::Listen(link) = kind else {
            return Err("not a connection".into());
        };
        let kind = Kind::Listen(Listen {
            method: Some(body.0),
            ..link
        });
        let node = joins;
        game.desk
            .fixture
            .commit(&Refactor::ReplaceNode { graph, node, kind })?;
        let joins = game.desk.node(graph, |held| held == kind)?;
        game.desk.wire(graph, all, (joins, Pin::Target))?;
        game.desk.chain(graph, &[before, joins])?;
        before = joins;
    }
    board(&mut game.desk)?;
    Ok(game.desk)
}

/// A variable the engine shares between the games, as the scene says, and the
/// function that hears of each change.
fn board(desk: &mut Desk) -> Outcome {
    let class = desk.class("Board", "Node")?;
    let heard = desk.exported(class, "heard", ZERO)?;
    let points = desk.exported(class, "points", ZERO)?;
    let takes = Vec::from([port("value", ZERO)]);
    let body = desk.fixture.method(class, "changed", takes, Vec::new())?;
    let graph = body.graph;
    let keep = desk.put(graph, Kind::Set(points))?;
    let value = desk.pin(graph, body.entry, true, 0)?;
    desk.give(graph, value, keep, 0)?;
    let before = desk.put(graph, Kind::Get(heard))?;
    let more = desk.put(graph, Kind::AddInteger)?;
    desk.give(graph, (before, Pin::Value), more, 0)?;
    desk.fixed(graph, Literal::Integer(1), more, 1)?;
    let count = desk.put(graph, Kind::Set(heard))?;
    desk.give(graph, (more, Pin::Result), count, 0)?;
    desk.chain(graph, &[body.entry, keep, count])?;
    let mut export = Exported::named("points");
    export.accessors.set = Some(body.id);
    let export = Some(Box::new(export));
    desk.fixture
        .commit(&Refactor::SetExport { id: points, export })?;
    Ok(())
}

/// Export `project` with the preset of the evidence into `game`.
fn export(project: &Path, game: &Path, out: &Path, kind: &str) -> Outcome {
    let limit = Duration::from_secs(180);
    let engine = |arguments: &[&str]| {
        let mut command = Command::new(pack::godot()?);
        command.arg("--headless").arg("--path").arg(project);
        command.args(arguments).current_dir(project);
        Made::Ok(command)
    };
    fs::write(
        project.join("export_presets.cfg"),
        pack::presets(&pack::templates()?)?,
    )?;
    pack::run(&mut engine(&["--import"])?, &out.join("import.log"), limit)?;
    let mut exporting = engine(&[kind, "Windows Desktop"])?;
    pack::run(exporting.arg(game), &out.join("export.log"), limit)?;
    Ok(())
}

#[test]
fn an_exported_game_of_two_agrees_and_refuses_what_is_not_allowed() -> Outcome {
    let desk = document()?;
    let input = Input::capture(&desk.fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let place = repository().join("target/network");
    let (project, out) = (place.join("project"), place.join("out"));
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        for folder in [&project, &out] {
            fs::create_dir_all(folder)?;
            launch::clear(folder)?;
        }
        install(&built.generation, &project)?;
        connect(&project)?;
    }
    fs::write(project.join("project.godot"), PROJECT)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    fs::write(project.join("main.gd"), MAIN)?;
    let game = out.join("game.exe");
    export(&project, &game, &out, "--export-debug")?;
    // The author has the plugin on, and its scripts are not of the game.
    let packed = fs::read(out.join("game.pck"))?;
    let shipped = |name: &[u8]| packed.windows(name.len()).any(|held| held == name);
    assert!(
        shipped(b"main.gd"),
        "the pack does not list its files by name"
    );
    assert!(!shipped(b"frameworks_bridge/tools.gd"));

    let play = |role: &str| {
        let mut command = Command::new(&game);
        command.arg("--headless").arg("--log-file");
        command.arg(out.join([role, ".log"].concat()));
        command.args(["--", role, "47183"]).current_dir(&out);
        command
    };
    let quiet = || Stdio::null();
    let mut host = play("host");
    let mut host = host
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .spawn()?;
    // Nobody joins before the host said that it listens.
    let listens = out.join("host.log");
    let began = Instant::now();
    let ready = loop {
        if host.try_wait()?.is_some() {
            break false;
        }
        match fs::read_to_string(&listens) {
            Ok(said) if said.contains("HOST_READY") => break true,
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                let _killed = host.kill();
                host.wait()?;
                return Err(error.into());
            }
        }
        if began.elapsed() >= Duration::from_secs(20) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if !ready {
        let _killed = host.kill();
        host.wait()?;
        let listens = listens.to_string_lossy();
        return Err(["the host was not ready; see ", &listens].concat().into());
    }
    let joined = pack::run(
        &mut play("join"),
        &out.join("join.txt"),
        Duration::from_secs(90),
    );
    let mut waits = 0;
    while host.try_wait()?.is_none() && waits < 200 {
        std::thread::sleep(Duration::from_millis(100));
        waits += 1;
    }
    let ended = host.try_wait()?;
    if ended.is_none() {
        host.kill()?;
        host.wait()?;
    }
    let said = |role: &str| -> Made<String> {
        let text = fs::read_to_string(out.join([role, ".log"].concat()))?;
        Ok(text.replace("\r\n", "\n"))
    };
    let (hosted, joins) = (said("host")?, said("join")?);
    joined.map_err(|error| [&error.to_string(), "\n", &hosted].concat())?;
    assert!(ended.is_some_and(|status| status.success()), "{hosted}");
    let both = [&hosted, "\n---- joins\n", &joins].concat();
    assert!(!both.contains("LATE"), "{both}");
    for wanted in [
        "OPEN true 1 true",
        "TWICE false",
        "SCORE 11",
        "SCORE 20 false",
        "ALONE true",
        "END 20",
    ] {
        expect(&hosted, &[wanted]);
    }
    for wanted in [
        "NOWHERE true",
        "FAILED 1",
        "ENTER true",
        "SCORE 7 false true",
        "CLAIM false 7",
        "ASK true",
        "SCORE 11",
        "SHARED 5 true",
        "CLAIM true 20",
        "OUT 1 true true 5",
        "SCORE 20 false",
    ] {
        expect(&joins, &[wanted]);
    }
    // The host heard one request it let in, and said what it refused.
    let heard = hosted.lines().filter(|line| line.trim() == "true").count();
    assert_eq!(heard, 1, "{both}");
    let config =
        r#"&"ask": { "rpc_mode": 1, "transfer_mode": 1, "call_local": false, "channel": 2 }"#;
    assert!(hosted.contains(config) && joins.contains(config), "{both}");
    for refused in [
        "cannot convert from STRING to INT",
        "not allowed",
        "refused a remote call of ask",
        "Spare",
    ] {
        assert!(hosted.contains(refused), "{refused}: {both}");
    }
    Ok(())
}
