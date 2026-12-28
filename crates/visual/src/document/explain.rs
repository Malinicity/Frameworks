//! More about why a document is refused than the reason says: what repeats a
//! name, or the graph that is not admitted. Asked only once it was refused.

use super::{DocumentData, GraphId, Problem, decode};
use crate::graph::ImportError;
use crate::semantic::{Access, ClassSort, Content, Held, Scope, unqualified};

impl DocumentData {
    /// What of the document `error` is about, in the author's words. Nothing
    /// when the reason already says all there is.
    pub fn about(&self, error: ImportError) -> Option<String> {
        let name_of = |id: GraphId| {
            let graph = self.graphs.iter().find(|graph| graph.id == id);
            graph.map(|graph| &*graph.name)
        };
        if let ImportError::Declarations(_) = error {
            let (name, again) = self.symbols.clash(name_of)?;
            let mut text = self.declared_as(name);
            if let Some(again) = again {
                text.extend([" and ", &self.declared_as(again)]);
            }
            return Some(text);
        }
        let nominals = self.symbols.nominals();
        let graph = self.graphs.iter().find(|graph| {
            let restored = crate::authoring::session(self, graph, &nominals);
            restored.err() == Some(error)
        })?;
        Some(["graph \"", &graph.name, "\""].concat())
    }

    /// `name` with what declares it. It is told by where it is kept, not by
    /// what it says: two declarations may be spelled alike.
    fn declared_as(&self, name: &str) -> String {
        let quoted = ["\"", name, "\""].concat();
        let is = |held: &(&str, &str)| std::ptr::eq(held.1.as_ptr(), name.as_ptr());
        let found = self.declared().find(is);
        match found.or_else(|| self.parts().find(is)) {
            Some((what, _)) => [what, " ", &quoted].concat(),
            None => quoted,
        }
    }

    /// Every declaration with a name of its own, and the word for it.
    fn declared(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let symbols = &self.symbols;
        let graph = |id: GraphId| {
            let held = self.graphs.iter().find(|graph| graph.id == id);
            held.map(|graph| unqualified(&graph.name))
        };
        let functions = symbols.functions.iter();
        let macros = symbols.macros.iter();
        let variables = symbols.variables.iter().map(|held| {
            let what = match (held.scope, held.access) {
                (Scope::Local(_), _) => "local variable",
                (_, Access::ReadOnly) => "constant",
                (_, Access::ReadWrite) => "variable",
            };
            (what, &*held.name)
        });
        let classes = symbols.classes.iter().map(|held| match held.sort {
            ClassSort::Interface => ("interface", &*held.name),
            ClassSort::Concrete | ClassSort::Abstract if held.ability => ("ability", &*held.name),
            ClassSort::Concrete | ClassSort::Abstract => ("class", &*held.name),
        });
        let contents = symbols.contents.iter().map(|held| match held.what {
            Held::Table(_) => ("table", &*held.name),
            Held::Timeline(_) => ("timeline", &*held.name),
            Held::Dialogue(_) => ("dialogue", &*held.name),
            Held::StateTree(_) => ("state tree", &*held.name),
            Held::Query(_) => ("query", &*held.name),
            Held::Widget(_) => ("widget", &*held.name),
            Held::Animation(_) => ("animation", &*held.name),
        });
        let signals = symbols.signals.iter();
        let structures = symbols.structures.iter();
        let enumerations = symbols.enumerations.iter();
        let imports = symbols.imports.iter();
        functions
            .filter_map(move |held| Some(("function", graph(held.graph)?)))
            .chain(macros.filter_map(move |held| Some(("macro", graph(held.graph)?))))
            .chain(variables)
            .chain(signals.map(|held| ("signal", &*held.name)))
            .chain(contents)
            .chain(structures.map(|held| ("structure", &*held.name)))
            .chain(enumerations.map(|held| ("enumeration", &*held.name)))
            .chain(classes)
            .chain(imports.map(|held| ("import", &*held.name)))
    }

    /// What is named inside a declaration.
    fn parts(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let symbols = &self.symbols;
        let ports = symbols.functions.iter().flat_map(|held| {
            let inputs = held.inputs.iter().map(|port| ("parameter", &*port.name));
            let outputs = held.outputs.iter().map(|port| ("result", &*port.name));
            inputs.chain(outputs)
        });
        let tunnels = symbols.macros.iter().flat_map(|held| {
            let inputs = held.inputs.iter().map(|tunnel| ("input", &*tunnel.name));
            let outputs = held.outputs.iter().map(|tunnel| ("output", &*tunnel.name));
            inputs.chain(outputs)
        });
        let fields = symbols.structures.iter().flat_map(|held| &held.fields);
        let cases = symbols.enumerations.iter().flat_map(|held| &held.cases);
        let parameters = symbols.signals.iter().flat_map(|held| &held.parameters);
        let timelines = symbols.contents.iter().filter_map(Content::timeline);
        let tracks = timelines.flat_map(|held| &held.tracks);
        ports
            .chain(tunnels)
            .chain(fields.map(|held| ("field", &*held.name)))
            .chain(cases.map(|held| ("case", &*held.name)))
            .chain(parameters.map(|held| ("parameter", &*held.name)))
            .chain(tracks.map(|held| ("track", &*held.name)))
    }
}

/// [`DocumentData::about`], for the text of a document that was not read
/// because its declarations are refused.
pub fn explain(text: &str) -> Option<String> {
    let data = decode::parse(text).ok()?;
    match data.admit_declarations() {
        Err(Problem::Import(error)) => data.about(error),
        _ => None,
    }
}
