use super::{Setting, setting, write_settings};
use std::io;

const HELD: &str = "; Engine configuration file.\nconfig_version=5\n\n[application]\n\nconfig/name=\"Game\"\nconfig/description=\"Two\n[input]\nconfig/name=\\\"decoy\\\"\"\n\n[input]\n\nmove={\n\"deadzone\": 0.5,\n\"events\": []\n}\n\"big jump\"={\n\"deadzone\": 0.2,\n\"events\": []\n}\n\n[rendering]\n\nrenderer/rendering_method=\"mobile\"\n";

const fn of<'a>(section: &'a str, key: &'a str, value: Option<&'a str>) -> Setting<'a> {
    Setting {
        section,
        key,
        value,
    }
}

#[test]
fn a_value_of_several_lines_is_replaced_where_it_is() -> io::Result<()> {
    let value = "{\n\"deadzone\": 0.3,\n\"events\": []\n}";
    let made = write_settings(HELD, &[of("input", "move", Some(value))])?;
    let expected = HELD.replacen("0.5", "0.3", 1);
    assert_eq!(made, expected);
    assert_eq!(setting(&made, "input", "move"), Some(value));
    Ok(())
}

#[test]
fn a_quoted_key_is_found_and_removed_whole() -> io::Result<()> {
    let made = write_settings(HELD, &[of("input", "big jump", None)])?;
    let gone = "\"big jump\"={\n\"deadzone\": 0.2,\n\"events\": []\n}\n";
    assert_eq!(made, HELD.replacen(gone, "", 1));
    assert_eq!(setting(&made, "input", "big jump"), None);
    Ok(())
}

#[test]
fn new_entries_follow_the_last_of_their_section_and_new_sections_the_file() -> io::Result<()> {
    let made = write_settings(
        HELD,
        &[
            of("input", "open door", Some("{}")),
            of("autoload", "Game", Some("\"*res://game.tscn\"")),
        ],
    )?;
    let added = HELD.replacen(
        "\"events\": []\n}\n\n[rendering]",
        "\"events\": []\n}\n\"open door\"={}\n\n[rendering]",
        1,
    );
    let added = [
        added.as_str(),
        "\n[autoload]\n\nGame=\"*res://game.tscn\"\n",
    ]
    .concat();
    assert_eq!(made, added);
    Ok(())
}

#[test]
fn a_file_with_carriage_returns_keeps_them_outside_texts() -> io::Result<()> {
    let held = "[input]\r\n\r\n";
    let made = write_settings(held, &[of("input", "a", Some("{\n\"b\": \"c\nd\"\n}"))])?;
    assert_eq!(made, "[input]\r\n\r\na={\r\n\"b\": \"c\nd\"\r\n}\r\n");
    Ok(())
}

#[test]
fn a_kept_value_that_has_the_line_ends_of_the_file_gets_them_once() -> io::Result<()> {
    let held = "[input]\r\n\r\na={\r\n\"b\": 1\r\n}\r\n";
    // As an action is rewritten: what is kept of it is read from the file.
    let value = "{\r\n\"b\": \"c\r\nd\",\n\"e\": []\r\n}";
    let made = write_settings(held, &[of("input", "a", Some(value))])?;
    let expected = "[input]\r\n\r\na={\r\n\"b\": \"c\r\nd\",\r\n\"e\": []\r\n}\r\n";
    assert_eq!(made, expected);
    Ok(())
}

#[test]
fn what_would_break_the_file_is_refused() {
    for value in ["", "{", "1}", "1\nother=2", "\"open", "[1\n[x]"] {
        assert!(write_settings(HELD, &[of("input", "a", Some(value))]).is_err());
    }
    assert!(write_settings(HELD, &[of("in put", "a", Some("1"))]).is_err());
    assert!(write_settings(HELD, &[of("input", "", Some("1"))]).is_err());
    assert!(write_settings("[input\n", &[of("input", "a", Some("1"))]).is_err());
}
