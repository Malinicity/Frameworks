//! The command line as an adapter of the interface: one request on the input,
//! one answer on the output, and an exit code that says which kind it is.

use super::access::{Limits, Permission, Permissions, Toolchain, Workspace};
use super::contract::{Request, Response};
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// The request was done, and the answer is its receipt.
pub(crate) const DONE: u8 = 0;
/// The answer is a refusal, or it could not be delivered.
pub(crate) const REFUSED: u8 = 1;
/// The command line is wrong. Nothing was read.
pub(crate) const MISUSED: u8 = 2;

const PROJECT: &str = "--project";
const GODOT: &str = "--godot";
const TRUST: &str = "--trust";
/// Each flag that grants one permission, for the invocation it is given to.
const GRANTS: [(&str, Permission); 7] = [
    ("--allow-edit", Permission::Edit),
    ("--allow-compile", Permission::Compile),
    ("--allow-execute", Permission::Execute),
    ("--allow-artifact-write", Permission::WriteArtifact),
    ("--allow-export", Permission::Export),
    ("--allow-delete", Permission::Delete),
    ("--allow-create", Permission::Create),
];
/// Every permission of `GRANTS` at once. Trust is not one of them.
const ALL: &str = "--allow-all";

#[cfg(test)]
pub(super) fn flags() -> impl Iterator<Item = &'static str> {
    let granting = GRANTS.iter().map(|(flag, _)| *flag);
    [PROJECT, GODOT, TRUST, ALL].into_iter().chain(granting)
}

/// What the interface takes, said here and nowhere else.
pub(crate) const USAGE: &str = r#"editor api --project DIR [--allow-edit] [--allow-compile] [--allow-execute]
           [--allow-artifact-write] [--allow-export] [--allow-delete]
           [--allow-create] [--allow-all] [--godot EXE] [--trust]

Reads one request from its input and writes one answer, both as JSON:
  {"version":1,"id":"1","verb":"describe_project"}
  {"version":1,"id":"2","verb":"list_nodes","params":{"path":"a.fwdoc","graph":0}}
Verbs and their params, besides "path" and an optional "revision" for all but
the first; those that list also take "offset" and "limit":
  describe_project
  list_graphs, list_symbols, read_diagnostics, validate
  list_nodes, list_edges      graph
  list_node_kinds             graph
  list_pins                   graph, optional node
  describe_node               graph, node
  describe_symbol             symbol
  find_references             symbol; every document of the project
  diff                        against (an older version of the same document);
                              what differs from it to "path"
These ask about the whole project and take no "path" of their own. A target is
{path}, with symbol, or with graph and maybe node:
  search_project              text; optional kind (document, declaration,
                              graph, node, comment), offset, limit
  trace_impact                target; optional depth (8, at most 32), limit.
                              What depends on it, each with its chain of links
  find_path                   from, to; optional hops (16, at most 64). How
                              from depends on to
These read the stored catalog of the engine and of the project's extensions,
and start no engine:
  list_catalog                graph; optional text or owner, class. Without
                              text and owner it lists the classes
  describe_catalog            graph, kind; optional class
