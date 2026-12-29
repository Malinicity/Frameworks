//! What an analysis can find, how serious it is and what it says.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Code {
    MissingDeclaration,
    OutOfScope,
    ReadOnlyWrite,
    UnconnectedValue,
    UnconnectedResult,
    MissingEntry,
    DuplicateEntry,
    MissingReturn,
    RecursiveCall,
    UnreachableNode,
    FallThrough,
    IsolatedReturn,
    UnavailableValue,
    UnassignedLocal,
    UnassignedMember,
    EndlessLoop,
    MissingType,
    UnavailableImport,
    MissingImport,
    IncompatibleOverride,
    InaccessibleMember,
    LegacyPlaceholder,
    RecursiveMacro,
    UnconnectedTunnel,
    MissingOutputs,
    MisplacedRoot,
    MissingValue,
    SuspendingFunction,
    StaleImport,
    EffectInPure,
    MissingTarget,
    PartialRecursionCheck,
    MissingMethod,
    UnkeptInterface,
    InterfaceBody,
    /// A connection without a function, or with one that does not take what
    /// the signal carries.
    UnsuitedListener,
    UnknownNode,
    UnservedProperty,
    Reentry,
    OutsideLoop,
    UnhandledValue,
    NoInstance,
    UnsuitedRemote,
    EditorOnly,
    CountedCycle,
    /// A node uses a member its author marked as no longer to be used.
    DeprecatedUse,
    /// A control moves the focus to one that is not in its widget.
    MissingFocusTarget,
    /// A control calls a function the document does not have.
    MissingHandler,
    /// A transition leads from or to a state that was removed.
    MissingAnimationState,
    /// A transition waits for a parameter that was removed.
    MissingAnimationParameter,
    /// An animation state has no clip.
    MissingClip,
    /// A control is an instance of a widget that is not there.
    MissingWidget,
    /// A widget holds itself, directly or through the widgets it holds.
    RecursiveWidget,
    /// An import lacks members of its class, for lack of a type they use.
    WithheldMember,
    /// The template of Format Text names a text it has no input for.
    UnfilledPlaceholder,
}

