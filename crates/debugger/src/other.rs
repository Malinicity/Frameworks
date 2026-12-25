//! Targets without a supported native debugger.

use crate::{
    Breakpoint, Error, Frame, Launch, Local, Operations, Process, ReceiverRole, Sink, Stop,
    Writings,
};
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Receiver;
use std::time::Duration;

pub fn free_bytes(_folder: &Path) -> io::Result<u64> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn processes() -> io::Result<Vec<Process>> {
    Err(io::ErrorKind::Unsupported.into())
}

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

    pub fn report_to(&mut self, _report: Box<dyn FnOnce(Error) + Send>) {}

    pub fn take_points_from(&mut self, _changes: Receiver<Vec<Writings>>) {}

    pub fn follow(&mut self, _symbol: &str, _sink: Sink) {}

    pub fn follow_values(&mut self, _table: &str, _arrivals: &str) {}

    pub fn shown(&mut self) -> Option<crate::Shown> {
        None
    }

    pub fn judge_with(&mut self, _judge: crate::Judge) {}

    pub fn step_by(&mut self, _operations: Operations) {}

    pub fn link_waits(&mut self, _table: &str, _links: Vec<crate::Continuation>) {}

    pub fn follow_waits(&mut self, _symbol: &str, _sink: crate::WaitSink) {}

    pub fn follow_profile(&mut self, _symbol: &str, _sink: crate::ProfileSink) {}

    pub fn follow_inspection(
        &mut self,
        _symbol: &str,
        _asked: std::sync::Arc<crate::Inspecting>,
        _sink: crate::InspectionSink,
    ) {
    }

    pub fn last_look_at(&mut self, _symbol: &str) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    pub fn use_depth(&self) -> Option<usize> {
        None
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
