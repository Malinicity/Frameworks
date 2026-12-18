//! Targets without a supported native debugger.

use crate::{Breakpoint, Error, Launch, ReceiverRole, Stop};
use std::sync::atomic::AtomicU64;
use std::time::Duration;

pub struct Session;

impl Session {
    pub fn launch(_launch: &Launch) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    pub fn add_breakpoint(&mut self, _at: Breakpoint) -> Result<usize, Error> {
        Err(Error::Unsupported)
    }

    pub fn add_group(&mut self, _writings: Vec<Vec<Breakpoint>>) -> Result<usize, Error> {
        Err(Error::Unsupported)
    }

    pub fn take_unresolved(&mut self) -> Vec<Breakpoint> {
        Vec::new()
    }

    pub fn step_selected(
        &mut self,
        _how: crate::Step,
        _scope: &[String],
        _only: &AtomicU64,
        _passed: &mut Vec<u64>,
    ) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }

    pub fn only_instance(
        &mut self,
        _stop: Stop,
        _limit: Duration,
        _only: &AtomicU64,
        _passed: &mut Vec<u64>,
    ) -> Result<Stop, Error> {
        Err(Error::Unsupported)
    }

    pub fn instance(&self, _role: ReceiverRole) -> Option<u64> {
        None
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
