//! What a machine of the idle step reads of its tree is what the last advance
//! left, read once. The engine advances the tree on its own and leaves it as it
//! was when it does not: the tree says when it has applied an advance, and one
//! that is not active, or that nobody advances, tells nothing again and moves
//! nothing.

use super::super::writer::Writer;
use super::report;
use crate::ir::Machine;

/// The value of the tree that is true from an advance until it is read.
const APPLIED: &str = "applied";

/// The lines that have the tree note each advance it applies.
pub(super) fn hear(w: &mut Writer, machine: &Machine) {
    w.open("{");
    w.line(&["let applied = support::name(\"", APPLIED, "\");"].concat());
    w.line("tree.set_meta(&applied, &false.to_variant());");
    let note = [
        "let noted = godot::builtin::Callable::from_object_method(&tree, \"set_meta\")",
        ".bindv(&godot::builtin::varray![&applied.to_variant(), &true.to_variant()].upcast_any_array());",
    ];
    w.line(&note.concat());
    w.open("if tree.connect(\"mixer_applied\", &noted) != godot::global::Error::OK {");
    let lost = "The advances of the AnimationTree cannot be heard.";
    report(w, lost, &machine.site.number().to_string());
    w.close("}");
    w.close("}");
}

/// The lines that make `advanced` whether there is an advance to read, which
/// this step reads.
pub(super) fn taken(w: &mut Writer) {
    w.line(&["let applied = support::name(\"", APPLIED, "\");"].concat());
    w.line("let advanced = tree.get_meta(&applied).booleanize();");
    w.open("if advanced {");
    w.line("tree.set_meta(&applied, &false.to_variant());");
    w.close("}");
}
