//! The `scene` and `input` of `run_game` and `debug_game`: where the real game
//! starts and what is pressed in it; and the `images` of `run_game`, when a
//! picture of it is taken. The Debug library of the game reads the steps it is
//! given.

use super::contract::{Refusal, number, object, text};
use super::params::{Params, wrong};
use builder::{Json, Profile};
use std::path::Path;

/// The most steps of one request.
pub(super) const STEPS: usize = 64;

/// The times `images` asks a picture at, in milliseconds, in their order and
/// each once. A picture needs a debug build, a run that draws, and Windows,
/// where the engine draws into a window that is on no screen.
pub(super) fn images(
    params: &mut Params,
    profile: Profile,
    headless: bool,
) -> Result<Vec<u64>, Refusal> {
    const SHAPE: &str = "a list of 1 to 64 times in milliseconds, each at most 600000";
    let held = match params.take("images") {
        None => return Ok(Vec::new()),
        Some(Json::List(held)) if !held.is_empty() && held.len() <= STEPS => held,
        Some(_) => return Err(wrong("images", SHAPE)),
    };
    let time = |held: &Json| held.index().filter(|at| *at <= 600_000).map(u64::from);
    let times: Option<Vec<u64>> = held.iter().map(time).collect();
    let mut times = times.ok_or_else(|| wrong("images", SHAPE))?;
    times.sort_unstable();
    times.dedup();
    if headless {
        return Err(wrong(
            "images",
            "asked without headless, which draws nothing",
        ));
    }
    if profile != Profile::Debug {
        return Err(wrong("images", "given, as input is, to a debug build"));
    }
    if !cfg!(windows) {
        let why = "asked on Windows: elsewhere the engine draws only into a window \
            that is on the screen";
        return Err(wrong("images", why));
    }
    Ok(times)
}

/// What became of each picture asked for in `folder`, by a run that `ended`
/// so: its file, or why there is none.
pub(super) fn taken(folder: &Path, times: &[u64], ended: &str) -> Json {
    let one = |at: &u64| {
        let named = |ending: &str| folder.join(["at-", &at.to_string(), ".", ending].concat());
        let file = named("png");
        let (path, why) = if file.is_file() {
            (text(&file.to_string_lossy()), Json::Null)
        } else {
            let why = match std::fs::read_to_string(named("why")) {
                Ok(said) => said,
                Err(_) if ended == "exited" => String::from("the game ended before this time"),
                Err(_) => String::from("the seconds of the run ended before this time"),
            };
            (Json::Null, text(&why))
        };
        object([("at", number(*at)), ("path", path), ("why", why)])
    };
    Json::List(times.iter().map(one).collect())
}

/// What a request says of them: the scene, still to be checked against the
/// project, and the argument of the steps of `input`, `watch` and `images`.
pub(super) fn asked(
    params: &mut Params,
    images: &[u64],
) -> Result<(Option<String>, Option<String>), Refusal> {
    let scene = params.optional_text("scene")?;
    let mut list = |name: &str| match params.take(name) {
        None => Ok(Vec::new()),
        Some(Json::List(held)) => Ok(held),
        Some(_) => Err(wrong(name, "a list of steps")),
    };
    let (steps, watches) = (list("input")?, list("watch")?);
    Ok((scene, input(steps, watches, images)?))
}

/// The scene to start, a file of the project in `res://` form.
pub(super) fn scene(project: &Path, asked: Option<String>) -> Result<Option<String>, Refusal> {
    let Some(asked) = asked else {
        return Ok(None);
    };
    let file = asked.strip_prefix("res://").filter(|held| {
        let scene = held.ends_with(".tscn") || held.ends_with(".scn");
        let inside = held.split(['/', '\\']).all(|part| part != "..");
        scene && inside && !held.contains(':')
    });
    match file {
        Some(file) if project.join(file).is_file() => Ok(Some(asked)),
        _ => Err(wrong("scene", "a scene of the project, res://….tscn")),
    }
}

