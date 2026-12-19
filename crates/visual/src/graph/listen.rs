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
    /// Undo every one the signal of the source has to a function.
    DisconnectAll,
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
    /// The four things to do with connections of `signal`.
    pub fn of(signal: SymbolId) -> [Self; 4] {
        let connect = Tie::Connect {
            deferred: false,
            once: false,
        };
        let on = |tie| Self {
            tie,
            signal,
            method: None,
        };
        let parts = [on(Tie::Disconnect), on(Tie::DisconnectAll)];
        [on(connect), parts[0], parts[1], on(Tie::Asks)]
    }

    /// Whether it is about the connection to one function.
    pub const fn takes_method(self) -> bool {
        !matches!(self.tie, Tie::DisconnectAll)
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
            Tie::DisconnectAll => {
                "No function runs any longer when Source emits the signal. A wait for it goes on waiting."
            }
            Tie::Asks => "Whether the function of Receiver runs when Source emits the signal.",
        }
    }
}
