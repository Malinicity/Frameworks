//! Remapping: what a key does, what is shown and what is kept per user.

use super::{Chord, Msg, Press, ROWS, row_of, shown};
use crate::storage::tests::Scratch;
use crate::studio::files::{Action, Dialog, Files};
use crate::studio::help::Aid;
use crate::studio::menu::Command;
use crate::studio::{Message, Studio, shortcut};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};

type Outcome = Result<(), &'static str>;

fn studio(scratch: &Scratch) -> Result<Studio, &'static str> {
    let mut studio = Studio::new().map_err(|_| "studio")?;
    studio.files = Files::new(None, None);
    studio.preferences = Some(scratch.path().join("preferences.txt"));
    studio.load_shortcuts();
    Ok(studio)
}

fn stored(scratch: &Scratch) -> Option<String> {
    std::fs::read_to_string(scratch.path().join("keyboard-shortcuts.txt")).ok()
}

fn key(character: &str, code: Code, modifiers: Modifiers) -> keyboard::Event {
    let key = Key::Character(character.into());
    keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: Physical::Code(code),
        location: Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

fn undo_keys() -> keyboard::Event {
    key("z", Code::KeyZ, Modifiers::COMMAND)
}

fn new_keys() -> keyboard::Event {
    key("z", Code::KeyZ, Modifiers::COMMAND | Modifiers::ALT)
}

fn send(studio: &mut Studio, message: Msg) {
    drop(studio.update(Message::File(Action::Keys(message))));
}

fn open(studio: &mut Studio) {
    drop(studio.update(Message::Aid(Aid::Shortcuts)));
}

fn row(command: Command) -> Result<usize, &'static str> {
    row_of(command).ok_or("no row")
}

/// Record `chord` as the first key of `command`.
fn record(studio: &mut Studio, command: Command, chord: Chord) -> Outcome {
    send(studio, Msg::Record(row(command)?, 0));
    assert!(studio.records_keys());
    send(studio, Msg::Key(Press::Chord(chord)));
    Ok(())
}

fn clash(studio: &Studio) -> Option<usize> {
    match &studio.files.dialog {
        Some(Dialog::Shortcuts(form)) => form.clash?.taken().map(|(_, holder)| holder).next(),
        _ => None,
    }
}

#[test]
fn a_changed_chord_runs_the_command_is_shown_and_only_it_is_kept() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "scratch")?;
    let mut studio = studio(&scratch)?;
    open(&mut studio);
    let chord = Chord::letter('z').ctrl().alt();
    record(&mut studio, Command::Undo, chord)?;
    assert!(!studio.records_keys());
    assert!(matches!(shortcut(&new_keys()), Some(Command::Undo)));
    assert!(shortcut(&undo_keys()).is_none());
    assert_eq!(shown(Command::Undo), "Ctrl+Alt+Z");
    assert_eq!(
        stored(&scratch).as_deref(),
        Some("frameworks-shortcuts 1\nEdit.Undo\tCtrl+Alt+Z\tnone\n")
    );

    // Another start reads it.
    super::activate(super::Keymap::DEFAULT);
    let _again = self::studio(&scratch)?;
    assert!(matches!(shortcut(&new_keys()), Some(Command::Undo)));

    send(&mut studio, Msg::Reset(row(Command::Undo)?));
    assert!(matches!(shortcut(&undo_keys()), Some(Command::Undo)));
    assert_eq!(
        stored(&scratch).as_deref(),
        Some("frameworks-shortcuts 1\n")
    );
    Ok(())
}

#[test]
fn a_chord_in_use_is_a_conflict_until_it_is_reassigned() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "scratch")?;
    let mut studio = studio(&scratch)?;
    open(&mut studio);
    let save = Command::File(crate::studio::files::FileCommand::Save);
    record(&mut studio, Command::Undo, Chord::letter('s').ctrl())?;
    assert_eq!(clash(&studio), Some(row(save)?));
    assert_eq!(shown(save), "Ctrl+S");
    assert_eq!(shown(Command::Undo), "Ctrl+Z");
    assert_eq!(stored(&scratch), None);

    send(&mut studio, Msg::Reassign);
    assert_eq!(clash(&studio), None);
    assert_eq!(shown(Command::Undo), "Ctrl+S");
    assert_eq!(shown(save), "");

    // A reset does not take back by itself what another command now holds.
    record(&mut studio, save, Chord::letter('z').ctrl())?;
    send(&mut studio, Msg::Reset(row(Command::Undo)?));
    assert_eq!(clash(&studio), Some(row(save)?));
    assert_eq!(shown(Command::Undo), "Ctrl+S");
    Ok(())
}

#[test]
fn a_reset_whose_two_chords_are_both_held_elsewhere_is_one_decision() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "scratch")?;
    let mut studio = studio(&scratch)?;
    open(&mut studio);
    send(&mut studio, Msg::Remove(row(Command::Redo)?, 0));
    send(&mut studio, Msg::Remove(row(Command::Redo)?, 1));
    record(&mut studio, Command::Cut, Chord::letter('z').ctrl().shift())?;
    record(&mut studio, Command::Copy, Chord::letter('y').ctrl())?;
    send(&mut studio, Msg::Reset(row(Command::Redo)?));
    send(&mut studio, Msg::Reassign);
    assert_eq!(clash(&studio), None);
    assert_eq!(shown(Command::Redo), "Ctrl+Shift+Z");
    assert_eq!(
        (shown(Command::Cut), shown(Command::Copy)),
        ("".into(), "".into())
    );
    Ok(())
}

