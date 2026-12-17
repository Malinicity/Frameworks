//! Walks a laid out interface into an accessibility tree.

use super::{Info, Mark};
use crate::studio::Message;
use accesskit::{Action, Live, Node, NodeId, Rect, Role, Toggled};
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable, TextInput};
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Vector};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const ROOT: NodeId = NodeId(0);

const WINDOW_NAME: &str = "Frameworks";

#[derive(Clone, Debug)]
pub enum Behavior {
    Press(Box<Message>),
    /// The text field with this position among the text fields of the walk.
    Field(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub nodes: Vec<(NodeId, Node)>,
    pub behaviors: Vec<(NodeId, Behavior)>,
    pub focused: Option<NodeId>,
}

/// A declared part of the interface whose content is still being walked.
struct Open {
    info: Info,
    /// Identity of this part as the parent of what it encloses.
    scope: u64,
    bounds: Rectangle,
    children: Vec<NodeId>,
    words: String,
    value: String,
    field: Option<usize>,
    focused: bool,
}

#[derive(Default)]
pub struct Collect {
    open: Vec<Open>,
    top: Vec<NodeId>,
    nodes: Vec<(NodeId, Node)>,
    behaviors: Vec<(NodeId, Behavior)>,
    occurrences: HashMap<u64, u32>,
    used: HashSet<u64>,
    shift: Vector,
    /// The translation of a scrollable, waiting for the traversal of its content.
    scrolled: Option<Vector>,
    fields: usize,
    /// A text field nothing declared, waiting for its focus state.
    loose: Option<NodeId>,
    focused: Option<NodeId>,
    dialog: Option<NodeId>,
}

fn place(node: &mut Node, bounds: Rectangle) {
    node.set_bounds(Rect {
        x0: f64::from(bounds.x),
        y0: f64::from(bounds.y),
        x1: f64::from(bounds.x + bounds.width),
        y1: f64::from(bounds.y + bounds.height),
    });
}

/// Whether text drawn inside this role is its name and not content of its own.
const fn absorbs(role: Role) -> bool {
    matches!(
        role,
        Role::Button | Role::CheckBox | Role::TextInput | Role::Status
    )
}

impl Collect {
    /// An identity that depends on what the part is and where it is declared,
    /// so that it survives unrelated changes to the interface.
    fn identity(&mut self, role: Role, name: &str) -> NodeId {
        let mut hasher = DefaultHasher::new();
        self.open
            .last()
            .map_or(ROOT.0, |open| open.scope)
            .hash(&mut hasher);
        role.hash(&mut hasher);
        name.hash(&mut hasher);
        let key = hasher.finish();
        let occurrence = self.occurrences.entry(key).or_insert(0);
        let mut hasher = DefaultHasher::new();
        (key, *occurrence).hash(&mut hasher);
        *occurrence += 1;
        let mut id = hasher.finish();
        while id == ROOT.0 || !self.used.insert(id) {
            id = id.wrapping_add(1);
        }
        NodeId(id)
    }

    fn attach(&mut self, id: NodeId, node: Node) {
        match self.open.last_mut() {
            Some(open) => open.children.push(id),
            None => self.top.push(id),
        }
        self.nodes.push((id, node));
    }

    fn begin(&mut self, info: Info, bounds: Rectangle) {
        let scope = self.identity(info.role, info.name.as_deref().map_or("", |name| name));
        self.open.push(Open {
            info,
            scope: scope.0,
            bounds: bounds - self.shift,
            children: Vec::new(),
            words: String::new(),
            value: String::new(),
            field: None,
            focused: false,
        });
    }

    fn offer(&mut self, options: Vec<(String, Message)>, bounds: Rectangle) {
        for (label, message) in options {
            let id = self.identity(Role::Button, &label);
            let mut node = Node::new(Role::Button);
            node.set_label(label);
            node.add_action(Action::Click);
            node.add_action(Action::Focus);
            place(&mut node, bounds);
            self.behaviors
                .push((id, Behavior::Press(Box::new(message))));
            self.attach(id, node);
        }
    }

