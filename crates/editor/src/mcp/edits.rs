//! The edits of a batch of `edit_document`: what each takes, and whether it
//! makes something that a later one can name.

use super::schema::{Kind, Param, needed, optional};

const NODE: Param = needed("node", Kind::Reference);
const IN: Param = needed("graph", Kind::Reference);
const WHICH: Param = needed("symbol", Kind::Reference);
const NAME: Param = needed("name", Kind::Text);
const NAMED: Param = optional("name", Kind::Text);
const X: Param = optional("x", Kind::Whole);
const Y: Param = optional("y", Kind::Whole);
const WIDTH: Param = optional("width", Kind::Count);
const HEIGHT: Param = optional("height", Kind::Count);
const TITLE: Param = optional("title", Kind::Text);
const FRAME: Param = needed("frame", Kind::Reference);
const PIN: Param = needed("pin", Kind::Text);
const OUTPUT: Param = needed("output", Kind::Flag);

/// The sorts of declaration that can be added.
const SORTS: Kind = Kind::OneOf(&[
    "variable",
    "function",
    "signal",
    "class",
    "interface",
    "structure",
    "enumeration",
    "macro",
    "table",
    "timeline",
    "dialogue",
    "state_tree",
    "query",
    "widget",
    "animation",
    "items",
    "quests",
    "rules",
    "host",
    "stated",
    "construction",
]);

pub(super) type Edit = (&'static str, bool, &'static [Param]);

pub(super) const EDITS: [Edit; 38] = [
    ("create_graph", true, &[NAME]),
    ("rename_graph", false, &[IN, NAME]),
    ("delete_graph", false, &[IN]),
    (
        "add_node",
        true,
        &[
            IN,
            needed("kind", Kind::Text),
            X,
            Y,
            optional("class", Kind::Reference),
        ],
    ),
    (
        "move_node",
        false,
        &[IN, NODE, needed("x", Kind::Whole), needed("y", Kind::Whole)],
    ),
    ("remove_node", false, &[IN, NODE]),
    (
        "set_node",
        false,
        &[
            IN,
            NODE,
            TITLE,
            optional("value", Kind::Text),
            optional("enabled", Kind::Flag),
            optional("breakpoint", Kind::Flag),
            optional("development", Kind::Flag),
        ],
    ),
    (
        "set_input",
        false,
        &[IN, NODE, PIN, needed("value", Kind::TextOrNull)],
    ),
    (
        "connect",
        false,
        &[IN, needed("from", Kind::End), needed("to", Kind::End)],
    ),
    (
        "disconnect",
        false,
        &[IN, optional("from", Kind::End), optional("to", Kind::End)],
    ),
    (
        "add_frame",
        true,
        &[
            IN,
            TITLE,
            optional("nodes", Kind::References),
            X,
            Y,
            WIDTH,
            HEIGHT,
        ],
    ),
    (
        "set_frame",
        false,
        &[
            IN,
            FRAME,
            TITLE,
            X,
            Y,
            WIDTH,
            HEIGHT,
            optional("attach", Kind::References),
            optional("detach", Kind::References),
        ],
    ),
    ("remove_frame", false, &[IN, FRAME]),
    (
        "extract",
        true,
        &[
            IN,
            needed("nodes", Kind::References),
            needed("into", Kind::OneOf(&["function", "macro", "collapsed"])),
            NAMED,
        ],
    ),
    ("expand_node", true, &[IN, NODE]),
    (
        "replace_node",
        true,
        &[IN, NODE, needed("kind", Kind::Text)],
    ),
    ("split", true, &[IN, NODE, PIN, OUTPUT]),
    ("recombine", false, &[IN, NODE]),
    ("promote", true, &[IN, NODE, PIN, OUTPUT, NAMED]),
    (
        "add_symbol",
        true,
        &[
            needed("sort", SORTS),
            NAMED,
            optional("owner", Kind::Reference),
            optional("type", Kind::Text),
            optional("value", Kind::Text),
        ],
    ),
    (
        "set_symbol",
        false,
        &[
            WHICH,
            optional("type", Kind::Text),
            optional("value", Kind::Text),
            optional("owner", Kind::ReferenceOrNull),
            optional("base", Kind::ReferenceOrNull),
            optional(
                "visibility",
                Kind::OneOf(&["public", "protected", "private"]),
            ),
            optional("access", Kind::OneOf(&["read_write", "read_only"])),
            optional("purity", Kind::OneOf(&["impure", "pure", "waits"])),
            optional("receiver", Kind::OneOf(&["instance", "static"])),
            optional("abstract", Kind::Flag),
            optional("ability", Kind::Flag),
            optional("deprecated", Kind::TextOrNull),
        ],
    ),
    (
        "set_signature",
        false,
        &[
            WHICH,
            optional("inputs", Kind::Ports),
            optional("outputs", Kind::Ports),
        ],
    ),
    (
        "implement",
        false,
        &[
            WHICH,
            needed("interface", Kind::Reference),
            optional("has", Kind::Flag),
        ],
    ),
    (
        "set_override",
        false,
        &[WHICH, needed("target", Kind::ReferenceOrNull)],
    ),
    (
        "set_row_link",
        false,
        &[
            WHICH,
            needed("field", Kind::Reference),
            needed("rows", Kind::ReferenceOrNull),
        ],
    ),
    (
        "set_start",
        false,
        &[
            WHICH,
            needed("member", Kind::Reference),
            needed("value", Kind::TextOrNull),
        ],
    ),
    (
        "set_export",
        false,
        &[WHICH, needed("export", Kind::ExportOrNull)],
    ),
    (
        "duplicate",
        true,
        &[
            optional("symbol", Kind::Reference),
            optional("graph", Kind::Reference),
        ],
    ),
    (
        "set_content",
        false,
        &[WHICH, needed("records", Kind::Lines)],
    ),
    ("remove_state", false, &[WHICH, needed("state", Kind::Text)]),
    (
        "remove_tree_variable",
        false,
        &[WHICH, needed("variable", Kind::Text)],
    ),
    (
        "configure",
        false,
        &[
            optional("library", Kind::TextOrNull),
            optional("tool", Kind::Flag),
            optional("excluded", Kind::Flag),
        ],
    ),
    (
        "import",
        true,
        &[needed("path", Kind::Text), optional("symbol", Kind::Count)],
    ),
    (
        "update_import",
        false,
        &[WHICH, optional("types", Kind::Flag)],
    ),
    ("update_members", false, &[]),
    ("rename", false, &[WHICH, NAME]),
    ("remove_symbol", false, &[WHICH]),
    ("restore", false, &[needed("document", Kind::Text)]),
];