#[test]
fn a_removed_chord_stays_removed_and_escape_records_nothing() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "scratch")?;
    let mut studio = studio(&scratch)?;
    open(&mut studio);
    send(&mut studio, Msg::Record(row(Command::Undo)?, 0));
    send(&mut studio, Msg::Key(Press::Escape));
    assert!(!studio.records_keys() && studio.files.dialog.is_some());
    send(&mut studio, Msg::Remove(row(Command::Undo)?, 0));
    assert!(shortcut(&undo_keys()).is_none());
    assert_eq!(shown(Command::Undo), "");
    send(&mut studio, Msg::ResetAll);
    assert_eq!(shown(Command::Undo), "Ctrl+Z");
    Ok(())
}

#[test]
fn a_file_that_cannot_be_read_is_reported_and_left_as_it_is() -> Outcome {
    for held in [
        "frameworks-shortcuts 9\n",
        "frameworks-shortcuts 1\nEdit.Gone\tCtrl+J\tnone\n",
        "frameworks-shortcuts 1\nEdit.Undo\tCtrl+J\tnone\nEdit.Redo\tCtrl+J\tnone\n",
        "frameworks-shortcuts 1\nEdit.Undo\tCtrl+J\tnone",
    ] {
        let scratch = Scratch::new().map_err(|_| "scratch")?;
        let file = scratch.path().join("keyboard-shortcuts.txt");
        std::fs::write(&file, held).map_err(|_| "write")?;
        let mut studio = studio(&scratch)?;
        assert!(studio.status.contains("keyboard shortcuts file"), "{held}");
        open(&mut studio);
        record(&mut studio, Command::Undo, Chord::letter('j').ctrl().alt())?;
        assert_eq!(shown(Command::Undo), "Ctrl+Z", "{held}");
        assert_eq!(stored(&scratch).as_deref(), Some(held));
        // Replacing it is something the user asks for.
        send(&mut studio, Msg::ResetAll);
        assert_eq!(
            stored(&scratch).as_deref(),
            Some("frameworks-shortcuts 1\n")
        );
    }
    Ok(())
}

#[test]
fn every_command_of_a_menu_can_be_remapped_and_no_default_is_given_twice() {
    for held in crate::studio::menu::listed() {
        assert!(row_of(held.command).is_some(), "{}", held.label);
    }
    let listed = crate::studio::menu::listed();
    for row in ROWS.iter().filter(|row| row.title.is_none()) {
        let offered =
            |held: &crate::studio::menu::Listed| row_of(held.command) == row_of(row.command);
        assert!(listed.iter().any(offered), "{}", row.name);
    }
    let mut names: Vec<_> = ROWS.iter().map(|row| row.name).collect();
    let mut chords: Vec<String> = ROWS
        .iter()
        .flat_map(|row| row.keys.iter().flatten())
        .map(|chord| chord.text())
        .collect();
    for chord in ROWS.iter().flat_map(|row| row.keys.iter().flatten()) {
        assert_eq!(Chord::parse(&chord.text()), Some(*chord));
        assert!(!chord.reserved(), "{}", chord.text());
    }
    let (named, chorded) = (names.len(), chords.len());
    names.sort_unstable();
    names.dedup();
    chords.sort_unstable();
    chords.dedup();
    assert_eq!((names.len(), chords.len()), (named, chorded));
}

#[test]
fn while_recording_a_press_is_the_chord_and_not_its_command() {
    let heard = |event| {
        super::recording(
            iced::Event::Keyboard(event),
            iced::event::Status::Ignored,
            iced::window::Id::unique(),
        )
    };
    let pressed = heard(undo_keys());
    assert!(matches!(
        pressed,
        Some(Message::File(Action::Keys(Msg::Key(Press::Chord(chord)))))
            if chord == Chord::letter('z').ctrl()
    ));
    let modifier = keyboard::Event::KeyPressed {
        key: Key::Named(Named::Control),
        modified_key: Key::Named(Named::Control),
        physical_key: Physical::Code(Code::ControlLeft),
        location: Location::Left,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    };
    assert!(heard(modifier).is_none());
}

#[test]
fn what_cannot_be_assigned_is_refused() {
    assert!(Chord::named(Named::Tab).reserved());
    assert!(Chord::named(Named::F4).alt().reserved());
    assert!(!Chord::named(Named::Tab).ctrl().reserved());
    assert_eq!(Chord::parse("Ctrl+Escape"), None);
    assert_eq!(Chord::parse("Enter"), None);
}

#[test]
fn a_minus_alone_is_a_key_and_is_kept() -> Outcome {
    let scratch = Scratch::new().map_err(|_| "scratch")?;
    let mut editor = studio(&scratch)?;
    open(&mut editor);
    record(&mut editor, Command::Undo, Chord::letter('-'))?;
    assert_eq!(shown(Command::Undo), "-");

    // Another start reads it.
    super::activate(super::Keymap::DEFAULT);
    let _again = studio(&scratch)?;
    assert_eq!(shown(Command::Undo), "-");
    Ok(())
}
