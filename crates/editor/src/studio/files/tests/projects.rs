//! Starting a game project and leaving it.

use super::*;
use visual::semantic::Symbols;

impl Editor {
    fn start_project(&mut self, name: &str) {
        self.command(F::NewProject);
        self.settle();
        self.act(Action::Name(String::from(name)));
        self.act(Action::Submit);
        self.settle();
    }

    fn symbols(&self) -> Option<&Symbols> {
        let document = self.studio.workspace.document()?;
        Some(document.authoring().symbols())
    }
}

#[test]
fn a_new_project_is_a_settings_file_and_a_document_with_a_class() -> Outcome {
    let mut editor = Editor::new()?;
    editor.start_project("Quest");
    let dir = editor.scratch.file("Quest");
    let text = fs::read_to_string(dir.join("project.godot"))?;
    assert!(text.contains("config/name=\"Quest\""), "{text}");
    assert_eq!(fs::read_dir(&dir)?.count(), 1, "nothing else is written");
    assert!(editor.dialog().is_none());
    assert_eq!(editor.studio.prefs.project.as_deref(), Some(dir.as_path()));
    let classes = editor.symbols().map(|symbols| symbols.classes.len());
    assert_eq!(classes, Some(1));
    Ok(())
}

#[test]
fn a_project_that_is_there_is_used_as_it_is() -> Outcome {
    let mut editor = Editor::new()?;
    let dir = editor.scratch.file("Quest");
    fs::create_dir(&dir)?;
    let text = "; mine\nconfig_version=5\n";
    fs::write(dir.join("project.godot"), text)?;
    editor.start_project("Quest");
    assert_eq!(fs::read_to_string(dir.join("project.godot"))?, text);
    assert_eq!(editor.studio.prefs.project, Some(dir));
    // A name the system does not allow is told in the form.
    editor.start_project("a:b");
    assert!(matches!(editor.dialog(), Some(Dialog::Browse(held)) if held.error().is_some()));
    Ok(())
}

#[test]
fn closing_a_project_asks_for_what_is_not_saved_and_leaves_the_rest_open() -> Outcome {
    let mut editor = Editor::new()?;
    let before = editor.documents();
    editor.start_project("Quest");
    let dir = editor.scratch.file("Quest");
    editor.command(F::Save);
    editor.settle();
    editor.act(Action::Name(String::from("Hero")));
    editor.act(Action::Submit);
    editor.settle();
    assert!(dir.join("Hero.fwdoc").exists());
    editor.add();

    editor.command(F::CloseProject);
    let asked = |editor: &Editor| {
        let after = After::Project;
        matches!(editor.dialog(), Some(Dialog::Unsaved { after: held, .. }) if *held == after)
    };
    assert!(asked(&editor));
    editor.act(Action::Cancel);
    assert_eq!(editor.studio.prefs.project, Some(dir));
    editor.command(F::CloseProject);
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(editor.studio.prefs.project, None);
    assert_eq!(editor.documents(), before);
    Ok(())
}
