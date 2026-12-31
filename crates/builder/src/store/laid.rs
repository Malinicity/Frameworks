//! The crate of a project, written where its profile is built. Every project of the editor
//! shares the store, so it is used under the lock it was written under.

use super::build::{await_build_lock, checkpoint};
use super::layout::validate;
use super::{BUILD_LOCK, Profile, Store, StoreError, lock_file};
use crate::catalog;
use crate::modules::Handwritten;
use compiler::Generated;
use std::borrow::Cow;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// A crate on disk and what it was made of. No other build writes there while this is held.
pub(super) struct Laid<'a> {
    pub(super) directory: PathBuf,
    pub(super) generated: Cow<'a, Generated>,
    pub(super) handwritten: Option<Handwritten>,
    _alone: File,
}

impl Store {
    /// Write `generated` as the crate of this project holds it: with the room its settings
    /// give the world and with its handwritten modules.
    pub(super) fn lay<'a>(
        &self,
        generated: &'a Generated,
        profile: Profile,
        cancel: &AtomicBool,
    ) -> Result<Laid<'a>, StoreError> {
        let mut generated = crate::project::limited(self.project.as_deref(), generated)?;
        validate(&generated)?;
        checkpoint(cancel)?;
        let handwritten = self.handwritten(&generated, cancel)?;
        if handwritten.is_some() {
            generated = Cow::Owned(Handwritten::typed(&generated)?);
        }
        let lock = lock_file(self.root.join(BUILD_LOCK))?;
        await_build_lock(&lock, cancel)?;
        let directory = self.write(&generated, profile, handwritten.as_ref())?;
        checkpoint(cancel)?;
        Ok(Laid {
            directory,
            generated,
            handwritten,
            _alone: lock,
        })
    }

    /// The handwritten modules this build takes, with their class names
    /// admitted. The library of editor tools takes none.
    fn handwritten(
        &self,
        generated: &Generated,
        cancel: &AtomicBool,
    ) -> Result<Option<Handwritten>, StoreError> {
        let project = self.project.as_deref().filter(|_| !generated.tools);
        let Some(held) = project.map(Handwritten::gather).transpose()?.flatten() else {
            return Ok(None);
        };
        let engine = if held.declares_classes()? {
            let engine = self.engine.as_deref();
            let kept = catalog::stored(&self.root, engine, cancel).filter(|held| held.current);
            Some(match kept {
                Some(kept) => kept.catalog,
                None => catalog::refresh(&self.root, engine, cancel)?,
            })
        } else {
            None
        };
        held.admit(generated, engine.as_ref())?;
        checkpoint(cancel)?;
        Ok(Some(held))
    }
}
