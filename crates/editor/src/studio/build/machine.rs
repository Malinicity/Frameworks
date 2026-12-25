//! What a session without a window does besides building: package the game
//! and run a tool of the project, under the rules the window holds.

use super::Line;
use super::destined::project_file;
use super::project::Folder;
use super::release::{Made, Making};
use super::tools::Kit;
use crate::storage::resource_tools::settled;
use crate::studio::resource_tools::{applied_for, previewed_for};
use crate::studio::{assets, trust};
use builder::{Argument, Chosen, Generation, Proposal, Receipt, Request, ToolError};
use compiler::Generated;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const MOVED: &str = "The folder of the project cannot be read";
const CHANGED: &str = "A document of the project changed while it was building. Try again.";

/// The library of the tools of a project, as it was just built.
pub(crate) struct Tooled {
    generation: Generation,
    generated: Arc<Generated>,
}

impl Making {
    /// Refuse a folder without exactly one project file that reads, as the
    /// Export of the editor does.
    pub(crate) fn claimed(&self) -> Result<(), String> {
        project_file(&self.project)
    }

    /// Settle a change of the files that was cut off, or say why it cannot be.
    pub(crate) fn ready(&self) -> Result<(), String> {
        settled(&self.state, &self.project)
    }

    /// What the Export of the editor does once it was admitted: the grant and
    /// the project are asked again before anything of the project is touched.
    pub(crate) fn package(
        &self,
        order: (&str, &Path, bool),
        still: &dyn Fn() -> Result<(), String>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(Made, Receipt), String> {
        trust::check(self.warrant.as_ref())?;
        self.claimed()?;
        self.ready()?;
        self.export(order, still, cancel)
    }

    /// Build the library of the tools of the project, publishing nothing, and
    /// what the build said. `None` when it made none.
    pub(crate) fn tooled(
        &self,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(Vec<Line>, Option<Tooled>), String> {
        trust::check(self.warrant.as_ref())?;
        let folder = Folder::of(&self.project).ok_or(MOVED)?;
        // A grant is of a place: the name may lead elsewhere by now.
        let admitted = self.warrant.as_ref();
        if admitted.is_some_and(|warrant| !warrant.is_for(folder.path())) {
            return Err(String::from(trust::SAFE_MODE));
        }
        let finished = self.built(&folder, cancel)?;
        let tooled = match finished.tools {
            Kit::Built(generation, generated) => Some(Tooled {
                generation: *generation,
                generated,
            }),
            Kit::Unknown | Kit::None => None,
        };
        if tooled.is_some() && !folder.unchanged(&[], &finished.closed, cancel)? {
            return Err(String::from(CHANGED));
        }
        Ok((finished.lines, tooled))
    }

    /// The nodes at `paths` of `scene`, as the dialog of the editor picks them:
    /// each has to be there once and be of a class that is known.
    pub(crate) fn tool_nodes(&self, scene: &str, paths: &[String]) -> Result<Vec<Chosen>, String> {
        let found = assets::read(&self.project, None)?;
        let asset = found.assets.iter().find(|held| held.path == scene);
        let asset = asset.ok_or_else(|| [scene, " is not a scene of the project"].concat())?;
        paths
            .iter()
            .map(|path| {
                let mut same = asset.nodes.iter().filter(|held| held.path == *path);
                let only = same.next().filter(|_| same.next().is_none());
                let held = only.and_then(|node| node.held.as_ref());
                let held = held.ok_or_else(|| {
                    [scene, " has no one node of a known class at ", path].concat()
                })?;
                Ok(Chosen {
                    node: path.clone(),
                    class: held.class.clone(),
                })
            })
            .collect()
    }

    /// What the tool would change, from a copy: the project is not written to.
    /// The scene it looks at is named as `res://…`, with the nodes chosen.
    pub(crate) fn preview_tool(
        &self,
        tooled: &Tooled,
        (class, function): (&str, &str),
        arguments: &[Argument],
        scene: Option<(&str, &[Chosen])>,
        cancel: &AtomicBool,
    ) -> Result<Proposal, ToolError> {
        let request = Request {
            root: &self.state,
            engine: Some(&self.engine),
            project: &self.project,
            generation: &tooled.generation,
            loads: &tooled.generated.loads,
            cores: !tooled.generated.cores.is_empty(),
            class,
            function,
            arguments,
            scene,
        };
        previewed_for(self.warrant.as_ref(), &request, cancel)
    }

    /// Write exactly what `proposal` says, as Apply of the dialog does: whether
    /// the files were written, and whether the engine imported them again.
    pub(crate) fn apply_tool(
        &self,
        proposal: &Proposal,
        cancel: &AtomicBool,
    ) -> (Result<(), String>, Result<(), String>) {
        if cancel.load(Ordering::Acquire) {
            return (Err(String::from("Canceled")), Ok(()));
        }
        let places = (&*self.state, &*self.project, &*self.engine);
        applied_for(self.warrant.as_ref(), places, proposal, cancel)
    }
}
