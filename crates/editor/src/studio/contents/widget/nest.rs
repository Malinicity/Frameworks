//! The widgets of the project a control can be an instance of. One is told apart by the
//! document that declares it and its identity there, never by its name.

use crate::studio::Studio;
use std::collections::BTreeSet;
use visual::authoring::{Authoring, Refactor};
use visual::graph::SymbolId;
use visual::semantic::{Content, Import, Origin, PartId, Symbols, Widget, WidgetNode};

/// A widget an instance can be made of.
pub struct Nestable {
    pub of: Origin,
    /// Its name, and that of its document when it is another one.
    pub label: String,
}

/// Where the widget that `id` names in `document` is declared.
fn declared(document: &Authoring, id: SymbolId) -> Origin {
    let import = document.symbols().import(id);
    match import.and_then(Import::origin) {
        Some(origin) => origin,
        None => Origin {
            document: document.id(),
            symbol: id,
        },
    }
}

/// The name of the widget a control is an instance of, as this document says it.
pub fn instance_of(symbols: &Symbols, node: &WidgetNode) -> Option<String> {
    let id = node.widget?;
    let own = symbols.content(id).map(|held| &*held.name);
    let name = own.or_else(|| Some(&*symbols.import(id)?.name));
    Some(match name {
        Some(name) => String::from(name),
        None => String::from("removed widget"),
    })
}

impl Studio {
    /// The widget declared at `of`, with the document that declares it.
    fn widget_declared(&self, of: Origin) -> Option<(&Authoring, &Content, &Widget)> {
        let mut sources = self.sources();
        let (_, _, document) = sources.find(|(_, _, held)| held.id() == of.document)?;
        let content = document.symbols().content(of.symbol)?;
        Some((document, content, content.widget()?))
    }

    /// Whether the widget `from` is `to` or holds it, through any document of the project.
    fn widget_reaches(&self, from: Origin, to: Origin) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = Vec::from([from]);
        while let Some(at) = pending.pop() {
            if at == to {
                return true;
            }
            let found = self.widget_declared(at);
            let found = found.filter(|_| seen.insert((at.document.number(), at.symbol)));
            if let Some((document, _, widget)) = found {
                let held = widget.instances();
                pending.extend(held.map(|(_, id)| declared(document, id)));
            }
        }
        false
    }

    /// The widgets of the project that the one of the panel can hold without holding itself.
    pub(in crate::studio) fn nestable(&self) -> Vec<Nestable> {
        let (Some(document), Some(content)) = (self.workspace.document(), self.content()) else {
            return Vec::new();
        };
        let front = document.authoring().id();
        let holder = Origin {
            document: front,
            symbol: content.id,
        };
        let mut found = Vec::new();
        for (_, name, source) in self.sources() {
            let contents = source.symbols().contents.iter();
            for held in contents.filter(|held| held.widget().is_some()) {
                let of = Origin {
                    document: source.id(),
                    symbol: held.id,
                };
                if self.widget_reaches(of, holder) {
                    continue;
                }
                let label = if of.document == front {
                    String::from(&*held.name)
                } else {
                    [&held.name, "  · ", name].concat()
                };
                found.push(Nestable { of, label });
            }
        }
        found
    }

    /// Put an instance of the widget `of` under `parent`, placed as that widget places itself,
    /// and choose it.
    pub(super) fn nest_control(&mut self, parent: PartId, of: Origin) {
        let Some(id) = self.content().map(|held| held.id) else {
            return;
        };
        let found = self.widget_declared(of).and_then(|(_, content, widget)| {
            let root = widget.nodes.first()?;
            Some((content.name.clone(), root.anchors, root.offsets))
        });
        let Some((name, anchors, offsets)) = found else {
            self.refuse("That widget is gone");
            return;
        };
        let refactor = Refactor::NestWidget {
            id,
            parent,
            at: None,
            of,
            name,
            anchors,
            offsets,
        };
        let made = self.refactored(&refactor, "Widget added");
        if let Some(made) = made.and_then(|held| held.part) {
            self.contents.widget.open(made);
        }
    }
}
