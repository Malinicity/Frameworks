//! What the inspector of the editor changes of a declaration, and the settings
//! of the document.

use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing, refused};
use super::symbols::literal;
use builder::Json;
use visual::authoring::Refactor;
use visual::document::{FormatError, read_content, read_structure};
use visual::graph::SymbolId;
use visual::semantic::{
    Access, Held, Purity, Receiver, StateTree, Structure, Timeline, Visibility,
};

fn refusal(message: &str) -> Refusal {
    Refusal::new(Code::EditRefused, message)
}

/// Why the records cannot be read, and which of them says so.
fn unread(error: FormatError, records: &[&str]) -> Refusal {
    let at = error.line.checked_sub(1);
    let found = at.and_then(|at| Some((at.to_string(), records.get(at)?)));
    let why = error.problem.message();
    match found {
        Some((at, record)) => refusal(&["records[", &at, "] `", record, "`: ", why].concat()),
        None => refusal(why),
    }
}

/// A timeline stays with its class, and the numbers it gave are not given again.
fn keeps(now: &Timeline, then: &Timeline) -> Result<(), Refusal> {
    if now.owner != then.owner {
        let why = "A timeline stays with its class; `add_symbol` makes one for another";
        return Err(refusal(why));
    }
    if then.next_track < now.next_track || then.next_key < now.next_key {
        let (tracks, keys) = (now.next_track.to_string(), now.next_key.to_string());
        let why = "`tracks=` and `keys=` do not go back: this timeline is at tracks=";
        return Err(refusal(&[why, &tracks, " keys=", &keys].concat()));
    }
    Ok(())
}

/// The value a parameter names, one of `words`.
fn word<T: Copy>(
    params: &mut Params,
    name: &str,
    words: &[(&str, T)],
) -> Result<Option<T>, Refusal> {
    let Some(held) = params.optional_text(name)? else {
        return Ok(None);
    };
    let found = words.iter().find(|(word, _)| *word == held);
    let found = found.ok_or_else(|| wrong(name, "one of the words of its schema"))?;
    Ok(Some(found.1))
}

const VISIBILITIES: [(&str, Visibility); 3] = [
    ("public", Visibility::Public),
    ("protected", Visibility::Protected),
    ("private", Visibility::Private),
];
const ACCESSES: [(&str, Access); 2] = [
    ("read_write", Access::ReadWrite),
    ("read_only", Access::ReadOnly),
];
const PURITIES: [(&str, Purity); 3] = [
    ("impure", Purity::Impure),
    ("pure", Purity::Pure),
    ("waits", Purity::Waits),
];
const RECEIVERS: [(&str, Receiver); 2] = [
    ("instance", Receiver::Instance),
    ("static", Receiver::Static),
];

/// Text, or `null` for none, when it is given.
pub(super) fn text_or_null(
    params: &mut Params,
    name: &str,
) -> Result<Option<Option<String>>, Refusal> {
    match params.take(name) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::Text(held)) => Ok(Some(Some(held))),
        Some(_) => Err(wrong(name, "text or null")),
    }
}

