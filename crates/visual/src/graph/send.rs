/// Who a request for a remote function is sent to.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Audience {
    Everyone,
    One,
}

impl Audience {
    pub const ALL: [Self; 2] = [Self::Everyone, Self::One];

    /// What comes before the name of the function in a title.
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Everyone => "Call remote ",
            Self::One => "Call on peer ",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Everyone => {
                "Asks the game of every player to run the function on the same node. Sent says whether the request left, not whether it was done."
            }
            Self::One => {
                "Asks the game of one player to run the function on the same node. The host is peer 1. Sent says whether the request left, not whether it was done."
            }
        }
    }
}
