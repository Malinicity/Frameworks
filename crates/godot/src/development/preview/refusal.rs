//! Why the preview shows nothing of a class: a kind the builder reads and a line for people.

pub(super) enum Refusal {
    Arguments,
    NoInstances(String),
    NoConstruction(String),
    Removed,
    Faulted,
    /// What of a node, a resource or a material has a script.
    Scripted(String),
    TooDeep(String),
    Unsupported {
        kind: String,
        node: String,
    },
    Unmade(String),
    NotAControl(String),
}

impl Refusal {
    /// The word of its kind, as the builder reads it.
    pub(super) fn word(&self) -> &'static str {
        match self {
            Self::Arguments => "arguments",
            Self::NoInstances(_) => "no_instances",
            Self::NoConstruction(_) => "no_construction",
            Self::Removed => "removed",
            Self::Faulted => "faulted",
            Self::Scripted(_) => "scripted",
            Self::TooDeep(_) => "too_deep",
            Self::Unsupported { .. } => "unsupported",
            Self::Unmade(_) => "unmade",
            Self::NotAControl(_) => "not_a_control",
        }
    }

    pub(super) fn message(&self) -> String {
        match self {
            Self::Arguments => {
                String::from("Preview needs exactly one class, and a view size to lay it out")
            }
            Self::NoInstances(class) => [class, " has no instances to preview"].concat(),
            Self::NoConstruction(class) => [class, " has no Construction"].concat(),
            Self::Removed => String::from("Construction removed its instance"),
            Self::Faulted => String::from("Construction did not finish: it faulted"),
            Self::Scripted(what) => ["Preview cannot display a scripted ", what].concat(),
            Self::TooDeep(node) => {
                ["Preview cannot display excessively nested node ", node].concat()
            }
            Self::Unsupported { kind, node } => {
                ["Preview cannot safely display ", kind, " (", node, ")"].concat()
            }
            Self::Unmade(kind) => ["Preview cannot make ", kind].concat(),
            Self::NotAControl(class) => [class, " is not a control: it has no layout"].concat(),
        }
    }
}
