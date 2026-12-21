use crate::tags::{TagId, TagTable};

/// How one handler wants to be played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CueFlags {
    pub unique_per_instigator: bool,
    pub unique_per_source_object: bool,
    pub allow_multiple_on_active: bool,
    /// Instances the host makes ahead of time.
    pub preallocate: u32,
}

impl Default for CueFlags {
    fn default() -> Self {
        Self {
            unique_per_instigator: false,
            unique_per_source_object: false,
            allow_multiple_on_active: true,
            preallocate: 0,
        }
    }
}

/// The tags that have a handler, and those that stop the search upwards.
#[derive(Debug, Default)]
pub struct CueCatalog {
    handled: Vec<(TagId, CueFlags)>,
    stopped: Vec<TagId>,
}

impl CueCatalog {
    pub fn handle(&mut self, tag: TagId, flags: CueFlags) {
        match self.handled.iter_mut().find(|entry| entry.0 == tag) {
            Some(entry) => entry.1 = flags,
            None => self.handled.push((tag, flags)),
        }
    }

    /// Forget the handler of `tag`.
    pub fn unhandle(&mut self, tag: TagId) -> bool {
        let before = self.handled.len();
        self.handled.retain(|entry| entry.0 != tag);
        self.handled.len() != before
    }

    /// A cue under `tag` that has no handler of its own plays nothing.
    pub fn stop(&mut self, tag: TagId) {
        if !self.stopped.contains(&tag) {
            self.stopped.push(tag);
        }
    }

    pub fn flags(&self, tag: TagId) -> Option<CueFlags> {
        self.handled
            .iter()
            .find(|entry| entry.0 == tag)
            .map(|entry| entry.1)
    }

    /// The tag whose handler plays `requested`: itself or its nearest
    /// handled ancestor.
    pub fn resolve(&self, table: &TagTable, requested: TagId) -> Option<TagId> {
        for candidate in table.family(requested) {
            if self.flags(candidate).is_some() {
                return Some(candidate);
            }
            if self.stopped.contains(&candidate) {
                break;
            }
        }
        None
    }
}
