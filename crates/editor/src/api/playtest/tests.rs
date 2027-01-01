use super::*;
use builder::playtest::Playtest as Written;

fn read(written: &Written) -> Result<Playtest, String> {
    let mut found = declared(&written.line("modules::door::tests::opens"));
    let held = found.pop().and_then(|held| held.held).ok_or("not read")?;
    parsed(held).map_err(|why| why.message)
}

#[test]
fn what_a_test_writes_is_read_as_the_steps_of_run_game_and_its_watch() -> Result<(), String> {
    let written = Written::new()
        .wait(500)
        .action("ui_accept")
        .wait(2000)
        .expect_hidden("Menu/Start")
        .expect_control("Hud")
        .expect_log("\"begun\"\n\\");
    let held = read(&written)?;
    let argument = "--frameworks-input=500:press:ui_accept;600:release:ui_accept;2500:controls";
    assert_eq!(held.input.as_deref(), Some(argument));
    assert_eq!(held.seconds, 2 + AFTER);
    let steps: Vec<usize> = held.expected.iter().map(|(step, _)| *step).collect();
    assert_eq!(steps, [2, 3, 4]);
    let said = held.expected.last().map(|(_, held)| held);
    assert!(matches!(said, Some(Expected::Printed(text)) if text == "\"begun\"\n\\"));
    // What is waited after the last step is run too.
    let waited = read(&Written::new().scene("res://a.tscn").wait(9000))?;
    assert_eq!((waited.seconds, waited.scene.is_some()), (9 + AFTER, true));
    assert!(read(&Written::new().seconds(0)).is_err());
    // A function asked twice at one time is called once, its marks escaped.
    let called = Written::new()
        .wait(100)
        .expect_call("A/Rules", "hit", "[\"a:b;c%\"]", "1")
        .expect_call("A/Rules", "hit", "[\"a:b;c%\"]", "2");
    assert_eq!(
        read(&called)?.input.as_deref(),
        Some("--frameworks-input=100:call:A/Rules:hit:[\"a%3Ab%3Bc%25\"]")
    );
    // A call may change what the next one finds: those of one time keep their order.
    let ordered = Written::new()
        .wait(100)
        .expect_call("A/Rules", "start", "[]", "true")
        .expect_call("A/Rules", "count", "[]", "1");
    assert_eq!(
        read(&ordered)?.input.as_deref(),
        Some("--frameworks-input=100:call:A/Rules:start:[];100:call:A/Rules:count:[]")
    );
    // More calls than a `watch` holds entries, made at one time, are one entry.
    let mut many = Written::new().wait(100);
    for at in 0..70 {
        let asked = ["[", &at.to_string(), "]"].concat();
        many = many.expect_call("A/Rules", "count", &asked, "1");
    }
    let long = read(&many)?.input.ok_or("no argument")?;
    assert_eq!(long.matches("100:call:").count(), 70);
    Ok(())
}

#[test]
fn what_is_expected_is_read_from_the_frame_of_its_time() -> Result<(), String> {
    let watched: Vec<Json> = [
        r#"{"at":410,"control":"/root/A/Go","visible":true}"#,
        r#"{"at":910,"controls":0}"#,
        r#"{"at":910,"player":"/root/A/Anim","clip":"walk"}"#,
        r#"{"at":910,"player":"/root/A/Tree","states":[{"state":"run"}]}"#,
        r#"{"at":1010,"call":"/root/A/Rules","method":"hit","args":"[6, 2]","value":"12"}"#,
    ]
    .iter()
    .filter_map(|line| parse_json(line))
    .collect();
    let written = Written::new()
        .wait(400)
        .expect_control("A/Go")
        .expect_control("o")
        .wait(500)
        .expect_hidden("Go")
        .expect_clip("Anim", "walk")
        .expect_state("A/Tree", "run")
        .expect_clip("Anim", "idle")
        .wait(100)
        .expect_control("A/Go")
        .expect_log("pressed")
        .expect_call("Rules", "hit", "[6, 2]", "12")
        .expect_call("Rules", "hit", "[6, 2]", "13")
        .expect_call("Rules", "hit", "[1, 2]", "12");
    let held = read(&written)?;
    let log = ["[input] 500 ms pressed"];
    let met: Vec<bool> = held
        .expected
        .iter()
        .map(|(_, expected)| met(expected, &watched, &log).is_ok())
        .collect();
    let wanted = [
        true, false, true, true, true, false, false, false, true, false, false,
    ];
    assert_eq!(met, wanted);
    Ok(())
}