    fn end(&mut self) {
        let Some(open) = self.open.last_mut() else {
            return;
        };
        let options = std::mem::take(&mut open.info.options);
        let bounds = open.bounds;
        self.offer(options, bounds);
        let Some(open) = self.open.pop() else {
            return;
        };
        let role = open.info.role;
        let id = match (&open.info.name, role) {
            // A status keeps one identity, so a new text is announced as a change.
            (Some(_), _) | (None, Role::Status) => NodeId(open.scope),
            (None, _) => self.identity(role, &open.words),
        };
        let mut node = Node::new(role);
        match open.info.name {
            Some(name) => node.set_label(name),
            None if !open.words.is_empty() => node.set_label(open.words),
            None => {}
        }
        if !open.info.enabled {
            node.set_disabled();
        }
        if let Some(checked) = open.info.checked {
            node.set_toggled(Toggled::from(checked));
        }
        match role {
            Role::Status => node.set_live(Live::Polite),
            Role::Dialog => {
                node.set_modal();
                self.dialog = Some(id);
            }
            _ => {}
        }
        if let Some(field) = open.field {
            node.set_value(open.value);
            node.add_action(Action::Focus);
            self.behaviors.push((id, Behavior::Field(field)));
        }
        if let Some(message) = open.info.press {
            node.add_action(Action::Click);
            node.add_action(Action::Focus);
            self.behaviors
                .push((id, Behavior::Press(Box::new(message))));
        }
        if open.focused {
            self.focused = Some(id);
        }
        node.set_children(open.children);
        place(&mut node, open.bounds);
        self.attach(id, node);
    }
}

impl Operation<Snapshot> for Collect {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Snapshot>)) {
        let outside = self.shift;
        if let Some(translation) = self.scrolled.take() {
            self.shift += translation;
        }
        operate(self);
        self.shift = outside;
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.scrolled = Some(translation);
    }

    fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
        match state.downcast_mut::<Mark>() {
            Some(Mark::Open(info)) => {
                if let Some(info) = info.take() {
                    self.begin(*info, bounds);
                }
            }
            Some(Mark::Close) => self.end(),
            None => {}
        }
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        let mut enclosing = self.open.iter_mut().rev();
        if let Some(open) = enclosing.find(|open| absorbs(open.info.role)) {
            if !open.words.is_empty() {
                open.words.push(' ');
            }
            open.words.push_str(text);
            return;
        }
        if !text.chars().any(char::is_alphanumeric) {
            return;
        }
        let id = self.identity(Role::Label, text);
        let mut node = Node::new(Role::Label);
        node.set_value(text);
        place(&mut node, bounds - self.shift);
        self.attach(id, node);
    }

    fn text_input(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn TextInput) {
        let field = self.fields;
        self.fields += 1;
        match self.open.last_mut() {
            Some(open) if open.info.role == Role::TextInput && open.field.is_none() => {
                open.field = Some(field);
                open.value.push_str(state.text());
            }
            _ => {
                let id = self.identity(Role::TextInput, "");
                let mut node = Node::new(Role::TextInput);
                node.set_value(state.text());
                node.add_action(Action::Focus);
                place(&mut node, bounds - self.shift);
                self.behaviors.push((id, Behavior::Field(field)));
                self.loose = Some(id);
                self.attach(id, node);
            }
        }
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        let loose = self.loose.take();
        if !state.is_focused() {
            return;
        }
        match self.open.last_mut() {
            Some(open) if open.field.is_some() => open.focused = true,
            _ => {
                if let Some(id) = loose {
                    self.focused = Some(id);
                }
            }
        }
    }

    fn finish(&self) -> Outcome<Snapshot> {
        let top = match self.dialog {
            Some(dialog) => Vec::from([dialog]),
            None => self.top.clone(),
        };
        let index: HashMap<NodeId, &Node> =
            self.nodes.iter().map(|(id, node)| (*id, node)).collect();
        let mut reached: Vec<NodeId> = top.clone();
        let mut next = 0;
        while let Some(id) = reached.get(next).copied() {
            next += 1;
            if let Some(node) = index.get(&id) {
                reached.extend(node.children().iter().copied());
            }
        }
        let reachable: HashSet<NodeId> = reached.into_iter().collect();
        let mut root = Node::new(Role::Window);
        root.set_label(WINDOW_NAME);
        root.set_children(top);
        let kept = self.nodes.iter().filter(|(id, _)| reachable.contains(id));
        let mut nodes = Vec::with_capacity(reachable.len() + 1);
        nodes.push((ROOT, root));
        nodes.extend(kept.cloned());
        let behaviors = self.behaviors.iter();
        let behaviors = behaviors.filter(|(id, _)| reachable.contains(id));
        Outcome::Some(Snapshot {
            nodes,
            behaviors: behaviors.cloned().collect(),
            focused: self.focused.filter(|id| reachable.contains(id)),
        })
    }
}

#[cfg(test)]
mod tests;
