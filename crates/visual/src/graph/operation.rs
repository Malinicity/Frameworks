//! The operations a collection or a text admits.

use super::{Builtin, DataType, Element};

/// An operation on a collection or a text. Each one is pure: it reads its
/// inputs and produces a new value.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Operation {
    Length,
    Get,
    Replace,
    Insert,
    Append,
    Remove,
    Contains,
    Union,
    Intersection,
    Difference,
    /// The items of a set, in order, as a list.
    Items,
    /// The keys of a map, in order, as a list.
    Keys,
    /// What a map stores, in the order of its keys, as a list.
    Values,
    First,
    Last,
    /// Where something is for the first time.
    Find,
    Reverse,
    /// A part, from one place up to another without it.
    Slice,
    Concatenate,
    /// From the least to the greatest; equals keep their order.
    Sort,
    /// Another order, which the seed decides.
    Shuffle,
    /// A list of texts as one, with another between them.
    Join,
    Split,
    /// A text with every occurrence of another replaced.
    Substitute,
    Upper,
    Lower,
    Trim,
    PadStart,
    PadEnd,
    StartsWith,
    EndsWith,
    /// A template with `{0}`, `{1}` and so on replaced by the items of a list.
    Fill,
    ToInteger,
    ToFloat,
    ToName,
    ToPath,
    /// The text the engine writes a value as.
    Show,
}

use Operation::{
    Append, Concatenate, Contains, Difference, EndsWith, Fill, Find, First, Get, Insert,
    Intersection, Items, Join, Keys, Last, Length, Lower, PadEnd, PadStart, Remove, Replace,
    Reverse, Show, Shuffle, Slice, Sort, Split, StartsWith, Substitute, ToFloat, ToInteger, ToName,
    ToPath, Trim, Union, Upper, Values,
};

impl Operation {
    pub const ALL: [Self; 37] = [
        Length,
        Get,
        Replace,
        Insert,
        Append,
        Remove,
        Contains,
        Union,
        Intersection,
        Difference,
        Items,
        Keys,
        Values,
        First,
        Last,
        Find,
        Reverse,
        Slice,
        Concatenate,
        Sort,
        Shuffle,
        Join,
        Split,
        Substitute,
        Upper,
        Lower,
        Trim,
        PadStart,
        PadEnd,
        StartsWith,
        EndsWith,
        Fill,
        ToInteger,
        ToFloat,
        ToName,
        ToPath,
        Show,
    ];

    /// Whether the operation exists for values of `ty`.
    pub const fn admits(self, ty: DataType) -> bool {
        match ty {
            DataType::List(of) => match self {
                Length | Get | Replace | Append | Remove | Contains | First | Last | Find
                | Reverse | Slice | Concatenate | Shuffle => true,
                Sort => matches!(of, Element::Integer | Element::Float | Element::Text),
                Join => matches!(of, Element::Text),
                _ => false,
            },
            DataType::Set(_) => matches!(
                self,
                Length | Insert | Remove | Contains | Union | Intersection | Difference | Items
            ),
            DataType::Map(..) => matches!(
                self,
                Length | Get | Insert | Remove | Contains | Keys | Values
            ),
            DataType::Text => matches!(
                self,
                Length
                    | Contains
                    | Find
                    | Reverse
                    | Slice
                    | Concatenate
                    | Split
                    | Substitute
                    | Upper
                    | Lower
                    | Trim
                    | PadStart
                    | PadEnd
                    | StartsWith
                    | EndsWith
                    | Fill
                    | ToInteger
                    | ToFloat
                    | ToName
                    | ToPath
            ),
            DataType::Integer | DataType::Float | DataType::Boolean => matches!(self, Show),
            DataType::Builtin(of) => {
                matches!(self, Show) && !matches!(of, Builtin::Rid | Builtin::Callable)
            }
            _ => false,
        }
    }

    /// Whether the first documents with collections had it.
    pub const fn is_former(self) -> bool {
        matches!(
            self,
            Length
                | Get
                | Replace
                | Insert
                | Append
                | Remove
                | Contains
                | Union
                | Intersection
                | Difference
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Length => "Length",
            Get => "Get",
            Replace => "Set at",
            Insert => "Insert",
            Append => "Append",
            Remove => "Remove",
            Contains => "Contains",
            Union => "Union",
            Intersection => "Intersection",
            Difference => "Difference",
            Items => "Items",
            Keys => "Keys",
            Values => "Values",
            First => "First",
            Last => "Last",
            Find => "Find",
            Reverse => "Reverse",
            Slice => "Slice",
            Concatenate => "Concatenate",
            Sort => "Sort",
            Shuffle => "Shuffle",
            Join => "Join",
            Split => "Split",
            Substitute => "Replace",
            Upper => "Upper case",
            Lower => "Lower case",
            Trim => "Trim",
            PadStart => "Pad start",
            PadEnd => "Pad end",
            StartsWith => "Starts with",
            EndsWith => "Ends with",
            Fill => "Fill template",
            ToInteger => "To Integer",
            ToFloat => "To Float",
            ToName => "To StringName",
            ToPath => "To NodePath",
            Show => "To Text",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Find => "The first place where it is, counted from zero, and whether it is there.",
            Slice => {
                "The part from First up to Last, without Last. A place outside is taken as the nearest end."
            }
            Sort => "From the least to the greatest. Equal items keep their order.",
            Shuffle => {
                "The same items in an order that the seed decides. Take the seed from a generator of random numbers."
            }
            First | Last => "The item, and whether there is one.",
            Split => "The parts between the separators. An empty separator gives each character.",
            Substitute => "The text with every occurrence of From replaced.",
            PadStart | PadEnd => "The text made as long as Length, in characters, with Fill.",
            Fill => {
                "The template with {0}, {1} and so on replaced by the items of the list. One without an item stays as it is."
            }
            ToInteger | ToFloat => {
                "The number the whole text states, spaces aside, and whether it states one that fits."
            }
            ToName | ToPath | Show => "The same value as the other type.",
            _ => "Produces a result from a value without changing it.",
        }
    }
}
