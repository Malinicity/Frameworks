//! The Inspector form of each kind of declaration.

use super::signature::Rows;
use super::{act, field, muted, owner, section, types};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{checkbox, column, pick_list, row, text_input};
use visual::authoring::{Authoring, Refactor};
use visual::graph::{DataType, Kind, Listen, SymbolId};
use visual::semantic::{
    Access, Dispatch, Function, Purity, Receiver, Scope, Symbols, Variable, Visibility,
};

/// A declaration offered in a pick list, or the absence of one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::studio::view::panels) struct Choice {
    pub id: Option<SymbolId>,
    pub label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label)
    }
}

pub(in crate::studio::view::panels) fn chooser<'a>(
    name: &'a str,
    choices: Vec<Choice>,
    current: Option<SymbolId>,
    choose: impl Fn(Option<SymbolId>) -> Act + Copy + 'a,
) -> Element<'a, Message> {
    let selected = choices.iter().find(|choice| choice.id == current).cloned();
    field(
        name,
        crate::access::choice(
            name,
            choices.clone(),
            selected.clone(),
            move |choice: Choice| act(choose(choice.id)),
            pick_list(choices, selected, move |choice| act(choose(choice.id)))
                .text_size(12)
                .width(190),
        ),
    )
}

pub(super) fn classes(symbols: &Symbols, none: &str, without: Option<SymbolId>) -> Vec<Choice> {
    let mut choices = Vec::from([Choice {
        id: None,
        label: String::from(none),
    }]);
    let declared = symbols.classes.iter();
    let declared = declared.filter(|class| Some(class.id) != without);
    choices.extend(declared.map(|class| Choice {
        id: Some(class.id),
        label: String::from(&*class.name),
    }));
    choices
}

fn membership<'a>(
    symbols: &Symbols,
    owner: Option<SymbolId>,
    visibility: Visibility,
) -> Element<'a, Message> {
    let mut rows = column![chooser(
        "Owner",
        classes(symbols, "Document", None),
        owner,
        Act::Owner
    )]
    .spacing(10);
    if owner.is_some() {
        rows = rows.push(field(
            "Visibility",
            crate::access::choice(
                "Visibility",
                Visibility::ALL.to_vec(),
                Some(visibility),
                |choice| act(Act::Visibility(choice)),
                pick_list(Visibility::ALL, Some(visibility), |choice| {
                    act(Act::Visibility(choice))
                })
                .text_size(12)
                .width(190),
            ),
        ));
        rows = rows.push(muted(
            "Private and protected are rules of these documents. A script of the game still sees every function and signal.",
        ));
    }
    rows.into()
}

/// One thing a function is or is not, which `change` turns.
pub(super) fn turned<'a>(
    is: bool,
    label: &'a str,
    change: impl Fn(bool) -> Refactor + 'a,
) -> Element<'a, Message> {
    let change = move |is| act(Act::Function(Box::new(change(is))));
    let next = change(!is);
    let shown = checkbox(is).label(label).on_toggle(change);
    crate::access::check("", is, Some(next), shown.size(14).text_size(12))
}

/// Whether a function of a class needs an instance of it.
fn standing<'a>(id: SymbolId, receiver: Receiver) -> Element<'a, Message> {
    let label = "Static: called without an object, so it has no members of its own";
    turned(receiver == Receiver::Static, label, move |alone| {
        let receiver = if alone {
            Receiver::Static
        } else {
            Receiver::Instance
        };
        Refactor::SetReceiver { id, receiver }
    })
}

/// Whether a function may take more than a frame.
fn waiting<'a>(id: SymbolId, purity: Purity) -> Element<'a, Message> {
    let label = "Waits: it may use Delay, and only handlers of this class call it";
    turned(purity == Purity::Waits, label, move |waits| {
        let purity = if waits { Purity::Waits } else { Purity::Impure };
        Refactor::SetPurity { id, purity }
    })
}

/// Whether a script may put its own function in the place of one.
fn opened<'a>(id: SymbolId, dispatch: Dispatch) -> Element<'a, Message> {
    let label = "Overridable by scripts: one that extends this class replaces it as _name";
    turned(dispatch == Dispatch::Scripts, label, move |open| {
        let dispatch = if open {
            Dispatch::Scripts
        } else {
            Dispatch::Project
        };
        Refactor::SetDispatch { id, dispatch }
    })
}

