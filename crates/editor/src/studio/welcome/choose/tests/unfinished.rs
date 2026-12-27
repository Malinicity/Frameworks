//! A folder that New Project left unfinished: what is told about it and kept.

use super::*;

#[test]
fn what_an_unfinished_new_project_leaves_is_told_and_kept() -> Test {
    let text = document()?;
    let mut desk = Desk::new()?;
    let root = desk.folder("Half", &[("graphs/main.fwdoc", &text)])?;
    fs::create_dir(root.join("scenes"))?;
    let before = held(&root)?;
    desk.ask(&root);
    assert!(matches!(desk.decision(), Some(Decision::Partial(_))));
    assert_eq!(desk.screen(), Screen::Welcome(Step::Home));
    assert_eq!(held(&root)?, before);

    // The empty folders for imported files are part of what it leaves.
    for folder in ["assets", "assets/images", "assets/audio"] {
        fs::create_dir(root.join(folder))?;
    }
    desk.ask(&root);
    assert!(matches!(desk.decision(), Some(Decision::Partial(_))));

    // Anything else in it, or a file out of order, is not that pattern.
    fs::write(root.join("notes.txt"), "mine")?;
    desk.ask(&root);
    assert!(matches!(desk.decision(), Some(Decision::Documents(_))));
    let odd = desk.folder("Odd", &[("export_presets.cfg", "")])?;
    fs::create_dir(odd.join("graphs"))?;
    fs::create_dir(odd.join("scenes"))?;
    desk.ask(&odd);
    assert!(matches!(desk.decision(), Some(Decision::NoProject(_))));
    Ok(())
}
