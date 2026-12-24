//! One run of the engine over a preview project: the last build, the settings of the user's
//! project that change the look and place of controls, and the files the class is shown with.

use super::{Shown, UNBUILT, fonts};
use crate::studio::Studio;
use crate::studio::run::project::{self, Game, Scratch};
use crate::studio::trust::{SAFE_MODE, Warrant};
use builder::{PreviewFile, ViewSize};
use compiler::Generated;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// One run of the engine, with all it needs.
pub(in crate::studio) struct Job {
    pub(in crate::studio) token: u64,
    engine: PathBuf,
    dir: PathBuf,
    generation: builder::Generation,
    generated: Arc<Generated>,
    class: String,
    /// The user's project and the files of it the class shows.
    project: Option<PathBuf>,
    files: Vec<PreviewFile>,
    view: ViewSize,
    cancel: Arc<AtomicBool>,
    warrant: Option<Warrant>,
}

impl Job {
    #[cfg(test)]
    pub(super) fn folder(&self) -> &Path {
        &self.dir
    }

    pub(in crate::studio) fn run(self) -> Result<Shown, String> {
        if let Some(warrant) = &self.warrant {
            warrant.check()?;
        }
        // One replaced before its thread started installs nothing.
        if self.cancel.load(Ordering::Acquire) {
            return Err(builder::LayoutError::Cancelled.to_string());
        }
        // Removed when this returns, after the library in it is let go of.
        let _scratch = Scratch::new(self.dir.clone());
        let game = Game::Preview(self.dir.clone());
        let _installed = project::prepare(&game, &self.generation, &self.generated.contract)
            .map_err(|error| error.to_string())?;
        let from: Option<&Path> = self.project.as_deref();
        let mut files = self.files;
        let named = builder::preview_settings(from, &self.dir, &self.cancel)
            .map_err(|error| error.to_string())?;
        files.extend(named);
        let withheld = builder::preview_assets(&self.engine, from, &self.dir, &files, &self.cancel)
            .map_err(|error| error.to_string())?;
        let laid = builder::preview_layout(
            &self.engine,
            &self.dir,
            &self.class,
            self.view,
            &self.cancel,
        )
        .map_err(|error| error.to_string())?;
        Ok(Shown {
            screen: laid.screen,
            controls: laid.controls,
            fonts: laid.fonts.iter().map(fonts::load).collect(),
            withheld: withheld.iter().map(ToString::to_string).collect(),
        })
    }
}

impl Studio {
    /// The files of the project the class may show: the textures and themes of the widgets of
    /// the document, and those the build names.
    pub(in crate::studio) fn preview_files(&self, generated: &Generated) -> Vec<PreviewFile> {
        let document = self.workspace.document();
        let symbols = document.map(|held| held.authoring().symbols());
        let contents = symbols.into_iter().flat_map(|held| held.contents.iter());
        let widgets = contents.filter_map(|held| held.widget());
        let nodes = widgets.flat_map(|widget| widget.nodes.iter());
        let held = nodes.flat_map(|node| {
            let texture = node.texture.as_ref().map(|held| (&held.uid, &held.path));
            let theme = node.theme.as_ref().map(|held| (&held.uid, &held.path));
            texture.into_iter().chain(theme)
        });
        let held = held.map(|(uid, path)| PreviewFile {
            uid: uid.to_string(),
            path: path.to_string(),
        });
        let named = generated.loads.iter().map(|path| PreviewFile {
            uid: String::new(),
            path: path.clone(),
        });
        held.chain(named).collect()
    }

    /// Take a run for the widget of the panel; `None` when there is none to take.
    pub(in crate::studio) fn admit_layout(&mut self) -> Option<Job> {
        let ground = match self.stranger() {
            Some(_) => Err(SAFE_MODE),
            None => self.layout_ground(),
        };
        let held = ground.and_then(|(product, class)| {
            let store = self.build.store.as_deref();
            let state = store.and_then(Path::parent).ok_or(UNBUILT)?;
            Ok((
                state.to_path_buf(),
                product.settings.engine.clone(),
                product.generation.clone(),
                Arc::clone(&product.generated),
                String::from(class),
                product.source.clone(),
            ))
        });
        let (state, engine, generation, generated, class, source) = match held {
            Ok(held) => held,
            Err(why) => {
                self.status = why;
                return None;
            }
        };
        let of = self.widget_shown()?;
        let widget = self.content().and_then(|held| held.widget()).cloned()?;
        let unchanged = self.workspace.unchanged(&source);
        let (token, cancel) = self.designer.begin(of, source);
        self.designer.keep(widget, unchanged);
        let dir = project::preview_dir(&state, token);
        let dir = dir.and_then(|dir| std::path::absolute(dir).map_err(|why| why.to_string()));
        let dir = match dir {
            Ok(dir) => dir,
            Err(why) => {
                self.designer.answered(token, Err(why));
                return None;
            }
        };
        self.status = "Laying out the widget in Godot…";
        let folder = self.project_folder();
        Some(Job {
            token,
            engine,
            dir,
            generation,
            files: self.preview_files(&generated),
            generated,
            class,
            project: folder.map(|folder| folder.path().to_path_buf()),
            view: self.designer.view,
            cancel,
            warrant: self.warrant(),
        })
    }
}
