//! What a document states about itself, each thing once and in the order the
//! writer uses.

use super::super::{FormatError, GraphId, Problem};
use super::lines::Line;
use crate::graph::Position;
use crate::semantic::{Mark, Settings};

pub(super) fn setting(
    word: &str,
    mut line: Line<'_>,
    settings: &mut Settings,
) -> Result<(), FormatError> {
    if word == "bookmark" {
        let graph = GraphId::new(line.parse()?);
        let at = Position::new(line.parse()?, line.parse()?);
        let node = if line.at_text() {
            None
        } else {
            Some(line.parse()?)
        };
        let name = line.text()?.into_boxed_str();
        settings.marks.push(Mark {
            name,
            graph,
            node,
            at,
        });
        return line.finish();
    }
    let late = settings.tool || (word == "library" && settings.library.is_some());
    let repeated = settings.excluded || (late && word != "excluded");
    if repeated || !settings.marks.is_empty() {
        return Err(line.fail(Problem::Malformed));
    }
    match word {
        "library" => settings.library = Some(line.text()?.into_boxed_str()),
        "tool" => settings.tool = true,
        _ => settings.excluded = true,
    }
    line.finish()
}