impl Studio {
    /// The Inspector form of the selected declaration, if one is selected.
    pub(in crate::studio::view::panels) fn declaration_form(&self) -> Option<Element<'_, Message>> {
        let id = self.declarations.selected()?;
        let authoring = self.workspace.document()?.authoring();
        let symbols = authoring.symbols();
        if let Some(variable) = symbols.variable(id) {
            return Some(self.variable_form(authoring, variable));
        }
        if let Some(function) = symbols.function(id) {
            return Some(self.function_form(authoring, function));
        }
        let foreign = symbols.is_foreign(id);
        if symbols.structure(id).is_some() {
            let uses = [("Add Make", Kind::Make(id)), ("Add Break", Kind::Break(id))];
            if foreign {
                return Some(self.foreign_form(authoring, id, &uses));
            }
            let title = "⌄  Structure";
            let form = self.typed_form(symbols, id, title, Rows::FIELDS, &uses);
            let table = act(Act::Create(NewSymbol::Table(id)));
            let table = action("+  New table of these", Some(table));
            return Some(column![form, table].spacing(10).into());
        }
        if symbols.enumeration(id).is_some() {
            let uses = [
                ("Add Switch", Kind::Switch(id)),
                ("Add Equal", Kind::Equal(id)),
                ("Add value", Kind::Literal(DataType::Enum(id))),
            ];
            if foreign {
                return Some(self.foreign_form(authoring, id, &uses));
            }
            let title = "⌄  Enumeration";
            return Some(self.typed_form(symbols, id, title, Rows::CASES, &uses));
        }
        if let Some(signal) = symbols.signal(id) {
            let [joins, ..] = Listen::of(id);
            let form = column![
                section("⌄  Signal"),
                self.name_field(),
                membership(symbols, signal.owner, signal.visibility),
                row![
                    action("Add Emit", Some(act(Act::Place(Kind::Emit(id))))),
                    action("Add Handler", Some(act(Act::Place(Kind::Handler(id))))),
                    action("Add Await", Some(act(Act::Place(Kind::Await(id))))),
                    action("Add Connect", Some(act(Act::Place(Kind::Listen(joins))))),
                ]
                .spacing(6)
                .wrap(),
                self.port_form(symbols, Rows::PARAMETERS, None),
            ];
            return Some(self.finish(form, id));
        }
        if let Some(class) = symbols.class(id) {
            return Some(self.class_form(authoring, class));
        }
        if let Some(item) = symbols.expansion(id) {
            if foreign {
                return Some(self.foreign_form(authoring, id, &[("Add use", Kind::Expand(id))]));
            }
            let collapsed = item.parent.is_some();
            let form = column![
                section(if collapsed {
                    "⌄  Collapsed graph"
                } else {
                    "⌄  Macro"
                }),
                self.name_field(),
                row![
                    action("Open body", Some(act(Act::OpenBody(id)))),
                    action("Add use", Some(act(Act::Place(Kind::Expand(id))))),
                ]
                .spacing(6)
                .wrap(),
                self.port_form(symbols, Rows::INPUTS, Some(Rows::OUTPUTS)),
            ];
            return Some(self.finish(form, id));
        }
        if let Some(form) = self.content_form(symbols, id) {
            return Some(form);
        }
        let native = self.native_form(symbols, id);
        native.or_else(|| self.import_form(authoring, id))
    }

    pub(super) fn finish<'a>(
        &'a self,
        form: iced::widget::Column<'a, Message>,
        id: SymbolId,
    ) -> Element<'a, Message> {
        form.push(self.declaration_error())
            .push(self.common_actions(id))
            .spacing(10)
            .into()
    }

    fn typed_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        id: SymbolId,
        title: &'static str,
        rows: Rows,
        nodes: &[(&'static str, Kind)],
    ) -> Element<'a, Message> {
        let mut uses = row![].spacing(6);
        for (label, kind) in nodes {
            uses = uses.push(action(label, Some(act(Act::Place(*kind)))));
        }
        let form = column![
            section(title),
            self.name_field(),
            uses.wrap(),
            self.port_form(symbols, rows, None),
        ];
        self.finish(form, id)
    }

    fn function_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        function: &'a Function,
    ) -> Element<'a, Message> {
        let symbols = authoring.symbols();
        let id = function.id;
        let inside = owner(self) == Some(id);
        let mut form = column![
            section("⌄  Function"),
            self.name_field(),
            muted("Press Enter to apply the name. Calls follow it."),
            membership(symbols, function.owner, function.visibility),
            self.deprecation_form(symbols, id),
            crate::access::check(
                "",
                function.purity == Purity::Pure,
                Some(act(Act::Purity(if function.purity == Purity::Pure {
                    Purity::Impure
                } else {
                    Purity::Pure
                }))),
                checkbox(function.purity == Purity::Pure)
                    .label("Pure: called for its result, without execution pins")
                    .on_toggle(|pure| act(Act::Purity(if pure {
                        Purity::Pure
                    } else {
                        Purity::Impure
                    })))
                    .size(14)
                    .text_size(12)
            ),
            function.owner.map(|_| standing(id, function.receiver)),
            function
                .runs_for()
                .filter(|_| function.overrides.is_none())
                .map(|_| waiting(id, function.purity)),
            function
                .runs_for()
                .filter(|_| function.overrides.is_none())
                .map(|_| opened(id, function.dispatch)),
            super::remote::form(authoring, function),
            row![
                action("Open body", Some(act(Act::OpenBody(id)))),
                action("Add call", Some(act(Act::Place(Kind::Call(id))))),
                action(
                    "Add return",
                    inside.then(|| act(Act::Place(Kind::Return(id))))
                ),
            ]
            .spacing(6)
            .wrap(),
            action(
                "+  New local variable",
                Some(act(Act::Create(NewSymbol::Local(id))))
            ),
        ];
        if function.owner.is_some() {
            let mut targets = Vec::from([Choice {
                id: None,
                label: String::from("Nothing"),
            }]);
            let offered = authoring.override_targets(id).into_iter();
            targets.extend(offered.map(|(id, label)| Choice {
                id: Some(id),
                label,
            }));
            form = form.push(chooser(
                "Overrides",
                targets,
                function.overrides,
                Act::Override,
            ));
        }
        let form = form.push(self.port_form(symbols, Rows::PARAMETERS, Some(Rows::RESULTS)));
        self.finish(form, id)
    }

    fn variable_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        variable: &'a Variable,
    ) -> Element<'a, Message> {
        let symbols = authoring.symbols();
        let ty = variable.ty();
        let default: Element<'a, Message> = match &variable.default {
            visual::graph::Literal::Boolean(value) => crate::access::check(
                "Default value",
                *value,
                Some(act(Act::Flag(!*value))),
                checkbox(*value)
                    .on_toggle(|flag| act(Act::Flag(flag)))
                    .size(14),
            ),
            _ => crate::access::field(
                "Default value",
                text_input(types::hint(ty), &self.declarations.value)
                    .on_input(|value| act(Act::Value(value)))
                    .on_submit(act(Act::CommitValue))
                    .padding([6, 8])
                    .size(12)
                    .width(190),
            ),
        };
        let place: Element<'a, Message> = match variable.scope {
            Scope::Local(function) => {
                let owner = symbols.function(function);
                let name = owner.and_then(|owner| authoring.name(owner.graph));
                super::property("Local to", name.map_or("Local", |name| name))
            }
            Scope::Member => membership(symbols, None, variable.visibility),
            Scope::Class(class) => membership(symbols, Some(class), variable.visibility),
        };
        let form = column![
            section("⌄  Variable"),
            self.name_field(),
            place,
            field(
                "Type",
                crate::access::choice(
                    "Type",
                    types::options(symbols, ty),
                    Some(types::option(symbols, ty)),
                    |choice| act(Act::Retype(choice.ty)),
                    pick_list(
                        types::options(symbols, ty),
                        Some(types::option(symbols, ty)),
                        |choice| act(Act::Retype(choice.ty))
                    )
                    .text_size(12)
                    .width(190)
                )
            ),
            field("Default", default),
        ];
        let null: Option<Element<'a, Message>> = match ty {
            visual::graph::DataType::Object(class) => {
                let offered = variable.default != visual::graph::Literal::Null(class);
                let press = offered.then(|| act(Act::Null));
                Some(field("", action("Set to null", press)))
            }
            _ => None,
        };
        let rest: [Element<'a, Message>; 5] = [
            field(
                "Access",
                crate::access::choice(
                    "Access",
                    Access::ALL.to_vec(),
                    Some(variable.access),
                    |access| act(Act::Access(access)),
                    pick_list(Access::ALL, Some(variable.access), |access| {
                        act(Act::Access(access))
                    })
                    .text_size(12)
                    .width(190),
                ),
            ),
            muted("Press Enter to apply a name or a default value."),
            self.export_form(authoring, variable),
            section("⌄  Use in the open graph"),
            row![
                action("Add Get", Some(act(Act::Place(Kind::Get(variable.id))))),
                action("Add Set", Some(act(Act::Place(Kind::Set(variable.id))))),
            ]
            .spacing(6)
            .into(),
        ];
        // A local is used only inside the function that declares it.
        let kept = !matches!(variable.scope, Scope::Local(_));
        let marked = kept.then(|| self.deprecation_form(symbols, variable.id));
        self.finish(form.extend(null).extend(marked).extend(rest), variable.id)
    }
}
