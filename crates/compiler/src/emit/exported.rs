//! The members of a class that Godot shows: what it is told of each, and the
//! two methods it reads and writes one through.
//!
//! The member itself keeps the type of the program. What Godot hands in is
//! checked like any value that crosses, and one that is refused leaves the
//! member as it was.

use super::contract::{Auxiliary, BoundaryType, boundary};
use super::cross::{Cross, Edge};
use super::facade::{Given, called};
use super::imports::Need;
use super::names::{Names, plain};
use super::writer::Writer;
use crate::ir::{Class, Const, Member, Program, Qual, Shown, Ty};
use crate::refusal::Refusal;
use visual::semantic::{Hint, Layers, Passing, Range};

/// A hint as Godot knows it: its number, its name in the binding, and what
/// it says.
pub(super) struct Told {
    pub number: u8,
    name: &'static str,
    pub text: String,
}

/// The members of `class` that Godot shows, with the place of each.
pub(super) fn shown(class: &Class) -> impl Iterator<Item = (usize, &Member, &Shown)> {
    let held = class.members.iter();
    let held = held.filter_map(|member| Some((member, member.shown.as_ref()?)));
    held.enumerate()
        .map(|(at, (member, shown))| (at, member, shown))
}

const SCENES: &str = "*.tscn,*.scn";
const RESOURCES: &str = "*.tres,*.res";

fn field(at: usize) -> String {
    ["exposed_", &at.to_string()].concat()
}

fn range(held: &Range) -> String {
    let numbers = [held.min, held.max, held.step].map(|number| number.get().to_string());
    let mut text = numbers.join(",");
    for (open, word) in [(held.below, ",or_less"), (held.above, ",or_greater")] {
        if open {
            text.push_str(word);
        }
    }
    if !held.suffix.is_empty() {
        text.push_str(",suffix:");
        text.push_str(&held.suffix);
    }
    text
}

fn cases(program: &Program, id: Qual) -> Option<String> {
    let held = program.enumeration(id)?.cases.iter();
    let each = held.map(|case| [case.name.as_str(), ":", &case.discriminant.to_string()].concat());
    Some(each.collect::<Vec<_>>().join(","))
}

/// What Godot is told of one value of type `ty`, where its type alone does
/// not say it.
fn of_value(program: &Program, hint: &Hint, ty: &Ty) -> Option<Told> {
    let told = |number, name, text: &str| {
        Some(Told {
            number,
            name,
            text: String::from(text),
        })
    };
    match hint {
        Hint::None => match ty {
            Ty::Enum(id) => told(2, "ENUM", &cases(program, *id)?),
            Ty::Object(class, _) => {
                // Godot knows none of what several classes share but the class
                // of the engine, so it is told which ones it may be.
                let held = program
                    .class(*class)
                    .filter(|held| held.among != [held.id])?;
                let among = held.among.iter().filter_map(|id| program.class(*id));
                let names: Vec<&str> = among.map(|held| held.name.as_str()).collect();
                let of = |name: &str| held.engine.iter().any(|held| held == name);
                if of("Node") {
                    told(34, "NODE_TYPE", &names.join(","))
                } else if of("Resource") {
                    told(17, "RESOURCE_TYPE", &names.join(","))
                } else {
                    None
                }
            }
            // A file of the project, which Godot keeps by its identity.
            Ty::Stored(class) => {
                let own = program.class(*class).map(|held| &held.engine);
                let native = program.native(*class).map(|held| &held.lineage);
                let mut lineage = own.or(native).into_iter().flatten();
                let is_scene = lineage.any(|name| name == "Node")
                    || program
                        .native(*class)
                        .is_some_and(|held| held.name == "Node");
                told(13, "FILE", if is_scene { SCENES } else { RESOURCES })
            }
            _ => None,
        },
        Hint::Range(held) => told(1, "RANGE", &range(held)),
        Hint::Multiline => told(18, "MULTILINE_TEXT", ""),
        Hint::File(filter) => told(13, "FILE", filter),
        Hint::Folder => told(14, "DIR", ""),
        Hint::Layers(layers) => match layers {
            Layers::Render2d => told(7, "LAYERS_2D_RENDER", ""),
            Layers::Physics2d => told(8, "LAYERS_2D_PHYSICS", ""),
            Layers::Navigation2d => told(9, "LAYERS_2D_NAVIGATION", ""),
            Layers::Render3d => told(10, "LAYERS_3D_RENDER", ""),
            Layers::Physics3d => told(11, "LAYERS_3D_PHYSICS", ""),
            Layers::Navigation3d => told(12, "LAYERS_3D_NAVIGATION", ""),
        },
        Hint::Flags(names) => told(6, "FLAGS", &names.join(",")),
        Hint::Easing => told(4, "EXP_EASING", ""),
    }
}