const PLACE: Param = needed("node", Kind::Text);
const PARENT: Param = needed("parent", Kind::Text);
const PROPERTY: Param = needed("property", Kind::Text);

/// The edits of `compose_scene`: what each takes. A node is named by its path from the root
/// of the scene, `.` for the root.
pub(super) const SCENE_EDITS: &[(&str, &[Param])] = &[
    ("add_node", &[PARENT, NAME, needed("class", Kind::Text)]),
    (
        "instance_scene",
        &[PARENT, NAME, needed("scene", Kind::Text)],
    ),
    ("remove_node", &[PLACE]),
    ("rename_node", &[PLACE, NAME]),
    ("reparent_node", &[PLACE, PARENT]),
    ("change_class", &[PLACE, needed("class", Kind::Text)]),
    ("reorder_node", &[PLACE, needed("index", Kind::Count)]),
    (
        "transform_2d",
        &[
            PLACE,
            optional("position", Kind::Vector(2)),
            optional("rotation", Kind::Decimal),
            optional("scale", Kind::Vector(2)),
            optional("skew", Kind::Decimal),
        ],
    ),
    (
        "transform_3d",
        &[
            PLACE,
            optional("position", Kind::Vector(3)),
            optional("rotation", Kind::Vector(3)),
            optional("scale", Kind::Vector(3)),
        ],
    ),
    (
        "set_property",
        &[PLACE, PROPERTY, needed("value", Kind::SceneValue)],
    ),
    ("reset_property", &[PLACE, PROPERTY]),
    ("make_unique", &[PLACE, PROPERTY]),
    ("make_local", &[PLACE]),
    ("clear_inheritance", &[]),
    ("copy_animations", &[needed("from", Kind::Text), PLACE]),
    (
        "rename_animation",
        &[
            PLACE,
            needed("animation", Kind::Text),
            needed("name", Kind::Text),
        ],
    ),
    ("create_collision", &[PLACE, needed("shape", Kind::Text)]),
    (
        "remove_animation",
        &[PLACE, needed("animation", Kind::Text)],
    ),
    (
        "copy_property",
        &[needed("from", Kind::Text), PLACE, PROPERTY],
    ),
    ("set_cells", &[PLACE, needed("cells", Kind::Cells)]),
    ("create_ragdoll", &[PLACE, needed("bones", Kind::Bones)]),
    (
        "key_animation",
        &[
            PLACE,
            needed("clip", Kind::Text),
            optional("length", Kind::Decimal),
            optional("loop", Kind::Text),
            optional("keep", Kind::Flag),
            needed("tracks", Kind::Any),
        ],
    ),
    ("bake_navigation", &[PLACE, optional("outline", Kind::Any)]),
];
