//! Targets without a supported native debugger.

use crate::{Breakpoint, Error, Launch, Stop};
use std::time::Duration;

pub struct Session;

impl Session {
    pub fn launch(_launch: &Launch) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    pub fn add_breakpoint(&mut self, _at: Breakpoint) -> Result<usize, Error> {
        Err(Error::Unsupported)
    }

    pub fn run(&mut self, _limit: Duration) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }

    pub fn step(&mut self) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }
}
