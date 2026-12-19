//! The nodes that join a signal of an object to a function of another one.

use super::SymbolId;

/// What is done with the connection.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Tie {
    /// Make it. A deferred one runs the function when the engine is idle, and
    /// one that is made once ends after the first emission.
    Connect {
        deferred: bool,
        once: bool,
    },
    Disconnect,
    /// Say whether it is made.
    Asks,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Listen {
    pub tie: Tie,
    pub signal: SymbolId,
    /// The function that runs when the signal is emitted, once it is chosen.
    pub method: Option<SymbolId>,
}

impl Listen {
    /// The three things to do with connections of `signal`.
    pub fn of(signal: SymbolId) -> [Self; 3] {
        let connect = Tie::Connect {
            deferred: false,
            once: false,
        };
        let on = |tie| Self {
            tie,
            signal,
            method: None,
        };
        [on(connect), on(Tie::Disconnect), on(Tie::Asks)]
    }

    /// Whether it takes a place in execution.
    pub const fn runs(self) -> bool {
        !matches!(self.tie, Tie::Asks)
    }

    pub fn renamed(self, rename: impl Fn(SymbolId) -> SymbolId) -> Self {
        Self {
            tie: self.tie,
            signal: rename(self.signal),
            method: self.method.map(rename),
        }
    }

    pub const fn description(self) -> &'static str {
        match self.tie {
            Tie::Connect { .. } => {
                "From now on, the function of Receiver runs each time Source emits the signal. Connecting what is connected already is reported and changes nothing."
            }
            Tie::Disconnect => {
                "The function no longer runs when Source emits the signal. A connection that does not exist is reported."
            }
            Tie::Asks => "Whether the function of Receiver runs when Source emits the signal.",
        }
    }
}
