//! The Inspector form of a class.

use super::forms::{Choice, chooser, classes};
use super::{act, field, muted, section, wide};
use crate::studio::assets::Msg as Assets;
use crate::studio::build::project::class_name;
use crate::studio::declare::{Act, ClassChange, NewSymbol};
use crate::studio::reference::Msg;
use crate::studio::run::Msg as Run;
use crate::studio::view::{action, chip};
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use iced::widget::{checkbox, column, text_input};
use iced::{Element, Fill};
use visual::authoring::Authoring;
use visual::graph::SymbolId;
use visual::semantic::{CONSTRUCTION, Class, ClassSort, NativeSort, Scope, Symbols, unqualified};

/// What inheriting from a class of the project is to the engine.
const SEEN: &str = "Godot sees this class directly under the engine class both extend: the engine and its Inspector do not relate it to its base. Visual code does.";

const STATED: &str = "Declares functions without a body. A class that has the interface gets one of each to write, and its objects go wherever the interface is asked for. A function joins it from its own Owner field.";

fn changed(change: ClassChange) -> Message {
    act(Act::Class(change))
}

/// The interfaces the document knows, and which of them the class has.
fn had<'a>(authoring: &'a Authoring, class: &'a Class) -> Element<'a, Message> {
    let symbols = authoring.symbols();
    let declared = symbols.classes.iter().map(|held| (held.id, &*held.name));
    let imported = symbols.imports.iter().map(|held| (held.id, &*held.name));
    let known = declared.chain(imported);
    let known: Vec<(SymbolId, &str)> = known.filter(|(id, _)| symbols.is_interface(*id)).collect();
    let mut rows = column![].spacing(6);
    if known.is_empty() {
        return rows.into();
    }
    rows = rows.push(section("Interfaces"));
    let owed = authoring.owed(class.id);
    for (id, name) in known {
        let has = class.implements.contains(&id);
        let turned = move |has| changed(ClassChange::Has(id, has));
        let shown = checkbox(has).label(name).on_toggle(turned);
        let shown = shown.size(14).text_size(12);
        rows = rows.push(crate::access::check("", has, Some(turned(!has)), shown));
        let lacks = |(stated, held): &(SymbolId, Option<SymbolId>)| {
            held.is_none() && symbols.membership(*stated).is_some_and(|(of, _)| of == id)
        };
        if has && owed.iter().any(lacks) {
            let create = action("Create missing functions", Some(turned(true)));
            rows = rows.push(wide(create));
        }
    }
    rows.into()
}

const RUNS: &str = "A row of the Ability table runs it when its Graph column names this class. Its event and ability nodes go in its functions.";

/// The mark that makes a class an ability graph.
fn ability_mark(is: bool) -> Element<'static, Message> {
    let turned = |ability| changed(ClassChange::Ability(ability));
    let shown = checkbox(is)
        .label("Ability graph: run by the Ability table")
        .on_toggle(turned)
        .size(14)
        .text_size(12);
    crate::access::check("", is, Some(turned(!is)), shown)
}

/// Ask which scenes have an instance of the class.
pub(super) fn scenes_of(class: &str) -> Message {
    Message::Assets(Assets::Using(String::from(class)))
}

/// What finds the classes of the engine to extend.
const BASES: &str = "Extend Node";

/// Whether the objects of `class` are nodes, which alone see time pass.
pub(super) fn sees_time(symbols: &Symbols, class: SymbolId) -> bool {
    symbols.engine_lineage(class).contains(&"Node")
}

