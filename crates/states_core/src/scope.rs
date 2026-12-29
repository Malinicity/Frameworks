//! What the active levels hold in the game, and how a change of path asks for
//! it. The holding itself belongs to whoever owns the game's data.

use crate::tree::Tree;
use core::error::Error;
use core::fmt;

/// Why what the levels hold could not be exchanged. Nothing was written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeError {
    /// The owner is gone.
    Gone,
    /// What is held belongs to another owner.
    Foreign,
    /// A scope asks for something that cannot be taken back.
    Unsupported,
    /// The owner has no room for it.
    Full,
    /// The owner is immune to it.
    Immune,
}

impl ScopeError {
    /// Why, for a message.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Gone => "the owner of the scope is gone",
            Self::Foreign => "the scope is held for another owner",
            Self::Unsupported => "the scope asks for what cannot be taken back",
            Self::Full => "the owner has no room for the scope",
            Self::Immune => "the owner is immune to the scope",
        }
    }
}

impl fmt::Display for ScopeError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.reason())
    }
}

impl Error for ScopeError {}

/// What an instance does with the scopes of the levels it leaves and enters.
pub trait Scope<T: Tree> {
    /// A change made and not told yet.
    type Change;

    /// Give up what the levels from `keep` hold and take what `entering` asks
    /// for, as one change. Refused, it writes nothing. No callback runs here.
    fn exchange(
        &mut self,
        tree: &T,
        keep: usize,
        entering: &[T::State],
        world: &mut T::World<'_>,
    ) -> Result<Self::Change, ScopeError>;

    /// Tell a change, once the path is the new one.
    fn publish(&mut self, change: Self::Change, world: &mut T::World<'_>);
}

/// For a tree whose states hold nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unscoped;

impl<T: Tree> Scope<T> for Unscoped {
    type Change = ();

    fn exchange(
        &mut self,
        _: &T,
        _: usize,
        _: &[T::State],
        _: &mut T::World<'_>,
    ) -> Result<(), ScopeError> {
        Ok(())
    }

    fn publish(&mut self, (): (), _: &mut T::World<'_>) {}
}
