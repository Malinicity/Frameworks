//! The attributes a magnitude reads, on whom, and when.

use crate::attributes::{AttributeRef, Attributes};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaptureActor {
    #[default]
    Source,
    Target,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaptureValue {
    Base,
    #[default]
    Current,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CapturePolicy {
    /// Read once, when the spec is made.
    #[default]
    Snapshot,
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CaptureDefinition {
    pub actor: CaptureActor,
    pub attribute: AttributeRef,
    pub value: CaptureValue,
    pub policy: CapturePolicy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureError {
    SourceMissing,
    TargetMissing,
    NotFound,
    NonFinite,
}

impl CaptureDefinition {
    fn read(&self, reader: Option<&Attributes>) -> Result<f64, CaptureError> {
        let held = reader.ok_or(match self.actor {
            CaptureActor::Source => CaptureError::SourceMissing,
            CaptureActor::Target => CaptureError::TargetMissing,
        })?;
        let reading = held.read(self.attribute).ok_or(CaptureError::NotFound)?;
        let value = match self.value {
            CaptureValue::Base => reading.base,
            CaptureValue::Current => reading.current,
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(CaptureError::NonFinite)
        }
    }
}

/// A capture and the snapshot taken of it, once one was.
pub(crate) type CaptureEntry = (CaptureDefinition, Option<f64>);

fn due(entry: &CaptureEntry, actor: CaptureActor) -> bool {
    entry.0.actor == actor && entry.0.policy == CapturePolicy::Snapshot && entry.1.is_none()
}

/// The captures of one spec and the snapshots already taken.
#[derive(Debug, Default)]
pub struct CaptureLedger {
    /// Shared with the world that lent it, which writes it again once no spec reads it; a spec
    /// that writes a list another reads takes a copy of its own.
    entries: Option<Rc<Vec<CaptureEntry>>>,
}

impl Clone for CaptureLedger {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
        }
    }

    /// Copied into the list this one writes in, when nobody else reads it.
    fn clone_from(&mut self, source: &Self) {
        match (self.entries.as_mut().and_then(Rc::get_mut), &source.entries) {
            (Some(own), Some(held)) => own.clone_from(held),
            (Some(own), None) => own.clear(),
            (None, _) => self.entries.clone_from(&source.entries),
        }
    }
}

impl CaptureLedger {
    fn read(&self) -> &[CaptureEntry] {
        match &self.entries {
            Some(entries) => entries,
            None => &[],
        }
    }

    fn write(&mut self) -> &mut Vec<CaptureEntry> {
        Rc::make_mut(self.entries.get_or_insert_with(Default::default))
    }

    /// Whether it has a list that nobody else reads.
    pub(crate) fn is_writable(&mut self) -> bool {
        self.entries.as_mut().and_then(Rc::get_mut).is_some()
    }

    /// Go on in `list`, which nobody else reads, with what is held.
    pub(crate) fn write_in(&mut self, mut list: Rc<Vec<CaptureEntry>>) {
        let written = Rc::make_mut(&mut list);
        written.clear();
        written.extend_from_slice(self.read());
        self.entries = Some(list);
    }

    pub(crate) fn holds(&self, definition: CaptureDefinition) -> bool {
        self.read().iter().any(|entry| entry.0 == definition)
    }

    /// Whether a snapshot of `actor` is still to be taken.
    pub(crate) fn is_due(&self, actor: CaptureActor) -> bool {
        self.read().iter().any(|entry| due(entry, actor))
    }

    pub(crate) fn list(&self) -> Option<&Rc<Vec<CaptureEntry>>> {
        self.entries.as_ref()
    }

    pub fn register(&mut self, definition: CaptureDefinition) {
        if !self.holds(definition) {
            self.write().push((definition, None));
        }
    }

    /// The snapshots, in the order their captures were registered.
    pub(crate) fn taken(&self) -> impl Iterator<Item = Option<f64>> + '_ {
        self.read().iter().map(|entry| entry.1)
    }

    /// Give back snapshots taken before. False, with nothing changed, when their number is not
    /// that of the registered captures.
    pub(crate) fn put_back(&mut self, taken: &[Option<f64>]) -> bool {
        if taken.len() != self.read().len() {
            return false;
        }
        if !taken.is_empty() {
            for (entry, value) in self.write().iter_mut().zip(taken) {
                entry.1 = *value;
            }
        }
        true
    }

    /// Freeze the snapshots of one actor not frozen yet. False when one of
    /// them could not be read.
    pub fn snapshot(&mut self, actor: CaptureActor, reader: Option<&Attributes>) -> bool {
        if !self.is_due(actor) {
            return true;
        }
        let mut complete = true;
        for entry in self.write() {
            if !due(entry, actor) {
                continue;
            }
            entry.1 = entry.0.read(reader).ok();
            complete &= entry.1.is_some();
        }
        complete
    }

    /// The frozen value, or a reading made now.
    pub fn resolve(
        &self,
        definition: &CaptureDefinition,
        source: Option<&Attributes>,
        target: Option<&Attributes>,
    ) -> Result<f64, CaptureError> {
        let frozen = self
            .read()
            .iter()
            .find(|entry| entry.0 == *definition)
            .and_then(|entry| entry.1)
            .filter(|_| definition.policy == CapturePolicy::Snapshot);
        if let Some(value) = frozen {
            return Ok(value);
        }
        definition.read(match definition.actor {
            CaptureActor::Source => source,
            CaptureActor::Target => target,
        })
    }
}
