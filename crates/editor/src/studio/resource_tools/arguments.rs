//! The form of what a tool takes: a value written or chosen for each of its parameters, read as
//! its type before anything runs.

use super::Form;
use builder::Argument;
use compiler::{ParamKind, Tool};
use visual::catalog::Catalog;

/// The class every file of the project that can be loaded is of.
const ANY: &str = "Resource";

impl Form {
    pub(in crate::studio) fn chosen_tool(&self) -> Option<&Tool> {
        self.tools.get(self.tool?)
    }

    /// Take a tool, with what its parameters begin with.
    pub(super) fn pick_tool(&mut self, at: usize) {
        let params = self.tools.get(at).map(|tool| tool.params.iter());
        self.values = params
            .into_iter()
            .flatten()
            .map(|param| match (&param.kind, param.default.as_str()) {
                (ParamKind::Bool, "") => String::from("false"),
                (_, default) => default.to_owned(),
            })
            .collect();
        self.tool = Some(at);
        self.changed();
    }

    pub(super) fn write_argument(&mut self, at: usize, written: String) {
        if let Some(value) = self.values.get_mut(at) {
            *value = written;
            self.changed();
        }
    }

    /// What the chosen tool is given, or what is wrong with the first that cannot be read.
    pub(super) fn arguments(&self) -> Result<Vec<Argument>, String> {
        let params = self.chosen_tool().map(|tool| tool.params.iter());
        let params = params.into_iter().flatten().zip(&self.values);
        params
            .map(|(param, written)| {
                Argument::read(&param.kind, written)
                    .map_err(|why| [&param.name, " ", &why.to_string()].concat())
            })
            .collect()
    }

    /// The files of the project that can be chosen where one of `class` is asked for. Without
    /// the classes of the engine every file is offered, and the run says which does not do.
    pub(in crate::studio) fn candidates(
        &self,
        class: &str,
        catalog: Option<&Catalog>,
    ) -> Vec<String> {
        let found = self.found.as_ref().and_then(|found| found.as_ref().ok());
        let assets = found.into_iter().flat_map(|found| &found.assets);
        assets
            .filter(|asset| {
                class == ANY
                    || asset.class == class
                    || catalog.is_none_or(|held| held.inherits(&asset.class, class))
            })
            .map(|asset| asset.path.clone())
            .collect()
    }
}
