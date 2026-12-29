//! Uses of the support code that does the frequent jobs of a game.

use super::contract::Auxiliary;
use super::cross::{Cross, Edge};
use super::imports::Need;
use super::stmt::Cx;
use super::writer::Writer;
use crate::aid::Aid;
use crate::ir::{Atom, LocalId, Program, Qual, Stmt};
use crate::live::Set;
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::semantic::{Command, Holding, Passing, TrackSort};

/// Most arguments the support code takes one by one.
const MOST: usize = 4;

/// Whether the program does `what` about `of`.
pub(super) fn uses(program: &Program, of: Qual, what: Aid) -> bool {
    let blocks = program.functions.iter().flat_map(|held| &held.blocks);
    let mut stmts = blocks.flat_map(|block| &block.stmts);
    stmts.any(|stmt| {
        matches!(stmt, Stmt::Serve { what: held, class, .. }
            if *held == what && *class == Some(of))
    })
}

/// A use of a table or of a timeline of the instance.
fn content(
    w: &mut Writer,
    cx: &Cx<'_>,
    (what, of, dsts): (Aid, Qual, &[Option<LocalId>]),
    (atoms, live, site): (&[Atom], &Set, SiteId),
) -> Result<(), Refusal> {
    let targets: Vec<String> = dsts.iter().map(|dst| cx.target(*dst, live)).collect();
    let targets = targets.join(", ");
    let (shape, player) = (cx.names.timeline(of), cx.names.player(of));
    let shape = ["crate::contents::", &shape].concat();
    let object = |atoms| {
        let owner = cx.function.owner;
        let owner = owner.ok_or(Refusal::internal("a timeline without an object"))?;
        Ok::<_, Refusal>(cx.object(owner, atoms, site.number()))
    };
    let line = match what {
        Aid::Row => {
            let (name, table) = (cx.borrow(atoms, 0), cx.names.table(of));
            [
                "(",
                &targets,
                ") = crate::contents::",
                &table,
                "(",
                &name,
                ");",
            ]
            .concat()
        }
        Aid::Rows => {
            let table = cx.names.table(of);
            [&targets, " = crate::contents::", &table, "_names();"].concat()
        }
        Aid::Time => {
            let object = object(atoms)?;
            let at = ["object.bind().", &player, ".at() };"].concat();
            [&targets, " = { let object = ", &object, "; ", &at].concat()
        }
        Aid::Sample(sort, id) => {
            let held = cx.program.timeline(of);
            let tracks = held.map_or(&[][..], |held| &held.held.tracks);
            let place = tracks.iter().position(|track| track.id == id);
            let place = place.ok_or(Refusal::internal("a track that is gone"))?;
            let kind = match sort {
                TrackSort::Float => ".float(",
                TrackSort::Plane => ".plane(",
                TrackSort::Solid => ".solid(",
                TrackSort::Color => ".color(",
                TrackSort::Event => return Err(Refusal::internal("an event without a value")),
            };
            let object = object(atoms)?;
            let at = ["object.bind().", &player, ".at()"].concat();
            let read = [&shape, kind, &place.to_string(), ", ", &at, ") };"].concat();
            [&targets, " = { let object = ", &object, "; ", &read].concat()
        }
        Aid::Steer(command) => {
            let order = match command {
                Command::Play => "Play",
                Command::PlayFromStart => "PlayFromStart",
                Command::Reverse => "Reverse",
                Command::ReverseFromEnd => "ReverseFromEnd",
                Command::Stop => "Stop",
                Command::SetTime => "SetTime",
                Command::SetRate => "SetRate",
            };
            let amount = atoms
                .get(1)
                .map_or_else(|| String::from("0.0"), |held| cx.seen(*held));
            let object = object(atoms)?;
            [
                "{ let mut object = ",
                &object,
                "; object.bind_mut().",
                &player,
                ".steer(&",
                &shape,
                ", support::Order::",
                order,
                ", ",
                &amount,
                ", ",
                &site.number().to_string(),
                ")?; }",
            ]
            .concat()
        }
        _ => return Err(Refusal::internal("a use of no table or timeline")),
    };
    w.site_line(site, &line);
    Ok(())
}

