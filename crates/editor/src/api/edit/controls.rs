//! One control of a widget, changed on the content as it is held. A control is
//! named by its path: the names under the root joined by `/`, and `.` for the
//! root. Its properties are the records `describe_symbol` answers under its
//! `node`, and its place and name are changed by the edits of the designer.

use super::super::contract::{Code, Refusal, object, text};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing};
use super::rows::symbol;
use builder::Json;
use visual::authoring::Refactor;
use visual::document::{declaration_records, read_content};
use visual::graph::SymbolId;
use visual::semantic::{PartId, Symbols, Widget, WidgetClass, WidgetEdit, WidgetNode};

fn refusal(message: &str) -> Refusal {
    Refusal::new(Code::EditRefused, message)
}

/// The widget of a declaration.
struct Controls<'a>(&'a Widget);

impl Controls<'_> {
    fn node(&self, id: PartId) -> Option<&WidgetNode> {
        self.0.nodes.iter().find(|node| node.id == id)
    }

    fn path(&self, id: PartId) -> String {
        let mut names = Vec::new();
        let mut at = self.node(id);
        while let Some(node) = at {
            let Some(parent) = node.parent else { break };
            names.push(&*node.name);
            at = self.node(parent);
        }
        if names.is_empty() {
            return String::from(".");
        }
        names.reverse();
        names.join("/")
    }

    fn find(&self, path: &str) -> Result<PartId, Refusal> {
        let mut nodes = self.0.nodes.iter();
        let found = nodes.find(|node| self.path(node.id) == path);
        found.map(|node| node.id).ok_or_else(|| {
            let paths = self.0.nodes.iter().map(|node| self.path(node.id));
            let paths = paths.collect::<Vec<_>>().join("`, `");
            missing(&["control `", path, "`: it has `", &paths, "`"].concat())
        })
    }

    /// The controls under `parent`, in their order, but for `moved`.
    fn under(&self, parent: PartId, moved: Option<PartId>) -> impl Iterator<Item = &WidgetNode> {
        let nodes = self.0.nodes.iter();
        nodes.filter(move |node| node.parent == Some(parent) && Some(node.id) != moved)
    }

    /// Where a control goes under `parent`: before the one `before` names, or
    /// at the end for `null`.
    fn place(
        &self,
        parent: PartId,
        moved: Option<PartId>,
        before: &Json,
    ) -> Result<usize, Refusal> {
        let mut under = self.under(parent, moved);
        match before {
            Json::Null => Ok(under.count()),
            Json::Text(name) => {
                let found = under.position(|node| *node.name == **name);
                found.ok_or_else(|| missing(&["control `", name, "` under that one"].concat()))
            }
            _ => Err(wrong("before", "the name of a control, or null")),
        }
    }

    /// The control after `id` under its parent, as `before` names it.
    fn next(&self, parent: PartId, id: PartId) -> Json {
        let mut under = self.under(parent, None).skip_while(|node| node.id != id);
        under.nth(1).map_or(Json::Null, |node| text(&node.name))
    }
}

/// `held`, or `other` when there is none.
fn or<T>(held: Option<T>, other: T) -> T {
    held.into_iter().fold(other, |_, held| held)
}

/// What a record states: its word, and the signal or side it is of.
fn key(record: &str) -> String {
    let mut words = record.split_whitespace();
    let first = or(words.next(), "");
    match first {
        "on" | "focus" => [first, " ", or(words.next(), "")].concat(),
        _ => String::from(first),
    }
}

fn is_property(record: &str) -> bool {
    let structure = ["", "widget", "node", "ids", "end", "instance"];
    !record.contains(['\n', '\r']) && !structure.contains(&key(record).as_str())
}

fn texts(name: &str, held: Option<Json>) -> Result<Vec<String>, Refusal> {
    let unfit = || wrong(name, "a list of text");
    match held {
        None => Ok(Vec::new()),
        Some(Json::List(held)) => held
            .iter()
            .map(|one| one.text().map(String::from).ok_or_else(unfit))
            .collect(),
        Some(_) => Err(unfit()),
    }
}

fn list(held: &[String]) -> Json {
    Json::List(held.iter().map(|one| text(one)).collect())
}

