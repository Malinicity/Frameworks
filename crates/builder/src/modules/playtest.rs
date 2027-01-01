//! What a playtest of a game is written with. A playtest is a `#[test]` of a
//! handwritten module: it lists what is done to the running game and what is
//! expected of it, and `play` hands that to `run_tests`, which plays it in the
//! real game without a window and names the step the game misses. `cargo test`
//! alone plays nothing. Only a test build of the game has this module.
//!
//! The steps are those of `run_game`'s `input` and `watch`. `wait` moves the
//! time on; every other step is given at the time waited until then, and the
//! steps are counted from 1 in the order they are written, waits not counted.

use std::io::Write;

/// How the line `play` says a playtest by starts.
pub const MARK: &str = "[frameworks-playtest] ";

/// How long an action or a button is held when the step does not say.
const HELD: u32 = 100;

/// The steps of one playtest, in the order they are written.
#[must_use = "nothing is played until `play` is called"]
#[derive(Default)]
pub struct Playtest {
    /// Already written as a string of the line.
    scene: Option<String>,
    seconds: Option<u32>,
    now: u32,
    steps: Vec<String>,
}

/// `text` as a string of the line.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for held in text.chars() {
        match held {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            held if held.is_control() => out.push(' '),
            held => out.push(held),
        }
    }
    out.push('"');
    out
}

impl Playtest {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start at this scene, `res://….tscn`, and not at the main one.
    pub fn scene(mut self, scene: &str) -> Self {
        self.scene = Some(quoted(scene));
        self
    }

    /// Stop the game after this long, from 1 to 600. Without it, three
    /// seconds after the last step or wait.
    pub fn seconds(mut self, seconds: u32) -> Self {
        self.seconds = Some(seconds);
        self
    }

    pub fn wait(mut self, milliseconds: u32) -> Self {
        self.now = self.now.saturating_add(milliseconds);
        self
    }

    /// Press an action of the input map and release it.
    pub fn action(self, action: &str) -> Self {
        self.hold(action, HELD)
    }

    /// Hold an action for this long.
    pub fn hold(self, action: &str, milliseconds: u32) -> Self {
        let (action, held) = (quoted(action), milliseconds.to_string());
        self.timed(&[r#""action":"#, &action, r#","for":"#, &held])
    }

    /// Move the pointer there.
    pub fn pointer(self, x: i32, y: i32) -> Self {
        let (x, y) = (x.to_string(), y.to_string());
        self.timed(&[r#""x":"#, &x, r#","y":"#, &y])
    }

    /// Click there with the left button.
    pub fn click(self, x: i32, y: i32) -> Self {
        self.button("left", x, y, HELD)
    }

    /// Hold the `left`, `right` or `middle` button there for this long. It is
    /// released where the pointer is by then: a `pointer` step while it is
    /// held drags.
    pub fn button(self, button: &str, x: i32, y: i32, milliseconds: u32) -> Self {
        let (x, y) = (x.to_string(), y.to_string());
        let (button, held) = (quoted(button), milliseconds.to_string());
        self.timed(&[
            r#""x":"#,
            &x,
            r#","y":"#,
            &y,
            r#","button":"#,
            &button,
            r#","for":"#,
            &held,
        ])
    }

    /// The game prints a line that holds `text`, at any time of the run.
    pub fn expect_log(mut self, text: &str) -> Self {
        let step = [r#"{"log":"#, &quoted(text), "}"].concat();
        self.steps.push(step);
        self
    }

    /// The control whose path ends in `path` is visible.
    pub fn expect_control(self, path: &str) -> Self {
        let path = quoted(path);
        self.timed(&[r#""control":"#, &path])
    }

    /// No control whose path ends in `path` is visible.
    pub fn expect_hidden(self, path: &str) -> Self {
        let path = quoted(path);
        self.timed(&[r#""control":"#, &path, r#","visible":false"#])
    }

    /// The animation player plays this clip.
    pub fn expect_clip(self, player: &str, clip: &str) -> Self {
        let (player, clip) = (quoted(player), quoted(clip));
        self.timed(&[r#""player":"#, &player, r#","clip":"#, &clip])
    }

    /// The animation tree is in this state.
    pub fn expect_state(self, tree: &str, state: &str) -> Self {
        let (tree, state) = (quoted(tree), quoted(state));
        self.timed(&[r#""player":"#, &tree, r#","state":"#, &state])
    }

    /// The function `method` of the node whose path ends in `node`, called with
    /// `args`, the engine's text of an Array such as `[6, "Heavy"]`, gives
    /// `value`, its text as `var_to_str` writes it. One call of a function with
    /// the same arguments is made at one time.
    pub fn expect_call(self, node: &str, method: &str, args: &str, value: &str) -> Self {
        let [node, method, args, value] = [node, method, args, value].map(quoted);
        self.timed(&[
            r#""call":"#,
            &node,
            r#","method":"#,
            &method,
            r#","args":"#,
            &args,
            r#","value":"#,
            &value,
        ])
    }

    fn timed(mut self, members: &[&str]) -> Self {
        let at = self.now.to_string();
        let step = [r#"{"at":"#, &at, ",", &members.concat(), "}"].concat();
        self.steps.push(step);
        self
    }

    /// The line that says this playtest of the test named `test`.
    pub fn line(&self, test: &str) -> String {
        let mut members = Vec::from([
            [r#""test":"#, &quoted(test)].concat(),
            [r#""waited":"#, &self.now.to_string()].concat(),
            [r#""steps":["#, &self.steps.join(","), "]"].concat(),
        ]);
        if let Some(scene) = &self.scene {
            members.push([r#""scene":"#, scene].concat());
        }
        if let Some(seconds) = self.seconds {
            members.push([r#""seconds":"#, &seconds.to_string()].concat());
        }
        [MARK, "{", &members.join(","), "}\n"].concat()
    }

    /// Hand the playtest to `run_tests`, under the name of the running test.
    pub fn play(self) {
        let thread = std::thread::current();
        // The harness names each thread it runs a test on by that test.
        let test: String = thread.name().into_iter().collect();
        // Past the capture of the test harness, whole, and apart from what
        // the harness says on its standard output.
        let said = std::io::stderr().write_all(self.line(&test).as_bytes());
        assert!(
            said.is_ok(),
            "the playtest could not be handed to run_tests"
        );
    }
}