/// What Godot is told of `member`, a list speaking for each of its items.
pub(super) fn told(program: &Program, member: &Member, shown: &Shown) -> Option<Told> {
    let Ty::List(of) = &member.ty else {
        return of_value(program, &shown.hint, &member.ty);
    };
    let held = of_value(program, &shown.hint, of)?;
    // The type Godot holds each item as: a node or a resource declared as a
    // number would not be kept by it.
    let number = match **of {
        Ty::Float => "3",
        Ty::Stored(_) => "4",
        Ty::Object(..) => "24",
        _ => "2",
    };
    Some(Told {
        number: 23,
        name: "TYPE_STRING",
        text: [number, "/", &held.number.to_string(), ":", &held.text].concat(),
    })
}

fn natural(names: &Names<'_>, ty: &Ty) -> String {
    cross(names).spelled((ty, Passing::Natural))
}

/// The properties, among the fields of the class. Returns how each starts,
/// for a class whose beginning is written out.
pub(super) fn fields(w: &mut Writer, (program, names, _): Given<'_>, class: &Class) -> Vec<String> {
    let mut starts = Vec::new();
    let (mut group, mut subgroup) = (None, None);
    for (at, member, held) in shown(class) {
        if held.group != group {
            let name = held.group.as_deref().map_or("", |name| name);
            w.block(&["#[export_group(name = ", &quoted(name), ")]"].concat());
            subgroup = None;
        }
        if held.subgroup != subgroup {
            let name = held.subgroup.as_deref().map_or("", |name| name);
            w.block(&["#[export_subgroup(name = ", &quoted(name), ")]"].concat());
        }
        (group, subgroup) = (held.group.clone(), held.subgroup.clone());
        let (read, write) = (Auxiliary::Read(at, member), Auxiliary::Write(at, member));
        let told = match told(program, member, held) {
            Some(told) => {
                let text = quoted(&told.text);
                [", hint = ", told.name, ", hint_string = ", &text].concat()
            }
            None => String::new(),
        };
        w.block("#[export]");
        let marks = [
            "#[var(get = ",
            &read.name(),
            ", set = ",
            &write.name(),
            ", rename = ",
            &plain(&held.name),
            &told,
            ")]",
        ];
        w.block(&marks.concat());
        let ty = natural(names, &member.ty);
        let line = [
            "pub ",
            &field(at),
            ": godot::register::property::PhantomVar<",
            &ty,
            ">,",
        ];
        w.line(&line.concat());
        starts.push([&field(at), ": Default::default(),"].concat());
    }
    starts
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for held in text.chars() {
        out.extend(held.escape_default());
    }
    out.push('"');
    out
}

/// The method of the class that the author wrote to serve a property.
fn served((program, names, _): Given<'_>, (id, class): (Qual, &Class)) -> Result<String, Refusal> {
    let found = program.function(id, Some(class.id));
    let found = found.ok_or(Refusal::internal("an accessor without a function"))?;
    let [_, rust] = called(names, found);
    Ok(["Self::", &rust].concat())
}