/// Add to `steps` what `watch` asks to see, and when.
fn watch(held: Vec<Json>, steps: &mut Vec<(u64, String)>) -> Result<(), Refusal> {
    const SHAPE: &str = "at most 64 of {at, controls?: true, players?: [node name or \
        path], calls?: [{node, method, args?: the engine's text of an Array}]}, each \
        with one of the three, at in milliseconds";
    if held.len() > STEPS {
        return Err(wrong("watch", SHAPE));
    }
    for entry in held {
        let mut params = Params::within("watch", entry)?;
        let at: u32 = params.number("at")?;
        let controls = params.flag("controls")? == Some(true);
        let mut list = |name: &str| match params.take(name) {
            None => Ok(Vec::new()),
            Some(Json::List(held)) => Ok(held),
            Some(_) => Err(wrong("watch", SHAPE)),
        };
        let (players, calls) = (list("players")?, list("calls")?);
        params.end()?;
        let nothing = !controls && players.is_empty() && calls.is_empty();
        if at > 600_000 || nothing || players.len() > STEPS || calls.len() > STEPS {
            return Err(wrong("watch", SHAPE));
        }
        let at = u64::from(at);
        if controls {
            steps.push((at, "controls".into()));
        }
        for player in players {
            // Both marks part the steps of the argument.
            let named = player
                .text()
                .filter(|held| !held.is_empty() && !held.contains([':', ';']));
            let named = named.ok_or_else(|| wrong("watch", SHAPE))?;
            steps.push((at, ["player:", named].concat()));
        }
        for call in calls {
            let mut params = Params::within("calls", call)?;
            let (node, method) = (params.text("node")?, params.text("method")?);
            let args = match params.optional_text("args")? {
                Some(held) => held,
                None => String::from("[]"),
            };
            params.end()?;
            if node.is_empty() || method.is_empty() {
                return Err(wrong("watch", SHAPE));
            }
            let [node, method, args] = [node, method, args].map(|held| escaped(&held));
            steps.push((at, ["call:", &node, ":", &method, ":", &args].concat()));
        }
    }
    Ok(())
}

/// Both marks part the steps of the argument, so they and `%` are written as
/// the game reads them back.
fn escaped(said: &str) -> String {
    said.replace('%', "%25")
        .replace(':', "%3A")
        .replace(';', "%3B")
}

