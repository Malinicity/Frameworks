//! Targets without a supported native debugger.

use crate::{Breakpoint, Error, Frame, Launch, Local, ReceiverRole, Sink, Stop, Writings};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Receiver;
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

    pub fn take_points_from(&mut self, _changes: Receiver<Vec<Writings>>) {}

    pub fn follow(&mut self, _symbol: &str, _sink: Sink) {}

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

    pub fn stack(&mut self) -> Result<Vec<Frame>, Error> {
        Err(Error::Unsupported)
    }

    pub fn local_of(&self, _depth: usize, _name: &str, _size: u64) -> Local {
        Local::Unavailable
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
