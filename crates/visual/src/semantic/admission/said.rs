//! The names a table is refused for, each with what declares it, in the author's words.

use crate::document::GraphId;
use crate::semantic::{Access, ClassSort, Content, Held, Scope, Symbols, unqualified};

/// What declares a name, its word, and the declaration it is inside, if any.
struct Declared<'a> {
    what: &'static str,
    name: &'a str,
    within: Option<&'a str>,
}

const fn declared<'a>(what: &'static str, name: &'a str) -> Declared<'a> {
    Declared {
        what,
        name,
        within: None,
    }
}

impl Symbols {
    /// The names the table is refused for repeating or misspelling, each with
    /// what declares it. Nothing when no name is at fault.
    pub(crate) fn said_clash<'a>(
        &'a self,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<String> {
        let (name, again) = self.clash(&graph_name)?;
        let mut text = self.said(name, &graph_name);
        if let Some(again) = again {
            text.extend([" and ", &self.said(again, &graph_name)]);
        }
        Some(text)
    }

    /// `name` with what declares it. It is told by where it is kept, not by
    /// what it says: two declarations may be spelled alike.
    fn said<'a>(&'a self, name: &str, graph_name: &impl Fn(GraphId) -> Option<&'a str>) -> String {
        let quoted = ["\"", name, "\""].concat();
        let is = |held: &Declared<'_>| std::ptr::eq(held.name.as_ptr(), name.as_ptr());
        let found = self.declarations(graph_name).find(is);
        match found.or_else(|| self.parts(graph_name).find(is)) {
            Some(found) => {
                let mut said = [found.what, " ", &quoted].concat();
                if let Some(within) = found.within {
                    said.extend([" of ", within]);
                }
                said
            }
            None => quoted,
        }
    }

    /// Every declaration with a name of its own, and the word for it.
    fn declarations<'s, 'a: 's>(
        &'a self,
        graph_name: &'s impl Fn(GraphId) -> Option<&'a str>,
    ) -> impl Iterator<Item = Declared<'a>> + 's {
        let graph = |id: GraphId| graph_name(id).map(unqualified);
        let functions = self.functions.iter();
        let macros = self.macros.iter();
        let variables = self.variables.iter().map(|held| {
            let what = match (held.scope, held.access) {
                (Scope::Local(_), _) => "local variable",
                (_, Access::ReadOnly) => "constant",
                (_, Access::ReadWrite) => "variable",
            };
            declared(what, &held.name)
        });
        let classes = self.classes.iter().map(|held| {
            let what = match held.sort {
                ClassSort::Interface => "interface",
                ClassSort::Concrete | ClassSort::Abstract if held.ability => "ability",
                ClassSort::Concrete | ClassSort::Abstract => "class",
            };
            declared(what, &held.name)
        });
        let contents = self.contents.iter().map(|held| {
            let what = match held.what {
                Held::Table(_) => "table",
                Held::Timeline(_) => "timeline",
                Held::Dialogue(_) => "dialogue",
                Held::StateTree(_) => "state tree",
                Held::Query(_) => "query",
                Held::Widget(_) => "widget",
                Held::Animation(_) => "animation",
            };
            declared(what, &held.name)
        });
        let signals = self.signals.iter();
        let structures = self.structures.iter();
        let enumerations = self.enumerations.iter();
        let imports = self.imports.iter();
        functions
            .filter_map(move |held| Some(declared("function", graph(held.graph)?)))
            .chain(macros.filter_map(move |held| Some(declared("macro", graph(held.graph)?))))
            .chain(variables)
            .chain(signals.map(|held| declared("signal", &held.name)))
            .chain(contents)
            .chain(structures.map(|held| declared("structure", &held.name)))
            .chain(enumerations.map(|held| declared("enumeration", &held.name)))
            .chain(classes)
            .chain(imports.map(|held| declared("import", &held.name)))
    }

    /// What is named inside a declaration.
    fn parts<'s, 'a: 's>(
        &'a self,
        graph_name: &'s impl Fn(GraphId) -> Option<&'a str>,
    ) -> impl Iterator<Item = Declared<'a>> + 's {
        let inside = |what, name, within| Declared { what, name, within };
        let ports = self.functions.iter().flat_map(move |held| {
            let of = graph_name(held.graph);
            let inputs = held.inputs.iter();
            let inputs = inputs.map(move |port| inside("parameter", &port.name, of));
            let outputs = held.outputs.iter();
            inputs.chain(outputs.map(move |port| inside("result", &port.name, of)))
        });
        let tunnels = self.macros.iter().flat_map(move |held| {
            let of = graph_name(held.graph);
            let inputs = held.inputs.iter();
            let inputs = inputs.map(move |tunnel| inside("input", &tunnel.name, of));
            let outputs = held.outputs.iter();
            inputs.chain(outputs.map(move |tunnel| inside("output", &tunnel.name, of)))
        });
        let fields = self.structures.iter().flat_map(move |held| {
            let of = Some(&*held.name);
            let fields = held.fields.iter();
            fields.map(move |field| inside("field", &field.name, of))
        });
        let cases = self.enumerations.iter().flat_map(move |held| {
            let of = Some(&*held.name);
            let cases = held.cases.iter();
            cases.map(move |case| inside("case", &case.name, of))
        });
        let parameters = self.signals.iter().flat_map(move |held| {
            let of = Some(&*held.name);
            let ports = held.parameters.iter();
            ports.map(move |port| inside("parameter", &port.name, of))
        });
        let timelines = self.contents.iter().filter_map(Content::timeline);
        let tracks = timelines.flat_map(|held| &held.tracks);
        ports
            .chain(tunnels)
            .chain(fields)
            .chain(cases)
            .chain(parameters)
            .chain(tracks.map(|held| declared("track", &held.name)))
    }
}
