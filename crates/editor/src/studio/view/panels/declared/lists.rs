//! What the document declares, as Explorer rows and as Palette entries.

use super::super::palette::unstarred;
use super::classes::sees_time;
use super::{INDENT, act, answers, catalog_item, contains_ascii, indented, muted, owner};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::node_palette::{self, is_object, labelled};
use crate::studio::symbols::Group;
use crate::studio::view::chip;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, text};
use iced::{Element, Fill, Padding};
use visual::authoring::Authoring;
use visual::graph::{Kind, SymbolId};
use visual::semantic::{ClassSort, Held, NativeSort, Scope, Variable};

/// A row of one heading: the indentation is inside it, so that every row starts
/// and ends where the others of the tree do.
fn listed(
    label: String,
    message: Message,
    selected: bool,
    grab: Option<Message>,
) -> Element<'static, Message> {
    let row = crate::access::button(text(label).size(12));
    let row = match grab {
        Some(grab) => row.on_grab(grab),
        None => row,
    };
    row.padding(Padding {
        top: 6.0,
        bottom: 6.0,
        left: INDENT + 8.0,
        right: 8.0,
    })
    .width(Fill)
    .style(if selected {
        theme::selected
    } else {
        theme::flat
    })
    .on_press(message)
    .into()
}

impl Studio {
    pub(in crate::studio) fn authoring(&self) -> Option<&Authoring> {
        Some(self.workspace.document()?.authoring())
    }

    /// Variables that the graph in front can use: members, then its locals.
    fn visible_variables(&self) -> impl Iterator<Item = &Variable> {
        let graph = self.workspace.active.graph();
        let symbols = self.authoring().map(Authoring::symbols);
        let held = symbols.into_iter();
        held.flat_map(move |symbols| node_palette::visible_variables(symbols, graph))
    }

    pub(in crate::studio) fn declared_count(&self, group: Group) -> Option<usize> {
        let symbols = self.authoring().map(Authoring::symbols);
        match group {
            Group::Graphs => {
                let documents = self.workspace.documents().iter();
                Some(documents.map(|document| document.graphs().count()).sum())
            }
            Group::Functions => {
                let symbols = symbols?;
                Some(symbols.functions.len() + symbols.macros.len())
            }
            Group::Variables => {
                let moving = symbols?
                    .contents
                    .iter()
                    .filter(|held| held.timeline().is_some());
                Some(self.visible_variables().count() + moving.count())
            }
            Group::Signals => Some(symbols?.signals.len()),
            Group::Types => {
                let symbols = symbols?;
                let nominal = symbols.structures.len() + symbols.enumerations.len();
                let natives = symbols.natives.iter().filter(|held| is_object(held));
                let taken = symbols.imports.len() + natives.count();
                let contents = symbols
                    .contents
                    .iter()
                    .filter(|held| held.timeline().is_none());
                Some(nominal + symbols.classes.len() + taken + contents.count())
            }
            Group::Modules => self.project_path().map(|_| self.modules.len()),
        }
    }

    /// Read again which handwritten modules the project has. Asked when the
    /// project is chosen, when the window is returned to and when the heading
    /// is opened or closed: drawing the tree reads no file.
    pub(in crate::studio) fn read_modules(&mut self) {
        let project = self.project_path();
        match project.map_or_else(|| Ok(Vec::new()), builder::rust_modules) {
            Ok(found) => self.modules = found.into_iter().map(|module| module.name).collect(),
            Err(_) => {
                self.modules.clear();
                self.status = "The rust_modules folder of the project cannot be read";
            }
        }
    }

    pub(in crate::studio) fn toggle_group(&mut self, group: Group) {
        self.collapsed ^= group.bit();
        if group == Group::Modules {
            self.read_modules();
        }
    }

