//! The `scene` and `input` of `run_game` and `debug_game`: where the real game
//! starts and what is pressed in it. The Debug library of the game reads the
//! steps it is given.

use super::contract::Refusal;
use super::params::{Params, wrong};
use builder::Json;
use std::path::Path;

/// The most steps of one request.
const STEPS: usize = 64;

/// What a request says of the two: the scene, still to be checked against the
/// project, and the argument of the steps.
pub(super) fn asked(params: &mut Params) -> Result<(Option<String>, Option<String>), Refusal> {
    let scene = params.optional_text("scene")?;
    let steps = match params.take("input") {
        None => Vec::new(),
        Some(Json::List(held)) => held,
        Some(_) => return Err(wrong("input", "a list of steps")),
    };
    Ok((scene, input(steps)?))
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

/// The argument that says `input`, or none without steps.
fn input(held: Vec<Json>) -> Result<Option<String>, Refusal> {
    const SHAPE: &str = "at most 64 of {at, action, for?} or {at, x, y}, times in milliseconds";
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
        params.end()?;
        match (action, x, y) {
            (Some(action), None, None) if !action.is_empty() && !action.contains([':', ';']) => {
                let lasts = lasts.map_or(Ok(100), millis)?;
                steps.push((at, ["press:", &action].concat()));
                steps.push((at + lasts, ["release:", &action].concat()));
            }
            (None, Some(x), Some(y)) if lasts.is_none() => {
                let said = ["pointer:", &x.to_string(), ":", &y.to_string()].concat();
                steps.push((at, said));
            }
            _ => return Err(wrong("input", SHAPE)),
        }
    }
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
    fn a_held_action_is_a_press_and_a_release_in_time_order() -> Result<(), String> {
        let said = |text: &str| builder::parse_json(text).ok_or_else(|| String::from("json"));
        let steps = vec![
            said(r#"{"at":2000,"x":640,"y":360}"#)?,
            said(r#"{"at":1000,"action":"move_forward","for":500}"#)?,
        ];
        let argument = input(steps).map_err(|held| held.message)?;
        assert_eq!(
            argument.as_deref(),
            Some(concat!(
                "--frameworks-input=1000:press:move_forward;",
                "1500:release:move_forward;2000:pointer:640:360"
            ))
        );
        assert!(input(vec![said(r#"{"at":-1,"action":"a"}"#)?]).is_err());
        assert!(scene(Path::new("."), Some("res://../x.tscn".into())).is_err());
        Ok(())
    }
}
