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

    pub fn step(&mut self, _scope: &[String]) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }

    pub fn step_into(&mut self, _scope: &[String]) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }

    pub fn step_out(&mut self, _scope: &[String]) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }
}
