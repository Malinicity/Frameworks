//! Functions of more values than the lint `too_many_arguments` admits, which a
//! game crate is linted with: they take their parameters as one tuple, named by
//! a type alias, and what comes before them as it is.

use super::writer::Writer;
use crate::ir::{Function, Program, Stmt};

/// The most parameters the lint admits by default.
const MOST: usize = 7;

fn packed(program: &Program, function: &Function) -> bool {
    let world = usize::from(super::ability::runs_in_world(program, function));
    let own = usize::from(function.owner.is_some());
    world + own + function.params.len() > MOST
}

/// Say that the parameters of a function that calls itself are read: one it
/// only hands on to itself is the lint `only_used_in_recursion`.
pub(super) fn handed_on(
    w: &mut Writer,
    program: &Program,
    function: &Function,
    params: &[(String, String)],
) {
    let itself = |stmt: &Stmt| {
        matches!(stmt, Stmt::Call { callee, .. }
            if program.called(*callee).is_some_and(|held| std::ptr::eq(held, function)))
    };
    let mut stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    if params.is_empty() || !stmts.any(itself) {
        return;
    }
    let names: Vec<String> = params
        .iter()
        .map(|(name, _)| ["&", name.trim_start_matches("mut ")].concat())
        .collect();
    w.line(&["let _ = (", &names.join(", "), ",);"].concat());
}

/// The arguments of a call of `function`: `before` its parameters, then the
/// `values` of those.
pub(super) fn arguments(
    program: &Program,
    function: &Function,
    before: Vec<String>,
    mut values: Vec<String>,
) -> String {
    if packed(program, function) {
        values = Vec::from([["(", &values.join(", "), ")"].concat()]);
    }
    let all: Vec<String> = before.into_iter().chain(values).collect();
    all.join(", ")
}

/// `name` as a type is named: `UpperCamelCase`, numbers kept apart.
fn typed(name: &str) -> String {
    let mut out = String::new();
    for word in name.split('_').filter(|word| !word.is_empty()) {
        let digit = |held: Option<char>| held.is_some_and(|held| held.is_ascii_digit());
        if digit(out.chars().last()) && digit(word.chars().next()) {
            out.push('_');
        }
        let mut letters = word.chars();
        out.extend(letters.next().map(|held| held.to_ascii_uppercase()));
        out.push_str(letters.as_str());
    }
    out
}

/// The line that begins the function `name`, and the alias its parameters name
/// where it takes `params` (pattern and type of each) as a tuple.
pub(super) fn declared(
    program: &Program,
    (name, function): (&str, &Function),
    before: Vec<String>,
    (params, gives_back): (&[(String, String)], &str),
) -> (Option<String>, String) {
    let head = |all: Vec<String>| {
        [
            "pub fn ",
            name,
            "(",
            &all.join(", "),
            ") -> crate::support::Outcome<",
            gives_back,
            "> {",
        ]
        .concat()
    };
    if !packed(program, function) {
        let each = params.iter().map(|(name, ty)| [name, ": ", ty].concat());
        return (None, head(before.into_iter().chain(each).collect()));
    }
    let lends = params.iter().any(|(_, ty)| ty.starts_with('&'));
    let types: Vec<String> = params
        .iter()
        .map(|(_, ty)| match ty.strip_prefix('&') {
            Some(lent) => ["&'a ", lent].concat(),
            None => ty.clone(),
        })
        .collect();
    let alias = [&typed(name), "Inputs"].concat();
    let (of, taken) = if lends { ("<'a>", "<'_>") } else { ("", "") };
    let line = ["pub type ", &alias, of, " = (", &types.join(", "), ");"].concat();
    let names: Vec<&str> = params.iter().map(|(name, _)| name.as_str()).collect();
    let tuple = ["(", &names.join(", "), "): ", &alias, taken].concat();
    (
        Some(line),
        head(before.into_iter().chain([tuple]).collect()),
    )
}