pub(super) fn write(
    w: &mut Writer,
    cx: &Cx<'_>,
    (what, class, dsts): (Aid, Option<Qual>, &[Option<LocalId>]),
    (atoms, live, site): (&[Atom], &Set, SiteId),
) -> Result<(), Refusal> {
    if let Aid::Ability(node) = what {
        let dst = dsts.first().copied().flatten();
        super::ability_nodes::serve(w, cx, (node, dst), (atoms, live, site));
        return Ok(());
    }
    // What a tool warns of is a row of its report: printed, the warning would be lost, and the
    // error would refuse the whole preview.
    let told = matches!(what, Aid::Warn | Aid::Complain);
    let planned = what.is_tool() || (cx.program.tools && told);
    // A tool is called by its full path: it names the game support only where it
    // checks the class of an object, below.
    // Reading a table names the module of the tables and nothing of the support.
    if !planned && !matches!(what, Aid::Row | Aid::Rows) {
        w.require(Need::Support);
    }
    if what == Aid::Make {
        let class = class.ok_or(Refusal::internal("an object of no class"))?;
        let Some(dst) = dsts.first() else {
            return Ok(());
        };
        let path = cx.names.class_path(class);
        let (keeper, new) = match cx.program.holding(class) {
            Holding::Counted => ("support::Held", " as godot::obj::NewGd>::new_gd()"),
            Holding::Identity => ("support::Ref", " as godot::obj::NewAlloc>::new_alloc()"),
        };
        // The binding has no type for a class of another extension: the engine
        // is asked for one by its name.
        let made = match cx.program.extension_class(class) {
            Some(name) => [
                "support::made::<",
                &path,
                ">(",
                &super::ty::quoted(name),
                ", ",
                &site.number().to_string(),
                ")?",
            ]
            .concat(),
            None => ["<", &path, new].concat(),
        };
        let target = cx.target(*dst, live);
        w.site_line(
            site,
            &[&target, " = ", keeper, "::from(", &made, ");"].concat(),
        );
        return Ok(());
    }
    if let (true, Some(of)) = (what.holds(), class) {
        return content(w, cx, (what, of, dsts), (atoms, live, site));
    }
    let mut args = match what {
        Aid::Send(_) => sent(w, cx, (atoms, what.takes().len()), site)?,
        _ => given(cx, atoms),
    };
    if what.knows() {
        let known = match class {
            Some(class) => cx.names.is(class, "held"),
            None => String::from("true"),
        };
        if known.contains("support::") {
            w.require(Need::Support);
        }
        let name = if known.contains("held") { "held" } else { "_" };
        args.push(["|", name, "| ", &known].concat());
    }
    args.push(site.number().to_string());
    // What is read says what it is of; nothing else tells it.
    let of = match class.filter(|_| what == Aid::Restore) {
        Some(class) => ["::<crate::types::", &cx.names.structure(class), ">"].concat(),
        None => String::new(),
    };
    let args = args.join(", ");
    let end = if what.starts() {
        ")?.is_some();"
    } else {
        ")?;"
    };
    let home = if planned {
        "crate::plan::"
    } else {
        "support::"
    };
    let call = [home, what.name(), &of, "(", &args, end].concat();
    let targets: Vec<String> = dsts.iter().map(|dst| cx.target(*dst, live)).collect();
    let binding = match targets.as_slice() {
        [] => String::new(),
        [only] => [only.as_str(), " = "].concat(),
        all => ["(", &all.join(", "), ") = "].concat(),
    };
    w.site_line(site, &[binding.as_str(), call.as_str()].concat());
    if what.yields() {
        cx.outlived(w, site)?;
    }
    Ok(())
}

fn given(cx: &Cx<'_>, atoms: &[Atom]) -> Vec<String> {
    let args: Vec<String> = (0..atoms.len()).map(|at| cx.borrow(atoms, at)).collect();
    // What has many parts is one value, made of them.
    if args.len() > MOST {
        return Vec::from([["(", &args.join(", "), ")"].concat()]);
    }
    args
}

/// What a request for a function of others carries: what the support code
/// takes, and then what the function does, as values of the engine.
fn sent(
    w: &mut Writer,
    cx: &Cx<'_>,
    (atoms, own): (&[Atom], usize),
    site: SiteId,
) -> Result<Vec<String>, Refusal> {
    w.require(Need::Godot);
    let site = site.number().to_string();
    let cross = Cross {
        names: cx.names,
        edge: Edge::Own,
        site: &site,
    };
    let mut args: Vec<String> = (0..own).map(|at| cx.borrow(atoms, at)).collect();
    let mut values = Vec::new();
    for atom in atoms.iter().skip(own) {
        let ty = cx.atom_ty(*atom);
        let ty = ty.ok_or(Refusal::internal("a value without a type"))?;
        let held = (ty, Passing::Natural);
        values.push(super::native::named(&cross, held, &cx.seen(*atom)));
    }
    args.push(["&[", &values.join(", "), "]"].concat());
    Ok(args)
}

/// Start a job and arm the storage `ring` of `class` with `held` until it
/// ends.
pub(super) fn arm(
    cx: &Cx<'_>,
    (class, ring, held): (Qual, &str, &str),
    (what, atoms): (Aid, &[Atom]),
    site: SiteId,
) -> Result<String, Refusal> {
    let number = site.number().to_string();
    let (at, part) = super::signals::part_of(cx, class, ring)?;
    let mut args = given(cx, atoms);
    args.push(number.clone());
    let begun = ["support::", what.name(), "(", &args.join(", "), ")?"].concat();
    Ok([
        "let begun = ",
        &begun,
        "; support::still_alive(support::Ref::of(&object), ",
        &number,
        ")?; let tie = support::until(&object, \"",
        &Auxiliary::Wake(at, part).name(),
        "\", begun, ",
        &number,
        ")?; object.bind_mut().",
        ring,
        ".arm_end(tie, ",
        held,
        ", ",
        &number,
        ")?;",
    ]
    .concat())
}