impl Batch<'_> {
    /// A declaration or `null`, when it is given.
    pub(super) fn optional_reference(
        &self,
        params: &mut Params,
        name: &str,
    ) -> Result<Option<Option<SymbolId>>, Refusal> {
        let held = params.take(name);
        held.map(|held| self.reference(name, held)).transpose()
    }

    pub(super) fn set_symbol(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let ty = params.optional_text("type")?;
        let ty = ty.map(|held| self.data_type(&held)).transpose()?;
        let value = params.optional_text("value")?;
        let value = value.as_deref().map(literal).transpose()?;
        let owner = self.optional_reference(&mut params, "owner")?;
        let base = self.optional_reference(&mut params, "base")?;
        let visibility = word(&mut params, "visibility", &VISIBILITIES)?;
        let access = word(&mut params, "access", &ACCESSES)?;
        let purity = word(&mut params, "purity", &PURITIES)?;
        let receiver = word(&mut params, "receiver", &RECEIVERS)?;
        let is_abstract = params.flag("abstract")?;
        let ability = params.flag("ability")?;
        let note = text_or_null(&mut params, "deprecated")?;
        params.end()?;
        let mut changes = Vec::new();
        changes.extend(ty.map(|ty| Refactor::RetypeVariable { id, ty }));
        changes.extend(value.map(|value| Refactor::SetDefault { id, value }));
        changes.extend(owner.map(|owner| Refactor::SetOwner { id, owner }));
        changes.extend(base.map(|base| Refactor::Reparent { class: id, base }));
        changes.extend(access.map(|access| Refactor::SetAccess { id, access }));
        changes.extend(purity.map(|purity| Refactor::SetPurity { id, purity }));
        changes.extend(receiver.map(|receiver| Refactor::SetReceiver { id, receiver }));
        changes.extend(is_abstract.map(|is_abstract| Refactor::SetAbstract {
            class: id,
            is_abstract,
        }));
        changes.extend(ability.map(|ability| Refactor::SetAbility { class: id, ability }));
        changes.extend(note.map(|note| Refactor::SetDeprecated {
            id,
            note: note.map(String::into_boxed_str),
        }));
        if changes.is_empty() && visibility.is_none() {
            return Err(wrong("symbol", "given with something to set"));
        }
        for change in &changes {
            self.settle(change)?;
        }
        if let Some(visibility) = visibility {
            // The inspector offers it for what a class owns, and no other.
            if self.held.symbols().membership(id).is_none() {
                return Err(refusal("Only a member of a class has a visibility"));
            }
            self.settle(&Refactor::SetVisibility { id, visibility })?;
        }
        Ok(Made::default())
    }

    pub(super) fn implement(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let class = self.declared(&mut params)?;
        let interface = self.symbol_in("interface", params.given("interface")?)?;
        let has = params.flag("has")? != Some(false);
        params.end()?;
        self.settle(&Refactor::Implement {
            class,
            interface,
            has,
        })?;
        Ok(Made::default())
    }

    pub(super) fn set_override(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let function = self.declared(&mut params)?;
        let target = self.reference("target", params.given("target")?)?;
        params.end()?;
        let held = self.held.symbols().function(function);
        if held.is_none_or(|held| held.owner.is_none()) {
            return Err(refusal("Only a function of a class overrides another"));
        }
        self.settle(&Refactor::SetOverride { function, target })?;
        Ok(Made::default())
    }

    /// How a class starts a variable it inherits; `null` leaves it as declared.
    pub(super) fn set_start(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let class = self.declared(&mut params)?;
        let member = self.symbol_in("member", params.given("member")?)?;
        let value = text_or_null(&mut params, "value")
            .map_err(|_| wrong("value", "text such as \"f64 10\", or null"))?;
        let value = value.ok_or_else(|| wrong("value", "given, as text or null"))?;
        let value = value.as_deref().map(literal).transpose()?;
        params.end()?;
        self.settle(&Refactor::SetStart {
            class,
            member,
            value,
        })?;
        Ok(Made::default())
    }

    /// What the document states about itself.
    pub(super) fn configure(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let library = text_or_null(&mut params, "library")?;
        let tool = params.flag("tool")?;
        let excluded = params.flag("excluded")?;
        params.end()?;
        let mut settings = self.held.symbols().settings.clone();
        if let Some(library) = library {
            let named = library.as_deref().map(str::trim);
            settings.library = named.filter(|name| !name.is_empty()).map(Box::from);
        }
        if let Some(tool) = tool {
            settings.tool = tool;
        }
        if let Some(excluded) = excluded {
            settings.excluded = excluded;
        }
        self.settle(&Refactor::Configure(settings))?;
        Ok(Made::default())
    }

    /// Copy a declaration, or a graph together with what it is the body of.
    pub(super) fn duplicate(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let symbol = params.take("symbol");
        let graph = params.take("graph");
        params.end()?;
        let id = match (symbol, graph) {
            (Some(symbol), None) => self.symbol_in("symbol", symbol)?,
            (None, Some(graph)) => {
                let graph = self.graph_named(graph)?;
                let copy = self.held.duplicate_graph(graph).map_err(refused)?;
                return Ok(Made {
                    graph: Some(copy),
                    ..Made::default()
                });
            }
            _ => return Err(wrong("symbol", "given alone, or else `graph`")),
        };
        if !self.held.symbols().declares(id) {
            return Err(missing("declaration"));
        }
        let symbols = self.held.symbols();
        let refactor = if symbols.function(id).is_some() {
            Refactor::DuplicateFunction(id)
        } else if symbols.variable(id).is_some() {
            Refactor::DuplicateVariable(id)
        } else {
            Refactor::Duplicate(id)
        };
        let outcome = self.refactor(&refactor)?;
        Ok(Made {
            graph: outcome.graph,
            symbol: outcome.symbol,
            ..Made::default()
        })
    }

    /// Give what a document holds as data what `records` state, written as
    /// `describe_symbol` answers them.
    pub(super) fn set_content(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let records = params.list("records")?;
        params.end()?;
        let lines = records.iter().map(Json::text).collect::<Option<Vec<_>>>();
        let lines = lines.ok_or_else(|| wrong("records", "a list of text"))?;
        let another = "The records are of another declaration; a rename has an edit of its own";
        if let Some(current) = self.held.symbols().structure(id) {
            let stated = read_structure(&lines.join("\n"));
            let stated = stated.map_err(|error| unread(error, &lines))?;
            if stated.id != id || stated.name != current.name {
                return Err(refusal(another));
            }
            let made = self.set_fields(id, stated.fields.clone())?;
            self.link_fields(id, &stated)?;
            return Ok(made);
        }
        let content = read_content(&lines.join("\n")).map_err(|error| unread(error, &lines))?;
        let current = self.held.symbols().content(id);
        let current = current.ok_or_else(|| missing("content"))?;
        if content.id != id || content.name != current.name {
            return Err(refusal(another));
        }
        if let (Some(now), Some(then)) = (current.timeline(), content.timeline()) {
            keeps(now, then)?;
        }
        // A number stored beside the tables would go on naming a row by where it stood.
        if content.what.numbers_anew(&current.what) {
            let why = "A dialogue or a state tree refers to a row by its name, not by a number";
            return Err(refusal(why));
        }
        let what = Box::new(content.what);
        self.settle(&Refactor::SetContent { id, what })?;
        Ok(Made::default())
    }

    /// Which structure's table the field `field` names rows of; `null` for none.
    pub(super) fn set_row_link(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let field = self.symbol_in("field", params.given("field")?)?;
        let of = self.reference("rows", params.given("rows")?)?;
        params.end()?;
        self.settle(&Refactor::SetRowLink { id, field, of })?;
        Ok(Made::default())
    }

    /// Give the fields of `id` the rows the records say they name, each field
    /// found by its name.
    fn link_fields(&mut self, id: SymbolId, stated: &Structure) -> Result<(), Refusal> {
        let symbols = self.held.symbols();
        let current = symbols.structure(id).ok_or_else(|| missing("structure"))?;
        let fields = current.fields.iter();
        let wanted: Vec<_> = fields
            .filter_map(|held| {
                let mut said = stated.fields.iter();
                let said = said.find(|field| field.name == held.name)?;
                let of = stated.linked(said.id);
                (current.linked(held.id) != of).then_some((held.id, of))
            })
            .collect();
        for (field, of) in wanted {
            self.settle(&Refactor::SetRowLink { id, field, of })?;
        }
        Ok(())
    }

    /// Take a state of a tree away with what is under it, as the panel does: the states
    /// that stay are numbered anew, and a rule that led there stays and says so.
    pub(super) fn remove_state(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let name = params.text("state")?;
        params.end()?;
        let mut tree = self.state_tree(id)?;
        let mut named = tree.states.iter().enumerate();
        let mut named = named.by_ref().filter(|(_, held)| *held.name == *name);
        let at = named.next().ok_or_else(|| missing("state"))?.0;
        if named.next().is_some() {
            return Err(refusal("Two states of the tree have that name"));
        }
        if !tree.remove(at) {
            return Err(refusal("The root state stays"));
        }
        self.put_tree(id, tree)
    }

    /// Take a variable of a tree away, as the panel does. What read or wrote it stays and
    /// says it is gone.
    pub(super) fn remove_tree_variable(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let name = params.text("variable")?;
        params.end()?;
        let mut tree = self.state_tree(id)?;
        let at = tree.variables.iter().position(|held| *held.name == *name);
        let at = at.ok_or_else(|| missing("variable"))?;
        tree.remove_variable(at);
        self.put_tree(id, tree)
    }

    fn state_tree(&self, id: SymbolId) -> Result<StateTree, Refusal> {
        match self.held.symbols().content(id).map(|held| &held.what) {
            Some(Held::StateTree(tree)) => Ok(tree.clone()),
            _ => Err(missing("state tree")),
        }
    }

    fn put_tree(&mut self, id: SymbolId, tree: StateTree) -> Result<Made, Refusal> {
        let what = Box::new(Held::StateTree(tree));
        self.settle(&Refactor::SetContent { id, what })?;
        Ok(Made::default())
    }
}
