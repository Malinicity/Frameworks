//! The attributes a magnitude reads, on whom, and when.

use crate::attributes::{AttributeRef, Attributes};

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

/// The captures of one spec and the snapshots already taken.
#[derive(Clone, Debug, Default)]
pub struct CaptureLedger {
    entries: Vec<(CaptureDefinition, Option<f64>)>,
}

impl CaptureLedger {
    pub fn register(&mut self, definition: CaptureDefinition) {
        if !self.entries.iter().any(|entry| entry.0 == definition) {
            self.entries.push((definition, None));
        }
    }

    /// The snapshots, in the order their captures were registered.
    pub(crate) fn taken(&self) -> impl Iterator<Item = Option<f64>> + '_ {
        self.entries.iter().map(|entry| entry.1)
    }

    /// Give back snapshots taken before. False, with nothing changed, when their number is not
    /// that of the registered captures.
    pub(crate) fn put_back(&mut self, taken: &[Option<f64>]) -> bool {
        if taken.len() != self.entries.len() {
            return false;
        }
        for (entry, value) in self.entries.iter_mut().zip(taken) {
            entry.1 = *value;
        }
        true
    }

    /// Freeze the snapshots of one actor not frozen yet. False when one of
    /// them could not be read.
    pub fn snapshot(&mut self, actor: CaptureActor, reader: Option<&Attributes>) -> bool {
        let mut complete = true;
        for (definition, taken) in &mut self.entries {
            if definition.actor != actor
                || definition.policy != CapturePolicy::Snapshot
                || taken.is_some()
            {
                continue;
            }
            *taken = definition.read(reader).ok();
            complete &= taken.is_some();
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
            .entries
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
