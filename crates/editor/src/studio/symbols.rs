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
            Self::Graphs => "Graphs (3)",
            Self::Functions => "Functions (6)",
            Self::Variables => "Variables (4)",
            Self::Signals => "Signals (2)",
            Self::Types => "Types (2)",
            Self::Modules => "Rust Modules (3)",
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

    pub const fn symbols(self) -> &'static [&'static str] {
        match self {
            Self::Graphs => &[],
            Self::Functions => &[
                "ApplyDamage(amount: f32)",
                "IsAlive() → bool",
                "Heal(amount: f32)",
                "GetHealth() → f32",
                "SetHealth(value: f32)",
                "Reset()",
            ],
            Self::Variables => &[
                "Health : f32",
                "MaxHealth : f32",
                "IsDead : bool",
                "DamageMultiplier : f32",
            ],
            Self::Signals => &["HealthChanged(new_value: f32)", "Died()"],
            Self::Types => &["DamageInfo", "HealthConfig"],
            Self::Modules => &["combat.rs", "health.rs", "player.rs"],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Symbol {
    pub group: Group,
    pub index: usize,
}

impl Symbol {
    pub fn label(self) -> Option<&'static str> {
        self.group.symbols().get(self.index).copied()
    }
}