    /// The rows under the heading of the handwritten modules. They are written
    /// outside the editor, so a row only names one.
    fn module_entries(&self) -> Element<'_, Message> {
        let mut rows = column![].spacing(1);
        let note = if self.project_path().is_none() {
            Some("No project")
        } else if self.modules.is_empty() {
            Some("Put .rs files in rust_modules/ of the project")
        } else {
            None
        };
        if let Some(note) = note {
            rows = rows.push(indented(container(muted(note)).padding([5, 8])));
        }
        for name in &self.modules {
            if contains_ascii(name, &self.sought) {
                let entry = container(text(name).size(12)).padding([5, 8]);
                rows = rows.push(indented(entry));
            }
        }
        rows.into()
    }

    /// The rows under one heading of the Explorer other than Graphs.
    pub(in crate::studio::view::panels) fn declared_entries(
        &self,
        group: Group,
    ) -> Element<'_, Message> {
        if group == Group::Modules {
            return self.module_entries();
        }
        let mut rows = column![].spacing(1);
        let Some(authoring) = self.authoring() else {
            return rows.into();
        };
        let symbols = authoring.symbols();
        let selected = self.declarations.selected();
        let mut declared: Vec<(String, SymbolId)> = Vec::new();
        let suffixed = |name: &str, suffix: &str| labelled(name, suffix);
        match group {
            Group::Functions => {
                for function in &symbols.functions {
                    if let Some(name) = authoring.name(function.graph) {
                        declared.push((String::from(name), function.id));
                    }
                }
                for item in &symbols.macros {
                    if let Some(name) = authoring.name(item.graph) {
                        let suffix = if item.parent.is_some() {
                            "  · collapsed"
                        } else {
                            "  · macro"
                        };
                        declared.push((suffixed(name, suffix), item.id));
                    }
                }
            }
            Group::Variables => {
                for variable in self.visible_variables() {
                    let mut label = labelled(&variable.name, " : ");
                    label.push_str(&symbols.type_name(variable.ty()));
                    if matches!(variable.scope, Scope::Local(_)) {
                        label.push_str("  · local");
                    }
                    declared.push((label, variable.id));
                }
                for item in symbols
                    .contents
                    .iter()
                    .filter(|held| held.timeline().is_some())
                {
                    declared.push((suffixed(&item.name, "  · timeline"), item.id));
                }
            }
            Group::Signals => {
                for signal in &symbols.signals {
                    declared.push((String::from(&*signal.name), signal.id));
                }
            }
            Group::Types => {
                for item in &symbols.structures {
                    declared.push((suffixed(&item.name, "  · structure"), item.id));
                }
                for item in &symbols.enumerations {
                    declared.push((suffixed(&item.name, "  · enumeration"), item.id));
                }
                for item in &symbols.contents {
                    let sort = match item.what {
                        Held::Table(_) => "  · table",
                        Held::Dialogue(_) => "  · dialogue",
                        Held::StateTree(_) => "  · state tree",
                        Held::Query(_) => "  · spatial query",
                        Held::Widget(_) => "  · widget",
                        Held::Animation(_) => "  · state machine",
                        // Listed with the variables, beside its class.
                        Held::Timeline(_) => continue,
                    };
                    declared.push((suffixed(&item.name, sort), item.id));
                }
                for item in &symbols.classes {
                    let sort = match item.sort {
                        ClassSort::Interface => "  · interface",
                        ClassSort::Abstract | ClassSort::Concrete if item.ability => "  · ability",
                        ClassSort::Abstract | ClassSort::Concrete => "  · class",
                    };
                    declared.push((suffixed(&item.name, sort), item.id));
                }
                for item in &symbols.imports {
                    declared.push((suffixed(&item.name, "  · imported"), item.id));
                }
                for item in symbols.natives.iter().filter(|held| is_object(held)) {
                    let sort = match item.sort {
                        NativeSort::Script { ref path, .. } if path.is_empty() => "  · extension",
                        NativeSort::Script { .. } => "  · script",
                        _ => "  · engine",
                    };
                    declared.push((suffixed(&item.name, sort), item.id));
                }
            }
            Group::Graphs | Group::Modules => {}
        }
        for (label, id) in declared {
            if contains_ascii(&label, &self.sought) {
                let variable = symbols.variables.iter().any(|held| held.id == id);
                let grab = variable.then(|| act(Act::Carry(id)));
                rows = rows.push(listed(
                    label,
                    act(Act::Select(id)),
                    selected == Some(id),
                    grab,
                ));
            }
        }
        for (label, kind) in self.offered(group) {
            rows = rows.push(chip(label, Some(act(Act::Create(kind))), false).width(Fill));
        }
        if group == Group::Types {
            for (label, document, class) in self.importable() {
                let import = act(Act::Import(document, class));
                rows = rows.push(listed(label, import, false, None));
            }
        }
        rows.into()
    }

    /// What one heading of the Explorer offers to create from the graph in front.
    pub(in crate::studio) fn offered(&self, group: Group) -> Vec<(&'static str, NewSymbol)> {
        let mut create = Vec::new();
        let Some(symbols) = self.authoring().map(Authoring::symbols) else {
            return create;
        };
        let graph = symbols.home(self.workspace.active.graph());
        let context = symbols.context(graph);
        match group {
            Group::Functions => {
                create.push(("+  New function", NewSymbol::Function));
                create.push(("+  New macro", NewSymbol::Macro));
            }
            Group::Variables => {
                if let Some(class) = context {
                    create.push(("+  New member variable", NewSymbol::ClassMember(class)));
                }
                // The widget in front, chosen itself or by one of its timelines.
                let widget = self.content().and_then(|held| match &held.what {
                    Held::Widget(_) => Some(held.id),
                    Held::Timeline(timeline) => {
                        symbols.content(timeline.owner)?.widget()?;
                        Some(timeline.owner)
                    }
                    _ => None,
                });
                // A widget plays its timelines; a class of nodes steps its own.
                let timed = widget.or(context.filter(|class| sees_time(symbols, *class)));
                if let Some(owner) = timed {
                    create.push(("+  New timeline", NewSymbol::Timeline(owner)));
                }
                create.push(("+  New constant", NewSymbol::Member));
                if let Some(function) = owner(self) {
                    create.push(("+  New local variable", NewSymbol::Local(function)));
                }
            }
            Group::Signals => {
                if let Some(class) = context {
                    create.push(("+  New signal", NewSymbol::Signal(Some(class))));
                }
            }
            Group::Types => create.extend(NewSymbol::TYPES),
            Group::Graphs | Group::Modules => {}
        }
        create
    }

    /// Palette entries for what the document declares, as usable from the
    /// graph in front.
    pub(in crate::studio::view::panels) fn declared_catalog(
        &self,
        add: bool,
    ) -> Element<'_, Message> {
        let mut items = column![].spacing(4);
        for (label, kind) in self.declared_shown() {
            let message = add.then_some(Message::Add(kind));
            items = items.push(unstarred(catalog_item(label, kind.category(), message)));
        }
        items.into()
    }

    /// The declared entries the palette shows for what is searched.
    pub(in crate::studio::view::panels) fn declared_shown(
        &self,
    ) -> impl Iterator<Item = (String, Kind)> + '_ {
        let graph = self.workspace.active.graph();
        let held = self.authoring().map(|authoring| {
            let mut kinds = self.declared_kinds(authoring);
            // They are many, so they wait for a search.
            if !self.search.is_empty() {
                kinds.extend(node_palette::values(authoring.symbols()));
            }
            kinds.retain(|(label, kind)| {
                answers(label, kind.category(), &self.search)
                    && authoring.symbols().visible(*kind, graph).is_ok()
            });
            kinds
        });
        held.into_iter().flatten()
    }

    pub(in crate::studio) fn declared_kinds(&self, authoring: &Authoring) -> Vec<(String, Kind)> {
        node_palette::declared(authoring, self.workspace.active.graph())
    }
}