/// The argument that says `input`, `watch` and `images`, or none without steps.
pub(super) fn input(
    held: Vec<Json>,
    watches: Vec<Json>,
    images: &[u64],
) -> Result<Option<String>, Refusal> {
    const SHAPE: &str = "at most 64 of {at, action, for?}, {at, x, y} or \
        {at, x, y, button: left|right|middle, for?}, times in milliseconds";
    if held.len() > STEPS {
        return Err(wrong("input", SHAPE));
    }
    let mut steps: Vec<(u64, String)> = Vec::new();
    for entry in held {
        let mut params = Params::within("input", entry)?;
        let millis = |said: u32| {
            (said <= 600_000)
                .then_some(u64::from(said))
                .ok_or_else(|| wrong("input", SHAPE))
        };
        let at = millis(params.number("at")?)?;
        let action = params.optional_text("action")?;
        let lasts: Option<u32> = params.optional("for")?;
        let x: Option<i32> = params.optional("x")?;
        let y: Option<i32> = params.optional("y")?;
        let button = params.optional_text("button")?;
        params.end()?;
        let there = |x: i32, y: i32| [x.to_string(), ":".into(), y.to_string()].concat();
        match (action, x, y, button.as_deref()) {
            (Some(action), None, None, None)
                if !action.is_empty() && !action.contains([':', ';']) =>
            {
                let lasts = lasts.map_or(Ok(100), millis)?;
                steps.push((at, ["press:", &action].concat()));
                steps.push((at + lasts, ["release:", &action].concat()));
            }
            (None, Some(x), Some(y), None) if lasts.is_none() => {
                steps.push((at, ["pointer:", &there(x, y)].concat()));
            }
            (None, Some(x), Some(y), Some(button @ ("left" | "right" | "middle"))) => {
                let lasts = lasts.map_or(Ok(100), millis)?;
                steps.push((at, ["down:", button, ":", &there(x, y)].concat()));
                // Released where the pointer is by then: a `pointer` step of
                // the time the button is held drags.
                steps.push((at + lasts, ["up:", button].concat()));
            }
            _ => return Err(wrong("input", SHAPE)),
        }
    }
    // At one time, what is pressed is given before what is watched.
    watch(watches, &mut steps)?;
    steps.extend(images.iter().map(|at| (*at, String::from("image"))));
    steps.sort_by_key(|(at, _)| *at);
    let said: Vec<String> = steps
        .iter()
        .map(|(at, step)| [&at.to_string(), ":", step].concat())
        .collect();
    let said = (!said.is_empty()).then(|| ["--frameworks-input=", &said.join(";")].concat());
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_a_press_and_a_release_of_the_button_there() -> Result<(), String> {
        let said = |text: &str| builder::parse_json(text).ok_or_else(|| String::from("json"));
        let steps = vec![said(r#"{"at":500,"x":100,"y":50,"button":"left"}"#)?];
        let argument = input(steps, Vec::new(), &[]).map_err(|held| held.message)?;
        assert_eq!(
            argument.as_deref(),
            Some("--frameworks-input=500:down:left:100:50;600:up:left")
        );
        let dragged = vec![
            said(r#"{"at":0,"x":10,"y":10,"button":"left","for":600}"#)?,
            said(r#"{"at":300,"x":200,"y":10}"#)?,
        ];
        let argument = input(dragged, Vec::new(), &[]).map_err(|held| held.message)?;
        assert_eq!(
            argument.as_deref(),
            Some("--frameworks-input=0:down:left:10:10;300:pointer:200:10;600:up:left")
        );
        let refused = |step| input(vec![step], Vec::new(), &[]).is_err();
        assert!(refused(said(r#"{"at":1,"x":1,"y":1,"button":"thumb"}"#)?));
        assert!(refused(said(r#"{"at":1,"button":"left"}"#)?));
        Ok(())
    }

    #[test]
    fn a_watch_is_steps_of_its_time_after_what_is_pressed_then() -> Result<(), String> {
        let said = |text: &str| builder::parse_json(text).ok_or_else(|| String::from("json"));
        let steps = vec![said(r#"{"at":900,"action":"a","for":100}"#)?];
        let watches = vec![said(
            r#"{"at":900,"controls":true,"players":["Hero/Player"]}"#,
        )?];
        let argument = input(steps, watches, &[900]).map_err(|held| held.message)?;
        assert_eq!(
            argument.as_deref(),
            Some(concat!(
                "--frameworks-input=900:press:a;900:controls;",
                "900:player:Hero/Player;900:image;1000:release:a"
            ))
        );
        for wrong in [r#"{"at":1}"#, r#"{"at":1,"players":["a:b"]}"#] {
            assert!(
                input(Vec::new(), vec![said(wrong)?], &[]).is_err(),
                "{wrong}"
            );
        }
        // The game starts each such line with what the log reader takes it by.
        let game = include_str!("../../../compiler/src/emit/templates/drive.rs.tmpl");
        let marked = [r#"const WATCHED: &str = ""#, crate::studio::WATCHED, "\""].concat();
        assert!(game.contains(&marked), "{marked}");
        Ok(())
    }

    #[test]
    fn pictures_are_refused_where_nothing_would_be_drawn() -> Result<(), String> {
        let asked = |said: &str, profile, headless| {
            let held = builder::parse_json(said).ok_or_else(|| String::from("json"))?;
            let mut params = Params::within("params", held).map_err(|held| held.message)?;
            images(&mut params, profile, headless).map_err(|held| held.message)
        };
        let drawn = |said| asked(said, Profile::Debug, false);
        assert_eq!(asked("{}", Profile::Release, true), Ok(Vec::new()));
        for wrong in [r#"{"images":[]}"#, r#"{"images":[600001]}"#] {
            assert!(drawn(wrong).is_err(), "{wrong}");
        }
        let one = r#"{"images":[900,5,900]}"#;
        let why = asked(one, Profile::Debug, true).err().ok_or("taken")?;
        assert!(why.contains("headless"), "{why}");
        assert!(asked(one, Profile::Release, false).is_err());
        assert_eq!(drawn(one).ok(), cfg!(windows).then(|| vec![5, 900]));
        Ok(())
    }

    #[test]
    fn a_held_action_is_a_press_and_a_release_in_time_order() -> Result<(), String> {
        let said = |text: &str| builder::parse_json(text).ok_or_else(|| String::from("json"));
        let steps = vec![
            said(r#"{"at":2000,"x":640,"y":360}"#)?,
            said(r#"{"at":1000,"action":"move_forward","for":500}"#)?,
        ];
        let argument = input(steps, Vec::new(), &[]).map_err(|held| held.message)?;
        assert_eq!(
            argument.as_deref(),
            Some(concat!(
                "--frameworks-input=1000:press:move_forward;",
                "1500:release:move_forward;2000:pointer:640:360"
            ))
        );
        assert!(input(vec![said(r#"{"at":-1,"action":"a"}"#)?], Vec::new(), &[]).is_err());
        assert!(scene(Path::new("."), Some("res://../x.tscn".into())).is_err());
        Ok(())
    }
}
