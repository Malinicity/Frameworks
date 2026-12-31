//! Composing a scene in a session without a window. The engine, the write and the history of
//! what was applied are those of the Scene panel; only the history is that of the session.

use super::apply::{Direction, batch_of, publish};
use super::{Change, History};
use crate::storage::resource_tools::{Batch, changed};
use crate::studio::Making;
use crate::studio::trust::{self, SAFE_MODE};
use builder::{
    ComposeError, Composition, Inspection, Proposal, Route, SceneEdit, Waypoint, compose, inspect,
    route,
};
use std::sync::atomic::AtomicBool;

/// What applied edits of a scene are called in a history.
pub(super) const SCENE_CHANGES: &str = "Scene changes";

/// What taking a change back, or making it again, came to.
pub(crate) enum Replayed {
    /// The history holds no change on that side.
    Nothing,
    /// This file no longer holds what the history left in it.
    Changed(String),
    Failed(String),
    /// The files that hold other bytes now.
    Done(Vec<String>),
}

impl History {
    /// The change on that side of the history, what running it writes, and how it was reached.
    pub(super) fn step(&self, forward: bool) -> Option<(Change, Batch, Direction)> {
        if forward {
            let change = self.done.get(self.at).filter(|_| self.can_redo())?.clone();
            let run = change.batch.clone();
            Some((change, run, Direction::Redo))
        } else {
            let at = self.at.checked_sub(1).filter(|_| self.can_undo())?;
            let change = self.done.get(at)?.clone();
            let run = change.batch.inverse();
            Some((change, run, Direction::Undo))
        }
    }

    /// Keep what was written: a new change drops those that were taken back.
    pub(super) fn record(&mut self, change: Change, direction: Direction) {
        match direction {
            Direction::Forward => {
                self.done.truncate(self.at);
                self.done.push(change);
                self.at = self.done.len();
            }
            Direction::Undo => self.at = self.at.saturating_sub(1),
            Direction::Redo => self.at = (self.at + 1).min(self.done.len()),
        }
    }
}

impl Making {
    /// Refuse once the grant of the project no longer holds.
    fn granted(&self) -> Result<(), String> {
        trust::check(self.warrant.as_ref())?;
        // A grant is of a place: the name may lead elsewhere by now.
        let admitted = self.warrant.as_ref();
        if admitted.is_some_and(|warrant| !warrant.is_for(&self.project)) {
            return Err(String::from(SAFE_MODE));
        }
        Ok(())
    }

    /// Take back the last change of a session without a window, or make again the one taken
    /// back, as Undo of the panel does. Its changes are of scenes, which move no file, so
    /// nothing is imported.
    pub(crate) fn replay_scene(&self, history: &mut History, forward: bool) -> Replayed {
        let Some((change, run, direction)) = history.step(forward) else {
            return Replayed::Nothing;
        };
        match changed(&self.project, &run) {
            Ok(None) => {}
            Ok(Some(path)) => return Replayed::Changed(String::from(path)),
            Err(why) => return Replayed::Failed(why),
        }
        if let Err(why) = self.granted() {
            return Replayed::Failed(why);
        }
        let places = (&*self.state, &*self.project, &*self.engine);
        let never = AtomicBool::new(false);
        match publish(self.warrant.as_ref(), places, &run, &never, || Ok(())).0 {
            Ok(()) => {
                history.record(change, direction);
                Replayed::Done(run.files.into_iter().map(|file| file.path).collect())
            }
            Err(why) => Replayed::Failed(why),
        }
    }

    /// Ask the engine about a copy of `scene`, while the grant holds.
    fn asking<T>(
        &self,
        (scene, edits): (&str, &[SceneEdit]),
        ask: impl FnOnce(&Composition<'_>) -> Result<T, ComposeError>,
    ) -> Result<T, ComposeError> {
        self.granted().map_err(ComposeError::Failed)?;
        ask(&Composition {
            root: &self.state,
            engine: Some(&self.engine),
            project: &self.project,
            scene,
            edits,
        })
    }

    /// What the properties of the node at `node` of `scene` hold.
    pub(crate) fn inspect_scene(
        &self,
        scene: &str,
        node: &str,
        cancel: &AtomicBool,
    ) -> Result<Inspection, ComposeError> {
        self.asking((scene, &[]), |request| inspect(request, node, cancel))
    }

    /// The way across the navigation meshes of `scene`, as the game would find it.
    pub(crate) fn scene_route(
        &self,
        scene: &str,
        (from, to): (&Waypoint, &Waypoint),
        cancel: &AtomicBool,
    ) -> Result<Route, ComposeError> {
        self.asking((scene, &[]), |request| route(request, from, to, cancel))
    }

    /// What `edits` would change of `scene`, from a copy: the project is not written to.
    pub(crate) fn preview_scene(
        &self,
        scene: &str,
        edits: &[SceneEdit],
        cancel: &AtomicBool,
    ) -> Result<Proposal, ComposeError> {
        self.asking((scene, edits), |request| compose(request, cancel))
    }

    /// Write exactly what `proposal` says, as Apply of the panel does, into `history`.
    pub(crate) fn apply_scene(
        &self,
        history: &mut History,
        proposal: &Proposal,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        let batch = batch_of(proposal);
        let still = || proposal.unchanged(&self.project);
        let places = (&*self.state, &*self.project, &*self.engine);
        publish(self.warrant.as_ref(), places, &batch, cancel, still).0?;
        let name = String::from(SCENE_CHANGES);
        let change = Change {
            name,
            batch,
            made: None,
        };
        history.record(change, Direction::Forward);
        Ok(())
    }
}