impl Batch<'_> {
    fn widget_of(&self, id: SymbolId) -> Result<Widget, Refusal> {
        let content = self.held.symbols().content(id);
        let widget = content.and_then(|held| held.widget());
        widget
            .cloned()
            .ok_or_else(|| refusal("Only a widget has controls"))
    }

    fn design(&mut self, id: SymbolId, edit: WidgetEdit) -> Result<(), Refusal> {
        self.settle(&Refactor::EditWidget { id, edit })
    }

    /// State `records` of the control `node` and take what `clear` names from
    /// it. The answer is the records that were replaced, and the words of those
    /// it did not have.
    fn restate(
        &mut self,
        id: SymbolId,
        node: PartId,
        records: &[String],
        clear: &[String],
    ) -> Result<(Vec<String>, Vec<String>), Refusal> {
        for (at, record) in records.iter().enumerate() {
            if !is_property(record) {
                let at = at.to_string();
                let why = "` is not a property of a control";
                return Err(refusal(&["records[", &at, "] `", record, why].concat()));
            }
        }
        let content = self.held.symbols().content(id);
        let mut alone = Symbols::default();
        alone.contents.extend(content.cloned());
        let held = declaration_records(&alone);
        let mine = ["node ", &node.0.to_string(), " "].concat();
        let keys: Vec<String> = records.iter().map(|record| key(record)).collect();
        let gone = |held: &str| {
            let mut clear = clear.iter();
            let cleared = |word: &String| {
                held.strip_prefix(word.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            };
            keys.iter().any(|key| key == held) || clear.any(cleared)
        };
        let (mut lines, mut old) = (Vec::new(), Vec::new());
        let mut inside = false;
        for line in held.lines() {
            let word = line.split_whitespace().next();
            if inside && matches!(word, Some("node" | "ids")) {
                lines.extend(records.iter().map(String::as_str));
                inside = false;
            }
            if inside && gone(&key(line)) {
                old.push(String::from(line.trim()));
                continue;
            }
            inside |= line.trim_start().starts_with(&mine);
            lines.push(line);
        }
        let content = read_content(&lines.join("\n")).map_err(|error| {
            let line = error.line.checked_sub(1).and_then(|at| lines.get(at));
            let line = or(line.copied(), "");
            let at = records.iter().position(|record| record == line);
            let why = error.problem.message();
            match at {
                Some(at) => {
                    let at = at.to_string();
                    refusal(&["records[", &at, "] `", line, "`: ", why].concat())
                }
                None => refusal(why),
            }
        })?;
        let handlers = content.widget().into_iter().flat_map(|held| &held.nodes);
        for function in handlers.flat_map(|node| node.handlers.values()) {
            if self.held.symbols().function(*function).is_none() {
                return Err(missing("function that handles a signal"));
            }
        }
        let mut fresh = keys;
        fresh.retain(|key| !old.iter().any(|line| self::key(line) == *key));
        fresh.dedup();
        let what = Box::new(content.what);
        self.settle(&Refactor::SetContent { id, what })?;
        Ok((old, fresh))
    }

    pub(super) fn add_widget(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let parent = params.optional_text("parent")?;
        let class = params.text("class")?;
        let name = params.text("name")?;
        let before = params.take("before");
        let records = texts("records", params.take("records"))?;
        params.end()?;
        let class = WidgetClass::of(&class);
        let class = class.ok_or_else(|| wrong("class", "a class of control"))?;
        let widget = self.widget_of(id)?;
        let controls = Controls(&widget);
        let parent = controls.find(or(parent.as_deref(), "."))?;
        let before = or(before, Json::Null);
        let at = Some(controls.place(parent, None, &before)?);
        let edit = WidgetEdit::Add { parent, at, class };
        let made = self.refactor(&Refactor::EditWidget { id, edit })?.part;
        let node = made.ok_or_else(|| refusal("No control was made"))?;
        let edit = WidgetEdit::Rename {
            node,
            name: name.into(),
        };
        self.design(id, edit)?;
        if !records.is_empty() {
            self.restate(id, node, &records, &[])?;
        }
        let path = Controls(&self.widget_of(id)?).path(node);
        self.inverse.push(object([
            ("op", text("remove_widget")),
            ("symbol", symbol(id)),
            ("control", text(&path)),
        ]));
        Ok(Made::default())
    }

    /// Its undo is that of the whole request, which gives back the identities.
    pub(super) fn remove_widget(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let control = params.text("control")?;
        params.end()?;
        let node = Controls(&self.widget_of(id)?).find(&control)?;
        self.design(id, WidgetEdit::Remove { node })?;
        Ok(Made::default())
    }

    pub(super) fn set_widget(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let control = params.text("control")?;
        let name = params.optional_text("name")?;
        let parent = params.optional_text("parent")?;
        let before = params.take("before");
        let records = texts("records", params.take("records"))?;
        let clear = texts("clear", params.take("clear"))?;
        params.end()?;
        let widget = self.widget_of(id)?;
        let controls = Controls(&widget);
        let node = controls.find(&control)?;
        let held = controls.node(node).ok_or_else(|| missing("control"))?;
        let mut back = Vec::new();
        if let Some(name) = name.filter(|name| *name != *held.name) {
            back.push(("name", text(&held.name)));
            let name = name.into();
            self.design(id, WidgetEdit::Rename { node, name })?;
        }
        if parent.is_some() || before.is_some() {
            let widget = self.widget_of(id)?;
            let controls = Controls(&widget);
            let was = held
                .parent
                .ok_or_else(|| refusal("The root has no place"))?;
            let to = match &parent {
                Some(path) => controls.find(path)?,
                None => was,
            };
            let before = or(before, Json::Null);
            let at = controls.place(to, Some(node), &before)?;
            back.push(("parent", text(&controls.path(was))));
            back.push(("before", controls.next(was, node)));
            let edit = if to == was {
                WidgetEdit::Reorder { node, to: at }
            } else {
                WidgetEdit::Reparent {
                    node,
                    parent: to,
                    at: Some(at),
                }
            };
            self.design(id, edit)?;
        }
        if !records.is_empty() || !clear.is_empty() {
            let (old, fresh) = self.restate(id, node, &records, &clear)?;
            back.push(("records", list(&old)));
            back.push(("clear", list(&fresh)));
        }
        let path = Controls(&self.widget_of(id)?).path(node);
        back.push(("op", text("set_widget")));
        back.push(("symbol", symbol(id)));
        back.push(("control", text(&path)));
        let back = back.into_iter();
        let back = back.map(|(name, held)| (String::from(name), held));
        self.inverse.push(Json::Object(back.collect()));
        Ok(Made::default())
    }
}