impl Code {
    pub const fn severity(self) -> Severity {
        match self {
            Self::RecursiveCall
            | Self::UnreachableNode
            | Self::UnavailableImport
            | Self::UnhandledValue
            | Self::LegacyPlaceholder
            | Self::CountedCycle
            | Self::DeprecatedUse
            | Self::WithheldMember => Severity::Warning,
            _ => Severity::Error,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::MissingDeclaration => "FW0001",
            Self::OutOfScope => "FW0002",
            Self::ReadOnlyWrite => "FW0003",
            Self::UnconnectedValue => "FW0004",
            Self::UnconnectedResult => "FW0005",
            Self::MissingEntry => "FW0006",
            Self::DuplicateEntry => "FW0007",
            Self::MissingReturn => "FW0008",
            Self::RecursiveCall => "FW0009",
            Self::UnreachableNode => "FW0010",
            Self::FallThrough => "FW0011",
            Self::IsolatedReturn => "FW0012",
            Self::UnavailableValue => "FW0013",
            Self::UnassignedLocal => "FW0014",
            Self::UnassignedMember => "FW0028",
            Self::StaleImport => "FW0029",
            Self::EffectInPure => "FW0030",
            Self::MissingTarget => "FW0031",
            Self::PartialRecursionCheck => "FW0032",
            Self::MissingMethod => "FW0033",
            Self::UnkeptInterface => "FW0040",
            Self::InterfaceBody => "FW0041",
            Self::UnsuitedListener => "FW0042",
            Self::UnknownNode => "FW0034",
            Self::UnservedProperty => "FW0035",
            Self::Reentry => "FW0036",
            Self::OutsideLoop => "FW0037",
            Self::UnhandledValue => "FW0038",
            Self::NoInstance => "FW0039",
            Self::UnsuitedRemote => "FW0043",
            Self::EditorOnly => "FW0044",
            Self::CountedCycle => "FW0045",
            Self::DeprecatedUse => "FW0046",
            Self::EndlessLoop => "FW0015",
            Self::MissingType => "FW0016",
            Self::UnavailableImport => "FW0017",
            Self::MissingImport => "FW0024",
            Self::IncompatibleOverride => "FW0018",
            Self::InaccessibleMember => "FW0019",
            Self::LegacyPlaceholder => "FW0020",
            Self::RecursiveMacro => "FW0021",
            Self::UnconnectedTunnel => "FW0022",
            Self::MissingOutputs => "FW0023",
            Self::MisplacedRoot => "FW0025",
            Self::MissingValue => "FW0026",
            Self::SuspendingFunction => "FW0027",
            Self::MissingFocusTarget => "FW0047",
            Self::MissingHandler => "FW0048",
            Self::MissingAnimationState => "FW0049",
            Self::MissingAnimationParameter => "FW0050",
            Self::MissingClip => "FW0051",
            Self::MissingWidget => "FW0052",
            Self::RecursiveWidget => "FW0053",
            Self::WithheldMember => "FW0054",
            Self::UnfilledPlaceholder => "FW0056",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::MissingDeclaration => {
                "This node refers to a declaration the document does not have."
            }
            Self::OutOfScope => "This node uses a declaration that belongs to another function.",
            Self::ReadOnlyWrite => "This node writes a variable that is read only.",
            Self::UnconnectedValue => "Connect the value this node writes.",
            Self::UnconnectedResult => "Connect a value to this result of the function.",
            Self::MissingEntry => "The function has no entry node.",
            Self::DuplicateEntry => "The function has more than one entry node.",
            Self::MissingReturn => "The function declares results but has no Return node.",
            Self::RecursiveCall => "This call is part of a recursive cycle of functions.",
            Self::UnreachableNode => "Execution never reaches this node.",
            Self::FallThrough => {
                "Execution ends here without reaching a Return, but the function declares results."
            }
            Self::IsolatedReturn => "Execution never reaches this Return.",
            Self::UnavailableValue => {
                "This reads the result of a step that has not run on every path leading here."
            }
            Self::UnassignedLocal => {
                "This local variable does not start with a whole value and is not assigned on every path leading here."
            }
            Self::UnassignedMember => {
                "This member does not start with a whole value and is not assigned on every path leading here, or it is read from another object whose state is not known."
            }
            Self::StaleImport => {
                "This has changed in its document since it was taken. Update the import to use it as it is now."
            }
            Self::EffectInPure => {
                "This function is declared pure, so it cannot change anything outside its own locals."
            }
            Self::MissingTarget => {
                "This member belongs to an instance of its class, and the code here does not run as one. Connect the object it belongs to; a handler belongs in a function of the class."
            }
            Self::PartialRecursionCheck => {
                "This document depends on more open documents than the analysis follows, so calls that lead back here through the others were not checked. Recursion is not ruled out."
            }
            Self::MissingMethod => {
                "The engine class this one extends needs a function that it does not have. Override the functions its base requires."
            }
            Self::UnkeptInterface => {
                "This class says it has an interface and lacks one of its functions, or does not extend what its objects must be. Turn the interface on again to be given what is missing."
            }
            Self::UnsuitedListener => {
                "Choose the function to connect in the Inspector: it belongs to a class and takes exactly what the signal carries."
            }
            Self::InterfaceBody => {
                "An interface only states this function: what is in its graph never runs. Write it in the classes that have the interface."
            }
            Self::UnknownNode => {
                "This version does not know this node. It is kept as the document states it, and the document cannot be compiled with it."
            }
            Self::UnservedProperty => {
                "A function that reads this property for Godot is pure, takes nothing and gives one value of its type. One that writes it takes one and gives none."
            }
            Self::Reentry => {
                "This wire comes from inside this node and begins it again while it is still running. Use a loop."
            }
            Self::OutsideLoop => {
                "Only what runs inside the body of this loop can leave it or go on with its next turn."
            }
            Self::UnhandledValue => {
                "Nothing follows a value that is none of the cases. Connect Default if something should."
            }
            Self::NoInstance => {
                "This node remembers what it did, and only an instance of a class can. Move it to a function of a class."
            }
            Self::EditorOnly => {
                "This works in the Godot editor and not in a game. Mark the document as an editor tool, or move it to one that is."
            }
            Self::UnsuitedRemote => {
                "A function others can ask for belongs to a class of nodes, gives nothing back and takes plain values: no objects, files or structures. Its check is a pure function of the class that takes the same and gives true or false."
            }
            Self::EndlessLoop => "Execution that reaches this node can never leave the loop.",
            Self::MissingType => "This declaration or node uses a type that is no longer declared.",
            Self::UnavailableImport => "This is declared in another document, which is not open.",
            Self::MissingImport => "The document this is imported from no longer declares it.",
            Self::IncompatibleOverride => {
                "This function no longer has the signature of the function it overrides."
            }
            Self::InaccessibleMember => "This member is not accessible from this graph.",
            Self::LegacyPlaceholder => {
                "This placeholder is not a call. Replace it with a declared function or macro."
            }
            Self::CountedCycle => {
                "These member types can form a strong reference cycle and keep objects alive. Use a weak reference or explicitly clear a link."
            }
            Self::DeprecatedUse => {
                "This uses a member marked as deprecated. Its declaration says what to use instead."
            }
            Self::MissingValue => {
                "This has no value yet. Give it a default, or connect the value it needs."
            }
            Self::SuspendingFunction => {
                "A function runs to completion, and this step waits. Start the wait from an event of the class, such as On ready. A function that overrides nothing can also say in the Inspector that it waits."
            }
            Self::RecursiveMacro => {
                "This macro or waiting function contains a use of itself and would have no end."
            }
            Self::MissingFocusTarget => {
                "A control moves the focus to one that was removed. Choose another neighbor or none."
            }
            Self::MissingHandler => {
                "A control connects a signal to a function the document no longer has."
            }
            Self::MissingAnimationState => {
                "A transition leads from or to a state that was removed, leaves from an alias of no state, or joins two states that another already joins. Change it or remove it."
            }
            Self::MissingAnimationParameter => {
                "A transition, blend space or layer needs a parameter that is not chosen, was removed or is of the other kind."
            }
            Self::MissingClip => "An animation state or layer lacks a clip, or points to mix.",
            Self::MissingWidget => {
                "A control is an instance of a widget the document no longer has."
            }
            Self::RecursiveWidget => {
                "A widget holds itself, directly or through the widgets it holds."
            }
            Self::WithheldMember => {
                "Members of this import were left out, because this document lacks a type they use. Import that type and update the import, or update it with their types."
            }
            Self::UnfilledPlaceholder => {
                "The template names a text this node has no input for. Add inputs in the Inspector or change the template. For a brace as text, write it twice."
            }
            Self::UnconnectedTunnel => "Connect a value to this output of the macro.",
            Self::MissingOutputs => "The macro declares outputs but has no Outputs node.",
            Self::MisplacedRoot => {
                "Execution does not start here. A function starts at its Entry and a macro at its Inputs."
            }
        }
    }
}
