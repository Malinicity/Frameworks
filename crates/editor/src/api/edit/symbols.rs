//! Declaring, naming and removing what a document declares, by the same
//! refactors the editor commits.

use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing, refused};
use visual::authoring::{Inherited, PortDraft, Refactor};
use visual::document::{GraphId, decode, read_literal, read_type};
use visual::graph::{DataType, Literal, SymbolId};
use visual::semantic::Scope;

fn refusal(message: &str) -> Refusal {
    Refusal::new(Code::EditRefused, message)
}

/// What one refactor left out of its outcome.
fn made(held: Option<SymbolId>) -> Result<SymbolId, Refusal> {
    held.ok_or_else(|| refusal("Nothing was declared"))
}

pub(super) fn literal(held: &str) -> Result<Literal, Refusal> {
    let form = "a value as an answer states it, such as \"f64 10\", \"i64 3\" or \"bool true\"";
    read_literal(held).ok_or_else(|| wrong("value", form))
}

impl Batch<'_> {
    /// The data type a word names, which the document has to declare.
    pub(super) fn data_type(&self, held: &str) -> Result<DataType, Refusal> {
        let word = self.word(held)?;
        let read = read_type(&word);
        let read = read.ok_or_else(|| wrong("type", "the word of a data type"))?;
        if self.held.symbols().declares_type(read) {
            Ok(read)
        } else {
            Err(missing("type"))
        }
    }

    /// Call the body `graph` of a function or a macro `name`, which keeps the
    /// class that owns it in front.
    fn name_body(
        &mut self,
        graph: GraphId,
        owner: Option<SymbolId>,
        name: &str,
    ) -> Result<(), Refusal> {
        let class = match owner {
            Some(owner) => {
                let class = self.held.symbols().class(owner);
                let class = class.ok_or_else(|| missing("class"))?;
                [&*class.name, ".", name].concat()
            }
            None => String::from(name),
        };
        if self.held.name(graph) == Some(&class) {
            return Ok(());
        }
        self.held.rename_graph(graph, &class).map_err(refused)
    }

    /// The name a declaration has, when its body does not give it one.
    fn name_of(&self, id: SymbolId) -> Option<&str> {
        let symbols = self.held.symbols();
        let variable = symbols.variable(id).map(|held| &*held.name);
        let class = || symbols.class(id).map(|held| &*held.name);
        let signal = || symbols.signal(id).map(|held| &*held.name);
        let structure = || symbols.structure(id).map(|held| &*held.name);
        let enumeration = || symbols.enumeration(id).map(|held| &*held.name);
        let content = || symbols.content(id).map(|held| &*held.name);
        let native = || symbols.native_member(id).map(|(_, held)| &*held.name);
        variable
            .or_else(class)
            .or_else(signal)
            .or_else(structure)
            .or_else(enumeration)
            .or_else(content)
            .or_else(native)
    }

    /// Give `id` a name through the refactor of its sort. A rename takes
    /// nothing away: what would is not committed.
    pub(super) fn name_symbol(&mut self, id: SymbolId, name: &str) -> Result<(), Refusal> {
        let symbols = self.held.symbols();
        if let Some(function) = symbols.function(id) {
            let (graph, owner) = (function.graph, function.owner);
            return self.name_body(graph, owner, name);
        }
        if let Some(held) = symbols.expansion(id) {
            let graph = held.graph;
            return self.name_body(graph, None, name);
        }
        if self.name_of(id) == Some(name) {
            return Ok(());
        }
        let name = String::from(name);
        let refactor = if symbols.variable(id).is_some() {
            Refactor::RenameVariable { id, name }
        } else {
            Refactor::Rename { id, name }
        };
        let plan = self.held.plan(&refactor);
        let plan = plan.map_err(|error| self.refused_for(&refactor, error))?;
        if plan.impact().is_destructive() {
            return Err(refusal(
                "The rename would take away something that is no longer declared",
            ));
        }
        self.held.commit(plan).map(drop).map_err(refused)
    }

    /// Make what `refactor` declares, and give it `name` if one is asked for.
    fn named(&mut self, refactor: &Refactor, name: Option<&str>) -> Result<Made, Refusal> {
        let outcome = self.refactor(refactor)?;
        let id = made(outcome.symbol)?;
        if let Some(name) = name {
            self.name_symbol(id, name)?;
        }
        Ok(Made {
            graph: outcome.graph,
            symbol: Some(id),
            ..Made::default()
        })
    }

    /// A variable of the document is a constant, as the editor makes it: no
    /// instance owns what belongs to the document.
    fn variable(
        &mut self,
        name: Option<&str>,
        owner: Option<SymbolId>,
        ty: Option<DataType>,
        value: Option<Literal>,
    ) -> Result<Made, Refusal> {
        let ty = ty.ok_or_else(|| wrong("type", "given for a variable"))?;
        let symbols = self.held.symbols();
        let scoped = |scope| Refactor::CreateVariable { scope, ty };
        let refactor = match owner {
            None => Refactor::CreateConstant(ty),
            Some(owner) if symbols.class(owner).is_some() => scoped(Scope::Class(owner)),
            Some(owner) if symbols.function(owner).is_some() => scoped(Scope::Local(owner)),
            Some(_) => return Err(missing("class or function")),
        };
        let held = self.named(&refactor, name)?;
        if let (Some(id), Some(value)) = (held.symbol, value) {
            self.settle(&Refactor::SetDefault { id, value })?;
        }
        Ok(held)
    }

    pub(super) fn add_symbol(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let sort = params.text("sort")?;
        let name = params.optional_text("name")?;
        let owner = params.take("owner");
        let owner = owner.map(|held| self.symbol_in("owner", held));
        let owner = owner.transpose()?;
        let ty = params.optional_text("type")?;
        let ty = ty.map(|held| self.data_type(&held)).transpose()?;
        let value = params.optional_text("value")?;
        let value = value.as_deref().map(literal).transpose()?;
        let overrides = params.take("overrides");
        let overrides = overrides.map(|held| self.symbol_in("overrides", held));
        let overrides = overrides.transpose()?;
        params.end()?;
        if let Some(target) = overrides {
            let (("function", Some(class)), None, None, None) =
                ((sort.as_str(), owner), name, ty, value)
            else {
                let why = "given with a function and its class in `owner`, and nothing else";
                return Err(wrong("overrides", why));
            };
            // It takes the name and the signature of what it replaces.
            let inherited = Inherited::Known(target);
            return self.named(&Refactor::Override { class, inherited }, None);
        }
        if sort == "variable" {
            return self.variable(name.as_deref(), owner, ty, value);
        }
        if sort == "field" {
            let why = "a sort of declaration: a field is given with `set_signature` on its \
                       structure, whose `inputs` list every field it is to have, as \
                       `{\"name\":\"count\",\"type\":\"i64\"}`";
            return Err(wrong("sort", why));
        }
        if ty.is_some() || value.is_some() {
            return Err(wrong("sort", "variable to take `type` or `value`"));
        }
        let refactor = match (sort.as_str(), owner) {
            ("function", None) => Refactor::CreateFunction,
            ("function", Some(class)) => Refactor::CreateMethod(class),
            ("signal", None) => {
                return Err(refusal("A signal belongs to a class: name it in `owner`"));
            }
            ("signal", owner) => Refactor::CreateSignal { owner },
            ("table", Some(of)) => Refactor::CreateTable(of),
            ("table", None) => {
                return Err(refusal(
                    "A table lists rows of a structure: name it in `owner`",
                ));
            }
            ("timeline", Some(class)) => Refactor::CreateTimeline(class),
            ("stated", Some(class)) => Refactor::Declare(class),
            ("construction", Some(class)) if name.is_none() => Refactor::Construct(class),
            ("class", None) => Refactor::CreateClass,
            ("interface", None) => Refactor::CreateInterface,
            ("structure", None) => Refactor::CreateStructure,
            ("enumeration", None) => Refactor::CreateEnumeration,
            ("macro", None) => Refactor::CreateMacro,
            ("dialogue", None) => Refactor::CreateDialogue,
            ("state_tree", None) => Refactor::CreateStateTree,
            ("query", None) => Refactor::CreateQuery,
            ("widget", None) => Refactor::CreateWidget,
            ("animation", None) => Refactor::CreateAnimation,
            // These make several tables at once: a name would take only one of them.
            ("items", None) if name.is_none() => Refactor::CreateItems,
            ("quests", None) if name.is_none() => Refactor::CreateQuests,
            ("rules", None) if name.is_none() => Refactor::CreateRules,
            ("host", None) if name.is_none() => Refactor::CreateHost,
            _ => {
                let why = "a sort of declaration, with the `owner` and `name` it takes";
                return Err(wrong("sort", why));
            }
        };
        self.named(&refactor, name.as_deref())
    }

    pub(super) fn declared(&self, params: &mut Params) -> Result<SymbolId, Refusal> {
        let id = self.symbol_in("symbol", params.given("symbol")?)?;
        if self.held.symbols().declares(id) {
            Ok(id)
        } else {
            Err(missing("declaration"))
        }
    }

    pub(super) fn rename(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let name = params.text("name")?;
        params.end()?;
        self.name_symbol(id, &name)?;
        Ok(Made::default())
    }

    pub(super) fn remove_symbol(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        params.end()?;
        let symbols = self.held.symbols();
        let mut structures = symbols.structures.iter();
        let holder = structures.find(|held| held.fields.iter().any(|field| field.id == id));
        let refactor = if let Some(structure) = holder {
            // A field is a part of its structure, which goes on with the others.
            let kept = structure.fields.iter().filter(|field| field.id != id);
            let fields = kept.map(|field| PortDraft {
                id: Some(field.id),
                name: String::from(&*field.name),
                default: field.default.clone(),
            });
            Refactor::SetFields {
                id: structure.id,
                fields: fields.collect(),
            }
        } else if symbols.function(id).is_some() {
            Refactor::DeleteFunction(id)
        } else if symbols.variable(id).is_some() {
            Refactor::DeleteVariable(id)
        } else {
            Refactor::Delete(id)
        };
        self.refactor(&refactor)?;
        Ok(Made::default())
    }

    /// Make the document equal to an earlier text of itself, which is how a
    /// receipt undoes.
    pub(super) fn restore(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let held = params.text("document")?;
        params.end()?;
        let data = decode(&held).map_err(|error| refusal(error.problem.message()))?;
        self.adopt(data)?;
        self.restored = true;
        Ok(Made::default())
    }
}
