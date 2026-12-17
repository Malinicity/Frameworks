#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Group {
    Graphs,
    Functions,
    Variables,
    Signals,
    Types,
    Modules,
}

impl Group {
    pub const ALL: [Self; 6] = [
        Self::Graphs,
        Self::Functions,
        Self::Variables,
        Self::Signals,
        Self::Types,
        Self::Modules,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Graphs => "Graphs",
            Self::Functions => "Functions",
            Self::Variables => "Variables",
            Self::Signals => "Signals",
            Self::Types => "Types",
            Self::Modules => "Rust Modules",
        }
    }

    pub const fn bit(self) -> u8 {
        match self {
            Self::Graphs => 1,
            Self::Functions => 2,
            Self::Variables => 4,
            Self::Signals => 8,
            Self::Types => 16,
            Self::Modules => 32,
        }
    }
}
