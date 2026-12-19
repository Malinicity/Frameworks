//! A formula typed in its dialog becomes nodes in the graph in front.

use crate::studio::files::{Action, Dialog, Files};
use crate::studio::menu::Command;
use crate::studio::{Message, Studio};
use visual::graph::{GraphError, Kind};

fn typed(studio: &mut Studio, text: &str) -> Result<(), GraphError> {
    let ask = Command::Formula.message(studio);
    drop(studio.update(ask.ok_or(GraphError::Unresolved)?));
    drop(studio.update(Message::File(Action::Formula(text.into()))));
    drop(studio.update(Message::File(Action::Submit)));
    Ok(())
}

#[test]
fn a_formula_adds_its_nodes_selected_and_a_wrong_one_says_why() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.files = Files::new(None, None);
    let before = studio.session().graph().nodes().count();

    typed(&mut studio, "health - missing")?;
    let Some(Dialog::Formula { text, error }) = &studio.files.dialog else {
        return Err(GraphError::Unresolved);
    };
    assert_eq!(text, "health - missing");
    assert_eq!(
        *error,
        Some("A name in the formula is no variable or parameter here.")
    );
    assert_eq!(studio.session().graph().nodes().count(), before);
    drop(studio.update(Message::File(Action::Cancel)));

    typed(&mut studio, "health - amount * 2")?;
    if let Some(Dialog::Formula { error, .. }) = &studio.files.dialog {
        assert_eq!(*error, None);
    }
    assert!(studio.files.dialog.is_none());
    let graph = studio.session().graph();
    // The variable read, the product and the difference.
    assert_eq!(graph.nodes().count(), before + 3);
    assert_eq!(studio.selection.len(), 3);
    let multiplies = graph
        .nodes()
        .filter(|node| studio.selection.contains(&node.id()) && node.kind() == Kind::Multiply);
    assert_eq!(multiplies.count(), 1);
    Ok(())
}