These write, and take --allow-edit:
  create_scene                scene (res://….tscn), name, class or inherits; optional dry_run.
                              A scene of one node, or one inherited from another scene, which
                              compose_scene builds on. With class it needs sync_catalog first
  create_document             optional graph, dry_run. The class for its
                              functions is named like the file
  edit_document               revision, edits; optional dry_run, confirm,
                              upgrade, follows, undo (false leaves out of the
                              receipt the request that takes the edit back,
                              which is often as long as the document)
  edit_documents             documents (each {path, revision, edits}); optional
                              dry_run, confirm, upgrade, follows, undo. One
                              save, all or none. A new name reaches every document of the
                              project: follows states {path, revision} of those
                              not edited, as a dry run lists them
  recover                     optional dry_run, confirm. Settles the saves of
                              this project that were cut off
These take a file away, and take --allow-delete:
  delete_document             path, revision; dry_run or confirm. Refused while
                              another document needs it
  move_document               path, to, revision; dry_run or confirm. Keeps the
                              project file right
  delete_assets               paths [res://…] of assets or scenes; dry_run
                              answers the files, who names them and the
                              revision; then revision and confirm. Takes each
                              file with its .import and .uid; refused while
                              any file names one
Each edit is an object with "op" and what it takes; "as" names what it makes,
and a later edit refers to that as "@name":
  create_graph                name
  rename_graph                graph, name
  delete_graph                graph; the body of a function takes its function
  add_node                    graph, kind; optional x, y. A kind may be a word of
                              list_catalog, which also takes an optional class
  move_node                   graph, node, x, y
  remove_node                 graph, node
  set_node                    graph, node; title, value, enabled, breakpoint,
                              development
  set_input                   graph, node, pin, value or null
  connect                     graph, from {node, pin}, to {node, pin}
  disconnect                  graph, from, to, or one of them
  add_frame                   graph; optional title, nodes, x, y, width, height
  set_frame                   graph, frame; title, x, y, width, height, attach,
                              detach. list_graphs tells the frames of a graph
  remove_frame                graph, frame
  extract                     graph, nodes, into (function, macro, collapsed);
                              optional name
  expand_node                 graph, node
  replace_node                graph, node, kind
  split, promote              graph, node, pin, output; promote takes a name
  recombine                   graph, node
  add_symbol                  sort (variable, function, signal, class,
                              interface, structure, enumeration, macro, table,
                              timeline, dialogue, state_tree, query, widget,
                              animation, items, quests, rules, host, stated,
                              construction); optional name, owner; type and
                              value of a variable. A variable without an owner
                              is a constant. A table takes its structure as
                              owner. A function with a class as owner takes
                              overrides, the inherited function it replaces,
                              in place of a name
  set_symbol                  symbol; type, value, owner or null, base or null,
                              visibility (public, protected, private), access
                              (read_write, read_only), purity (impure, pure,
                              waits), receiver (instance, static), abstract,
                              deprecated or null
  set_signature               symbol; inputs, outputs: all the ports of a side,
                              each {symbol to keep one, name, type, value,
                              execution}. Parameters, results, fields, cases
                              and tunnels
  set_row_link                symbol (a structure), field (one of its texts, or
                              lists or sets of texts), rows (the structure whose
                              table's rows it names, or null)
  implement                   symbol, interface; has false takes it away
  set_override                symbol, target or null
  set_start                   symbol (a class), member, value or null
  set_export                  symbol (a variable of a class); export is null
                              or {name, hint {kind, ...}, group, subgroup,
                              help, get, set}, each optional
  duplicate                   symbol or graph
  set_content                 symbol, records as describe_symbol answers them
  remove_state                symbol (a state tree), state (its name)
  remove_tree_variable        symbol (a state tree), variable (its name)
  add_row                     symbol, row (its name), values {column: value};
                              optional before (a row name)
  set_row                     symbol, row; optional values, name, before
  set_cell                    symbol, row, column, value
  remove_row                  symbol, row
  add_widget                  symbol, class, name; optional parent (a control
                              path, `.` for the root), before (a name), records
  set_widget                  symbol, control (its path); optional records as
                              describe_symbol answers them, clear (words to
                              take away), name, parent, before
  remove_widget               symbol, control
  configure                   library or null, tool, excluded
  import                      path of another document; symbol there, or none
                              for its functions outside classes
  update_import               symbol; types true takes the types it needs
  update_members              takes again what the engine changed, as stored
                              by sync_catalog
  rename                      symbol, name
  remove_symbol               symbol
  restore                     document
These compile the whole project; their answers end in "failed" when it does not:
  compile                     optional target (game, tools), offset, limit of
                              the source map; takes --allow-compile
  build                       profile (debug, release); takes --allow-compile,
                              --allow-execute and --godot. Publishes nothing
  publish                     profile; optional accept_changes, for scenes the
                              new library changes: the changes of the refusal
                              that listed them. Takes what build takes and
                              --allow-artifact-write. Writes into the project
  export                      profile, preset (of export_presets.cfg);
                              optional output (a path in the project, else that
                              of the preset), replace, accept_changes (as for
                              publish), dry_run, content_hash (as compile
                              answers it). Takes what publish takes and
                              --allow-export
These are the tools of the editor the project holds:
  list_tools                  optional offset, limit; takes --allow-compile
  run_tool                    class, function; optional arguments (object of
                              texts, by parameter name), scene, nodes, profile,
                              apply, proposal. Takes --allow-compile,
                              --allow-execute and --godot. It only says what
                              the tool would change; apply writes it, takes
                              --allow-edit and the proposal of that answer
These run the game of the project, built and guarded as Run does it, for at
most 600 seconds, counted from the first frame of a debug build. Each
takes --allow-compile, --allow-execute,
--allow-artifact-write and --godot:
  run_game                    seconds; optional profile (debug, release),
                              headless (no window), log_lines, accept_changes,
                              scene (res:// started instead of the main one),
                              input (debug: steps {at, action, for},
                              {at, x, y} or a click {at, x, y, button, for},
                              times in milliseconds),
                              watch (debug: {at, controls?: true, players?:
                              [node name or path]}; the answer's watched holds
                              each control's rect in the pointer's coordinates,
                              visible and mouse_filter, and each player's clip
                              or each tree's states at that time),
                              images (debug, Windows, not with headless: times
                              in milliseconds; the game draws into a window on
                              no screen and the answer's images holds the PNG
                              file of each, or why there is none).
                              No breakpoint stops it. The answer holds how it
                              ended, the end of its log (log, 100 lines or
                              log_lines, up to 500), its first lines (log_first)
                              and how many there were (log_total, log_omitted)
  debug_game                  breakpoints (each {path, graph, node}), seconds;
                              optional steps (continue, over, into, out),
                              locals, headless, log_lines, accept_changes, and
                              scene and input as run_game. A debug build. It
                              answers each stop with its nodes and call stack and
                              the log as run_game, and ends at the stop after the
                              last step. Time held at a stop is none of seconds
                              or of the steps of input
These do what the dialogs of the editor do:
  sync_catalog                optional engine_only. Asks the engine again; takes
                              --allow-compile, --allow-execute and --godot, and
                              without engine_only the trust of the project
  read_source                 optional path: a module under rust_modules/, or a
                              document for its generated Rust (which also takes
                              --allow-compile). Without it, the modules
  write_source                path (a .rs under rust_modules/), text; revision
                              and confirm to replace; optional dry_run. Takes
                              --allow-edit
  read_settings               name, main scene, input actions, limits, named
                              layers and their revision
  change_settings             revision; optional name, main_scene (a scene or
                              null), actions (each {name, optional remove,
                              deadzone, events}; an action not listed stays),
                              display and application ({key: value or null}:
                              window/*, config/icon, boot_splash/image),
                              limits ({name: number or null}), layers
                              ({3d_physics: {"1": name or null}}; also
                              2d_physics, 2d_render, 3d_render, 2d_navigation,
                              3d_navigation, avoidance),
                              dry_run. An event is {type key, key, physical},
                              {type mouse or joy_button, button}, {type
                              joy_axis, axis, direction 1 or -1}, or {type
                              other, index} to keep one; key and mouse also
                              take ctrl, alt, shift, meta. Takes --allow-edit,
                              and for new events --allow-execute and --godot
  list_assets                 optional offset, limit
  list_unused_assets          optional offset, limit: asset files no file of
                              the project names
  import_file                 source (disk path of a picture, sound, font, .glb
                              or .ogv video), path (res://); dry_run, revision,
                              confirm.
                              --allow-edit, --allow-execute, --godot, trust
  read_import_options         path of a file the engine imports: its options
  change_import_options       path, options {name: value}; optional revision,
                              dry_run. Imports again: takes --allow-edit, and
                              without dry_run --allow-execute and --godot
  run_tests                   profile; optional filter. Builds, then runs the
                              tests of rust_modules whose names hold the filter;
                              none is a refusal. Takes what build takes
  read_drafts                 what editors have not saved of these documents
  create_project              name; optional template (2d, 3d). A new folder
                              beside the project, or inside --project when that
                              holds none, with no trust recorded; takes
                              --allow-create
These compose scenes, as the Scene panel does. A node is named by its path from
the root of the scene, "." for the root:
  inspect_scene               scene (res://….tscn); optional offset, limit:
                              its nodes and revision. With node, what its
                              properties hold, which asks the engine and takes
                              --allow-execute, --godot and the trust of the
                              project; 500 a page, the next one asked with
                              properties_offset set to properties_next. With
                              route {from, to}, each the path of a node or two
                              or three numbers, the way the game would find
                              across the navigation meshes, asked of the engine
                              in the same way
  compose_scene             scene, revision, edits; optional apply, proposal,
                              confirm. It only says what would change; apply
                              writes it, takes --allow-edit, the proposal of
                              that answer and confirm to remove a node. Takes
                              --allow-execute, --godot and the trust of the
                              project
  undo_scene                  optional redo. Takes back what this session
                              applied last, so it serves a server (editor mcp)
                              and not one command; takes --allow-edit
An edit of a scene is one of:
  add_node                    parent, name, class
  instance_scene              parent, name, scene
  remove_node                 node
  rename_node                 node, name
  reparent_node               node, parent
  reorder_node                node, index
  transform_2d                node; position [x, y], rotation, scale, skew
  transform_3d                node; position, rotation, scale, each [x, y, z].
                              Angles are in radians
  set_property                node, property, value {type, value}: bool, int,
                              float, text, numbers, resource (res://), node or
                              nothing (no value)
  reset_property              node, property
  make_unique                 node, property: the resource it holds is copied
                              into the scene
  make_local                  node: an instance of an imported file becomes
                              nodes of the scene, with their meshes, materials,
                              textures, sounds and clips inside it. An instance
                              of a scene of the project becomes a detached copy
                              with its connections
  clear_inheritance           nothing: the nodes the scene inherits become its own,
                              with groups, connections, overrides and instances;
                              the inherited scene is no longer named nor changed
  copy_animations            from, node: every clip of the player from is kept
                              in the scene and added to the player node
  rename_animation            node, animation, name: a clip of the player
  remove_animation            node, animation: the clip is taken out of the
                              player; refused while something of the scene names it
  create_collision            node (a MeshInstance3D), shape (trimesh, convex or
                              convex_pieces): a static body with the shapes of
                              its mesh
  create_ragdoll              node (a Skeleton3D), bones: rows {bone, radius,
                              mass}, optional toward, swing and twist
  key_animation             node, clip, length, tracks; optional loop (none,
                              linear, pingpong), keep. A track is node, property,
                              keys [[time, value]], or with bone for one of a
                              skeleton, or node and calls [[time, method, [value]]].
                              Replaces the whole clip of that name; with keep,
                              only the tracks given, and length may be left out
  copy_property               from, node, property: node takes the value the
                              property has on the node from
  set_cells                  node (a TileMapLayer with a tile set), cells: each
                              [x, y, source, atlas_x, atlas_y] or with the
                              alternative after them; a source of -1 erases
  bake_navigation             node (a NavigationRegion3D or 2D); optional
                              outline [[x, y], ...] for a 2D one. The mesh is
                              kept in the scene
build, publish, export, run_tool, run_game and debug_game run code of the
project: it has to be one that was allowed to run in the editor, or --trust has
to say so, for this invocation alone. Ctrl+C stops the command and what it
started.
Without an --allow flag the command only reads the project. It ends with 0 for a
receipt, 1 for a refusal or a failure and 2 for a wrong command line.
"#;

/// What the command line says. Every adapter that is started from one takes
/// these flags.
pub(crate) struct Asked {
    pub(crate) root: PathBuf,
    pub(crate) given: Vec<Permission>,
    godot: Option<PathBuf>,
    trust: bool,
}

impl Asked {
    /// What the flags say to build with. Each invocation says it for itself;
    /// nothing remembers it.
    pub(crate) fn toolchain(&self) -> Toolchain {
        Toolchain {
            godot: self.godot.clone(),
            trust: self.trust,
            preferences: crate::storage::preferences::file(),
            ..Toolchain::default()
        }
    }
}

pub(crate) fn asked(words: Vec<OsString>) -> Option<Asked> {
    let mut words = words.into_iter();
    let (mut root, mut godot, mut trust) = (None, None, false);
    let mut given = Vec::from([Permission::Read]);
    while let Some(word) = words.next() {
        let grant = GRANTS.iter().find(|(flag, _)| word == *flag);
        if let Some((_, permission)) = grant.filter(|(_, held)| !given.contains(held)) {
            given.push(*permission);
        } else if word == ALL && given.len() <= GRANTS.len() {
            for (_, permission) in GRANTS {
                if !given.contains(&permission) {
                    given.push(permission);
                }
            }
        } else if word == PROJECT && root.is_none() {
            root = Some(PathBuf::from(words.next()?));
        } else if word == GODOT && godot.is_none() {
            godot = Some(PathBuf::from(words.next()?));
        } else if word == TRUST && !trust {
            trust = true;
        } else {
            return None;
        }
    }
    Some(Asked {
        root: root?,
        given,
        godot,
        trust,
    })
}

pub(crate) fn serve(
    words: Vec<OsString>,
    input: impl Read,
    mut out: impl Write,
    mut errors: impl Write,
) -> u8 {
    let Some(asked) = asked(words) else {
        let said = errors.write_all(USAGE.as_bytes());
        return if said.is_ok() { MISUSED } else { REFUSED };
    };
    let limits = Limits::default();
    let mut request = Vec::new();
    // One byte more than the limit tells a request that is over it.
    let most = limits.request as u64 + 1;
    if let Err(error) = input.take(most).read_to_end(&mut request) {
        let why = ["The request could not be read: ", &error.to_string(), "\n"].concat();
        // The exit code says it failed even when this cannot be said.
        let _told = errors.write_all(why.as_bytes());
        return REFUSED;
    }
    let read = Request::read(&request, limits).ok();
    let verb = read.as_ref().map(|held| held.verb);
    let response = match Workspace::open_for(&asked.root, Permissions::of(&asked.given), verb) {
        Ok(workspace) => super::answer(&workspace.with(asked.toolchain()), &request),
        Err(why) => Response {
            id: read.map(|held| held.id),
            outcome: Err(why),
        },
    };
    let written = response.write(limits.response);
    let told = out
        .write_all(written.text.as_bytes())
        .and_then(|()| out.write_all(b"\n"))
        .and_then(|()| out.flush());
    if written.done && told.is_ok() {
        DONE
    } else {
        REFUSED
    }
}

pub(crate) fn run(words: Vec<OsString>) -> ExitCode {
    ExitCode::from(serve(words, io::stdin().lock(), io::stdout(), io::stderr()))
}