/// The methods Godot reads and writes the properties of `class` through.
pub(super) fn accessors(w: &mut Writer, given: Given<'_>, class: &Class) -> Result<(), Refusal> {
    for (at, member, held) in shown(class) {
        let ty = natural(given.1, &member.ty);
        let read = Auxiliary::Read(at, member).name();
        w.block("#[func]");
        w.open(&["fn ", &read, "(&self) -> ", &ty, " {"].concat());
        match held.get {
            Some(id) => w.line(&[&served(given, (id, class))?, "(self.to_gd())"].concat()),
            None => reads(w, given, class, (member, held)),
        }
        w.close("}");
        let write = Auxiliary::Write(at, member).name();
        w.block("#[func]");
        w.open(&["fn ", &write, "(&mut self, given: ", &ty, ") {"].concat());
        match held.set {
            Some(id) => {
                // The method borrows the instance itself while this waits.
                w.line("let own = self.base_mut();");
                w.line("let this = own.clone().cast::<Self>();");
                w.line(&[&served(given, (id, class))?, "(this, given);"].concat());
            }
            None => writes(w, given, class, (member, held)),
        }
        w.close("}");
    }
    Ok(())
}

const fn cross<'n>(names: &'n Names<'n>) -> Cross<'n> {
    Cross {
        names,
        edge: Edge::Own,
        site: "0",
    }
}

fn place(class: &Class, held: &Shown) -> String {
    quoted(&[&class.name, ".", &held.name].concat())
}

fn reads(
    w: &mut Writer,
    (_, names, _): Given<'_>,
    class: &Class,
    (member, held): (&Member, &Shown),
) {
    let (cross, passed) = (cross(names), (&member.ty, Passing::Natural));
    w.require(Need::Support);
    let copy = if member.ty.is_plain() {
        ";"
    } else {
        ".clone();"
    };
    w.open("let done = support::attempt(|| {");
    w.line(
        &[
            "let value = self.",
            &names.member(class.id, member.id),
            copy,
        ]
        .concat(),
    );
    w.line(&super::cross::done(&cross.value(passed, "value")));
    w.close("});");
    w.open("match done {");
    w.line("Ok(out) => out,");
    w.open("Err(fault) => {");
    w.line(&["support::refuse_for(", &place(class, held), ", fault);"].concat());
    w.line(cross.absent(passed));
    w.close("}");
    w.close("}");
}

fn writes(
    w: &mut Writer,
    (_, names, _): Given<'_>,
    class: &Class,
    (member, held): (&Member, &Shown),
) {
    w.require(Need::Support);
    let taken = cross(names).taken((&member.ty, Passing::Natural), "given");
    let taken = super::cross::done(&taken);
    w.line(&["let done = support::attempt(|| ", &taken, ");"].concat());
    w.open("match done {");
    w.line(
        &[
            "Ok(value) => self.",
            &names.member(class.id, member.id),
            " = value,",
        ]
        .concat(),
    );
    w.line(
        &[
            "Err(fault) => support::refuse_for(",
            &place(class, held),
            ", fault),",
        ]
        .concat(),
    );
    w.close("}");
}

/// What Godot answers for the default of `member`, as its own text, where
/// the program can say it.
pub(super) fn default(program: &Program, member: &Member) -> String {
    match &member.init {
        Const::Int(value) => value.to_string(),
        Const::Bool(value) => value.to_string(),
        Const::Float(value) => {
            let mut text = value.to_string();
            if !text.contains('.') {
                text.push_str(".0");
            }
            text
        }
        Const::Case(of, case) => {
            let held = program.enumeration(*of);
            let case = held.and_then(|held| held.cases.iter().find(|held| held.id == *case));
            case.map_or_else(String::new, |case| case.discriminant.to_string())
        }
        Const::Text(text)
            if text
                .chars()
                .all(|held| held.is_alphanumeric() || held == ' ') =>
        {
            ["\"", text, "\""].concat()
        }
        _ => String::new(),
    }
}

/// The engine's view of the type of `member`.
pub(super) const fn seen(member: &Member) -> BoundaryType {
    boundary(&member.ty)
}