impl Studio {
    pub(super) fn class_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        class: &'a Class,
    ) -> Element<'a, Message> {
        let symbols = authoring.symbols();
        let id = class.id;
        let interface = class.sort == ClassSort::Interface;
        let mut bases = classes(symbols, "No base class", Some(id));
        bases.retain(|held| {
            let based = held.id.is_none_or(|held| !symbols.is_interface(held));
            let ability = held.id.and_then(|held| symbols.class(held));
            let ability = ability.is_some_and(|held| held.ability);
            based && !ability && (held.id.is_none() || !interface)
        });
        let imports = symbols.imports.iter().filter(|_| !interface);
        let imports = imports.filter(|import| import.symbol.is_some());
        let imports = imports.filter(|import| !symbols.is_interface(import.id));
        bases.extend(imports.map(|import| Choice {
            id: Some(import.id),
            label: String::from(&*import.name),
        }));
        let natives = symbols.natives.iter();
        let natives = natives.filter(|held| held.sort == NativeSort::Class && !held.is_scripting());
        bases.extend(natives.map(|native| Choice {
            id: Some(native.id),
            label: String::from(&*native.name),
        }));
        let missing = symbols.missing_methods(id);
        let mut owned: Vec<(&str, SymbolId)> = Vec::new();
        let mut list = |label, member| owned.push((label, member));
        for variable in &symbols.variables {
            if variable.scope == Scope::Class(id) {
                list(&variable.name, variable.id);
            }
        }
        for function in &symbols.functions {
            if function.owner == Some(id)
                && let Some(name) = authoring.name(function.graph)
            {
                list(name, function.id);
            }
        }
        for signal in &symbols.signals {
            if signal.owner == Some(id) {
                list(&signal.name, signal.id);
            }
        }
        for content in &symbols.contents {
            if content.owner() == Some(id) {
                list(&content.name, content.id);
            }
        }
        let mut members = column![].spacing(2);
        if owned.is_empty() {
            members = members.push(muted("No members yet"));
        }
        for (label, member) in owned {
            members = members.push(super::flat_owned(
                String::from(label),
                act(Act::Select(member)),
                false,
                None,
            ));
        }
        let only_base = class.sort == ClassSort::Abstract;
        let visual = class.base.filter(|base| symbols.native(*base).is_none());
        let told = column(visual.map(|_| muted(SEEN)));
        let mut required = column![].spacing(4);
        for name in missing {
            let find = Message::Reference(Msg::Find(String::from(name)));
            let label = ["Its base asks for ", name].concat();
            required = required.push(super::flat_owned(label, find, false, None));
        }
        if class.ability {
            let form = column![
                section("Ability graph"),
                self.name_field(),
                ability_mark(true),
                muted(RUNS),
                section("Members"),
                members,
                uniform([
                    action(
                        "+  Member variable",
                        Some(act(Act::Create(NewSymbol::ClassMember(id))))
                    ),
                    action("+  Ability function", Some(changed(ClassChange::Method))),
                ])
                .fill(),
            ];
            return self.finish(form, id);
        }
        if interface {
            let form = column![
                section("Interface"),
                self.name_field(),
                chooser("Its objects extend", bases, class.base, Act::Base),
                muted(STATED),
                section("Functions"),
                members,
            ];
            return self.finish(form, id);
        }
        let timeline = sees_time(symbols, id).then(|| {
            let create = act(Act::Create(NewSymbol::Timeline(id)));
            action("+  Timeline", Some(create))
        });
        let form = column![
            section("Class"),
            self.name_field(),
            chooser("Base", bases, class.base, Act::Base),
            self.engine_bases(),
            told,
            crate::access::check(
                "",
                only_base,
                Some(changed(ClassChange::Abstract(!only_base))),
                checkbox(only_base)
                    .label("Abstract: only there to be inherited from")
                    .on_toggle(|flag| changed(ClassChange::Abstract(flag)))
                    .size(14)
                    .text_size(12)
            ),
            ability_mark(false),
            required,
            had(authoring, class),
            self.starts(symbols, class),
            section("Members"),
            members,
            self.construction(symbols, class),
            uniform([
                action(
                    "+  Member variable",
                    Some(act(Act::Create(NewSymbol::ClassMember(id))))
                ),
                action(
                    "+  Member signal",
                    Some(act(Act::Create(NewSymbol::Signal(Some(id)))))
                ),
            ])
            .extend(timeline)
            .push(action("Scenes that use it…", Some(scenes_of(&class.name))))
            .fill(),
            muted("A function joins a class from its own Owner field."),
        ];
        self.finish(form, id)
    }

    /// What makes the objects of a class of nodes.
    fn construction<'a>(
        &'a self,
        symbols: &'a Symbols,
        class: &'a Class,
    ) -> Option<Element<'a, Message>> {
        if !sees_time(symbols, class.id) {
            return None;
        }
        let authoring = self.workspace.document()?.authoring();
        let held = symbols.functions.iter().find(|function| {
            function.owner == Some(class.id)
                && authoring.name(function.graph).map(unqualified) == Some(CONSTRUCTION)
        });
        let Some(held) = held else {
            let create = act(Act::Create(NewSymbol::Construction(class.id)));
            return Some(wide(action("+  Construction", Some(create))));
        };
        let show = Message::Run(Run::Preview(class_name(&class.name)));
        let show = action("Preview construction", Some(show));
        let open = action("Open Construction", Some(act(Act::OpenBody(held.id))));
        Some(uniform([open, show]).fill().into())
    }

    /// The way to the classes of the engine, which are too many for the list.
    fn engine_bases(&self) -> Element<'_, Message> {
        let (label, message) = match self.reference.held() {
            Some(_) => (
                "Extend a class of the engine…",
                Msg::Find(String::from(BASES)),
            ),
            None => ("Sync the catalog to extend the engine…", Msg::Sync),
        };
        wide(chip(label, Some(Message::Reference(message)), false))
    }

    /// How the class starts each variable it inherits.
    fn starts<'a>(&'a self, symbols: &'a Symbols, class: &'a Class) -> Element<'a, Message> {
        let inherited = symbols.inherited_variables(class.id);
        let mut rows = column![].spacing(6);
        if inherited.is_empty() {
            return rows.into();
        }
        rows = rows.push(section("Inherited values"));
        for (member, name) in inherited {
            let typed = self.declarations.start.as_ref();
            let typed = typed.filter(|(held, _)| *held == member);
            let current = || {
                let held = symbols.start(class.id, member);
                held.map_or_else(String::new, |value| symbols.value_text(value))
            };
            let text = typed.map_or_else(current, |(_, text)| text.clone());
            let own = class.defaults.iter().any(|(id, _)| *id == member);
            let entry = crate::access::field(
                name,
                text_input("", &text)
                    .on_input(move |text| changed(ClassChange::Typed(member, text)))
                    .on_submit(changed(ClassChange::Commit(member)))
                    .padding([6, 8])
                    .size(12)
                    .width(Fill),
            );
            let reset = own.then(|| changed(ClassChange::Inherit(member)));
            rows = rows.push(field(
                name,
                column![entry, wide(action("Inherit", reset))].spacing(4),
            ));
        }
        rows.push(muted("Press Enter to apply an initial value."))
            .into()
    }
}
