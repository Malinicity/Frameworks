//! The functions of a build of tools that can be run, and what each asks its user for.

use super::names::ident;
use crate::Input;
use crate::ir::{Function, Program, Qual, Ty, Variant};
use visual::graph::Literal;
use visual::semantic::Holding;

/// A static function that gives nothing and takes only what a form can ask for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tool {
    pub class: String,
    pub function: String,
    pub params: Vec<ToolParam>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolParam {
    /// What its author called it.
    pub name: String,
    pub kind: ParamKind,
    /// What the form begins with, as it would be written in it.
    pub default: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParamKind {
    Bool,
    Int,
    Float,
    Text,
    /// A resource of the project of this class of the engine: loaded, or only named when
    /// `stored`.
    Asset {
        class: String,
        stored: bool,
    },
}

/// A function of a library or a static one of a class that is no tool, and why.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeftOut {
    pub class: String,
    pub function: String,
    pub why: String,
}

const RESULTS: &str = "it gives a result, and a tool gives none";
const UNREAD: &str = "its parameters are not the ones it declares";
const ASKED: &str = ", and a form asks only for a bool, int, float, string or resource";

/// The class of the engine `id` is, when it is one of resources.
fn resource(program: &Program, id: Qual) -> Option<String> {
    let native = program.native(id)?;
    let is = |name: &String| name == "Resource";
    let held = is(&native.name) || native.lineage.iter().any(is);
    held.then(|| native.name.clone())
}

fn kind(program: &Program, ty: &Ty) -> Option<ParamKind> {
    let asset = |id, stored| {
        let class = resource(program, id)?;
        Some(ParamKind::Asset { class, stored })
    };
    match ty {
        Ty::Bool => Some(ParamKind::Bool),
        Ty::Int => Some(ParamKind::Int),
        Ty::Float => Some(ParamKind::Float),
        Ty::Text => Some(ParamKind::Text),
        Ty::Object(id, Holding::Counted) => asset(*id, false),
        Ty::Stored(id) => asset(*id, true),
        _ => None,
    }
}

fn written(value: &Literal) -> String {
    match value {
        Literal::Boolean(held) => held.to_string(),
        Literal::Integer(held) => held.to_string(),
        Literal::Float(held) => held.get().to_string(),
        Literal::Text(held) => String::from(&**held),
        Literal::Stored { path, .. } => String::from(&**path),
        _ => String::new(),
    }
}

/// The parameters of `function` as its author declared them, or why one cannot be asked for.
fn params(
    input: &Input<'_>,
    program: &Program,
    function: &Function,
) -> Result<Vec<ToolParam>, String> {
    let unread = || String::from(UNREAD);
    let mut documents = input.documents();
    let document = documents.find(|held| held.id().number() == function.id.document);
    let symbols = document.ok_or_else(unread)?.symbols();
    let mut declared = symbols.functions.iter();
    let declared = declared.find(|held| held.id == function.id.id);
    let declared = declared.ok_or_else(unread)?;
    if declared.inputs.len() != function.params.len() {
        return Err(unread());
    }
    let held = declared.inputs.iter().zip(&function.params);
    held.map(|(port, local)| {
        let local = function.local(*local).ok_or_else(unread)?;
        let kind = kind(program, &local.ty).ok_or_else(|| {
            let ty = symbols.type_name(port.ty());
            ["its parameter `", &port.name, "` is a ", &ty, ASKED].concat()
        })?;
        Ok(ToolParam {
            name: String::from(&*port.name),
            kind,
            default: written(&port.default),
        })
    })
    .collect()
}

/// The functions of the libraries and the static ones of the classes, in the order of the
/// library: those that are tools, and those that cannot be.
pub(crate) fn offered(input: &Input<'_>, program: &Program) -> (Vec<Tool>, Vec<LeftOut>) {
    let plain = |held: &&Function| held.variant == Variant::Plain && held.owner.is_none();
    let mut found: Vec<Tool> = Vec::new();
    let mut left: Vec<LeftOut> = Vec::new();
    let mut add = |class: &str, function: &Function| {
        let name = ident(&function.name);
        let known = |held: &Tool| held.class == class && held.function == name;
        let refused = |held: &LeftOut| held.class == class && held.function == name;
        if found.iter().any(known) || left.iter().any(refused) {
            return;
        }
        let asked = if function.results.is_empty() {
            params(input, program, function)
        } else {
            Err(String::from(RESULTS))
        };
        let class = String::from(class);
        match asked {
            Ok(params) => found.push(Tool {
                class,
                function: name,
                params,
            }),
            Err(why) => left.push(LeftOut {
                class,
                function: name,
                why,
            }),
        }
    };
    for library in &program.libraries {
        let own = program
            .functions
            .iter()
            .filter(plain)
            .filter(|held| held.id.document == library.document && held.from.is_none());
        for function in own {
            add(&library.name, function);
        }
    }
    for class in program.built() {
        let own =
            program.functions.iter().filter(plain).filter(|held| {
                held.is_static_of(class.id) && !held.replaced && held.hook.is_none()
            });
        for function in own {
            add(&ident(&class.name), function);
        }
    }
    (found, left)
}
