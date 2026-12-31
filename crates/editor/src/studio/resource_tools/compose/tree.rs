//! The node hierarchy of a scene with the staged edits made on it: what the panel shows and what
//! the next edit names. The engine decides what may be done when it is previewed; what is refused
//! here is what would leave two nodes under one name, or no tree.

use builder::{Origin, PropertyValue, Refusal, SceneEdit, SceneNode};

/// The characters the engine does not take in the name of a node.
const UNNAMEABLE: [char; 6] = ['.', ':', '@', '/', '"', '%'];
const UNREAD: &str = "cannot be read";

#[derive(Clone, Debug)]
pub struct Node {
    /// Empty for the root, whose name no edit uses.
    pub name: String,
    /// Empty when the node is only known as a step to one under it.
    pub class: String,
    pub origin: Origin,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// The origin an inherited node has once the scene no longer inherits.
    cleared: Origin,
}

/// The nodes of a scene, the root first. One that was removed stays, under nothing.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
}

fn under(parent: &str, name: &str) -> String {
    if parent == "." {
        name.to_owned()
    } else {
        [parent, "/", name].concat()
    }
}

impl Tree {
    /// The nodes as they are written, with where each comes from.
    pub fn new(written: &[SceneNode]) -> Self {
        let mut tree = Self::default();
        for node in written {
            let at = tree.ensure(&node.path);
            if let Some(held) = tree.nodes.get_mut(at) {
                held.class = match &node.held {
                    Some(known) => known.class.clone(),
                    None => String::from(UNREAD),
                };
                held.origin = node.origin.clone();
            }
        }
        tree
    }

    /// The node at `path`, made with those above it when it is not there.
    fn ensure(&mut self, path: &str) -> usize {
        if self.nodes.is_empty() {
            self.nodes.push(Node {
                name: String::new(),
                class: String::new(),
                origin: Origin::Here,
                parent: None,
                children: Vec::new(),
                cleared: Origin::Here,
            });
        }
        if path == "." {
            return 0;
        }
        let mut at = 0;
        for name in path.split('/') {
            at = match self.child(at, name) {
                Some(found) => found,
                None => self.push(at, name, "", Origin::Within),
            };
        }
        at
    }

    fn push(&mut self, parent: usize, name: &str, class: &str, origin: Origin) -> usize {
        let at = self.nodes.len();
        self.nodes.push(Node {
            name: name.to_owned(),
            class: class.to_owned(),
            origin,
            parent: Some(parent),
            children: Vec::new(),
            cleared: Origin::Here,
        });
        if let Some(held) = self.nodes.get_mut(parent) {
            held.children.push(at);
        }
        at
    }

    fn child(&self, parent: usize, name: &str) -> Option<usize> {
        let held = self.nodes.get(parent)?.children.iter().copied();
        { held }.find(|at| self.nodes.get(*at).is_some_and(|node| node.name == name))
    }

    pub fn node(&self, at: usize) -> Option<&Node> {
        self.nodes.get(at)
    }

    pub fn find(&self, path: &str) -> Option<usize> {
        if path == "." {
            return (!self.nodes.is_empty()).then_some(0);
        }
        path.split('/').try_fold(0, |at, name| self.child(at, name))
    }

    /// The place of a node from the root, `.` for the root.
    pub fn path(&self, at: usize) -> String {
        let mut names = Vec::new();
        let mut next = self.nodes.get(at);
        while let Some(node) = next {
            let Some(parent) = node.parent else {
                break;
            };
            names.push(node.name.as_str());
            next = self.nodes.get(parent);
        }
        if names.is_empty() {
            return String::from(".");
        }
        names.reverse();
        names.join("/")
    }

    /// The nodes in the order of the hierarchy, each with how deep it is.
    pub fn rows(&self) -> Vec<(usize, u16)> {
        let mut rows = Vec::new();
        let mut waiting: Vec<(usize, u16)> = Vec::new();
        waiting.extend((!self.nodes.is_empty()).then_some((0, 0)));
        while let Some((at, depth)) = waiting.pop() {
            rows.push((at, depth));
            let children = self.nodes.get(at).map(|node| node.children.iter());
            let children = children.into_iter().flatten().rev();
            waiting.extend(children.map(|child| (*child, depth.saturating_add(1))));
        }
        rows
    }

    /// Whether `at` is `top` or a node under it.
    pub fn holds(&self, top: usize, at: usize) -> bool {
        let mut next = Some(at);
        while let Some(held) = next {
            if held == top {
                return true;
            }
            next = self.nodes.get(held).and_then(|node| node.parent);
        }
        false
    }

    /// Where a node stands among its siblings and how many there are, when all of them are
    /// listed: under an instanced or inherited scene the engine counts some that are not.
    pub fn standing(&self, at: usize) -> Option<(usize, usize)> {
        let parent = self.nodes.get(self.nodes.get(at)?.parent?)?;
        let index = parent.children.iter().position(|held| *held == at)?;
        (parent.origin == Origin::Here).then_some((index, parent.children.len()))
    }

    fn at(&self, path: &str) -> Result<usize, Refusal> {
        self.find(path).ok_or_else(|| Refusal::Missing {
            node: path.to_owned(),
        })
    }

    /// A node an edit only reads from, moves or overrides: one listed, or one that may be inside an
    /// instanced or inherited scene, which is not listed and which the engine finds or refuses.
    fn read(&self, path: &str) -> Result<(), Refusal> {
        let mut above = Some(0);
        for name in path.split('/') {
            let Some(held) = above else {
                break;
            };
            let instance = |node: &Node| matches!(node.origin, Origin::Instance(_));
            if self.node(held).is_some_and(instance) {
                return Ok(());
            }
            above = self.child(held, name);
        }
        self.at(path).map(drop)
    }

    /// Note what each inherited node is once this scene stops inheriting: what `written` says
    /// the scene it comes from has at its path.
    pub fn foresee(&mut self, written: &dyn Fn(&str, &str) -> Origin) {
        let paths: Vec<String> = (0..self.nodes.len()).map(|at| self.path(at)).collect();
        for (node, path) in self.nodes.iter_mut().zip(paths) {
            if let Origin::Inherited(base) = &node.origin {
                node.cleared = written(base, &path);
            }
        }
    }

    /// The root and every inherited node are written by this scene from now on.
    fn clear_inheritance(&mut self) -> Result<String, Refusal> {
        let root = self.nodes.first();
        if !root.is_some_and(|node| matches!(node.origin, Origin::Instance(_))) {
            return Err(Refusal::NotInherited);
        }
        for node in &mut self.nodes {
            if node.parent.is_none() || matches!(node.origin, Origin::Inherited(_)) {
                node.origin = node.cleared.clone();
            }
        }
        Ok(String::from("."))
    }

    /// The instance at `at` and what it holds are written by this scene from now on.
    fn localize(&mut self, at: usize) {
        let within: Vec<usize> = (0..self.nodes.len())
            .filter(|held| self.holds(at, *held))
            .filter(|held| {
                let node = self.node(*held);
                *held == at || node.is_some_and(|node| node.origin == Origin::Within)
            })
            .collect();
        for held in within {
            if let Some(node) = self.nodes.get_mut(held) {
                node.origin = Origin::Here;
            }
        }
    }

    /// The node at `path`, when this scene writes it.
    fn written(&self, path: &str) -> Result<usize, Refusal> {
        let at = self.at(path)?;
        if self
            .node(at)
            .is_some_and(|node| node.origin == Origin::Within)
        {
            return Err(Refusal::Instanced {
                node: path.to_owned(),
            });
        }
        Ok(at)
    }

    /// A node this scene may take out, call otherwise or put elsewhere.
    fn movable(&self, path: &str) -> Result<(usize, usize), Refusal> {
        let at = self.at(path)?;
        let parent = self.node(at).and_then(|node| node.parent);
        let parent = parent.ok_or(Refusal::Root)?;
        self.written(path)?;
        self.not_inherited(at, path)?;
        Ok((at, parent))
    }

    /// An inherited node stays as the scene it comes from has it: it is not taken out, called
    /// otherwise, moved or made of another class.
    fn not_inherited(&self, at: usize, path: &str) -> Result<(), Refusal> {
        let node = self.node(at);
        if node.is_some_and(|node| matches!(node.origin, Origin::Inherited(_))) {
            return Err(Refusal::Inherited {
                node: path.to_owned(),
            });
        }
        Ok(())
    }

    fn free(&self, parent: usize, name: &str, except: Option<usize>) -> Result<(), Refusal> {
        let name_of = || name.to_owned();
        if name.is_empty() || name.contains(UNNAMEABLE) {
            return Err(Refusal::BadName { name: name_of() });
        }
        match self.child(parent, name) {
            Some(held) if Some(held) != except => Err(Refusal::NameTaken { name: name_of() }),
            _ => Ok(()),
        }
    }

    fn detach(&mut self, at: usize, parent: usize) {
        if let Some(held) = self.nodes.get_mut(parent) {
            held.children.retain(|child| *child != at);
        }
        if let Some(held) = self.nodes.get_mut(at) {
            held.parent = None;
        }
    }

    /// Make `edit`, or say why not and stay as it was. What is given back is the place of the
    /// node the edit was about, afterwards. `class_of` says what the root of a scene is.
    pub fn apply(
        &mut self,
        edit: &SceneEdit,
        class_of: &dyn Fn(&str) -> String,
    ) -> Result<String, Refusal> {
        match edit {
            SceneEdit::Add {
                parent,
                name,
                class,
            } => {
                let at = self.written(parent)?;
                self.free(at, name, None)?;
                self.push(at, name, class, Origin::Here);
                Ok(under(parent, name))
            }
            SceneEdit::Instance {
                parent,
                name,
                scene,
            } => {
                let at = self.written(parent)?;
                self.free(at, name, None)?;
                let origin = Origin::Instance(scene.clone());
                self.push(at, name, &class_of(scene), origin);
                Ok(under(parent, name))
            }
            SceneEdit::Remove { node } => {
                let (at, parent) = self.movable(node)?;
                let kept = self.path(parent);
                self.detach(at, parent);
                Ok(kept)
            }
            SceneEdit::Rename { node, name } => {
                let (at, parent) = self.movable(node)?;
                self.free(parent, name, Some(at))?;
                if let Some(held) = self.nodes.get_mut(at) {
                    held.name.clone_from(name);
                }
                Ok(self.path(at))
            }
            SceneEdit::ChangeClass { node, class } => {
                let at = self.written(node)?;
                self.not_inherited(at, node)?;
                if let Some(held) = self.nodes.get_mut(at) {
                    held.class.clone_from(class);
                }
                Ok(node.clone())
            }
            SceneEdit::Reparent { node, parent } => {
                let (at, old) = self.movable(node)?;
                let new = self.at(parent)?;
                if self.holds(at, new) {
                    return Err(Refusal::Cycle { node: node.clone() });
                }
                self.written(parent)?;
                if new != old {
                    if let Some(held) = self.node(at) {
                        self.free(new, &held.name, None)?;
                    }
                    self.detach(at, old);
                    if let Some(held) = self.nodes.get_mut(new) {
                        held.children.push(at);
                    }
                    if let Some(held) = self.nodes.get_mut(at) {
                        held.parent = Some(new);
                    }
                }
                Ok(self.path(at))
            }
            SceneEdit::Reorder { node, index } => {
                let (at, parent) = self.movable(node)?;
                let held = self.nodes.get_mut(parent);
                let held = held.filter(|held| *index < held.children.len());
                let held = held.ok_or(Refusal::Index { index: *index })?;
                held.children.retain(|child| *child != at);
                held.children.insert(*index, at);
                Ok(node.clone())
            }
            SceneEdit::CopyProperty { from, node, .. }
            | SceneEdit::CopyAnimations { from, node } => {
                self.read(from)?;
                self.written(node)?;
                Ok(node.clone())
            }
            SceneEdit::Key(clip) => {
                self.written(&clip.player)?;
                let moved = clip.tracks.iter().map(|track| &track.node);
                for node in moved.chain(clip.calls.iter().map(|track| &track.node)) {
                    self.read(node)?;
                }
                Ok(clip.player.clone())
            }
            SceneEdit::MakeLocal { node } => {
                let at = self.written(node)?;
                self.localize(at);
                Ok(node.clone())
            }
            SceneEdit::ClearInheritance => self.clear_inheritance(),
            SceneEdit::RenameAnimation { node, .. }
            | SceneEdit::RemoveAnimation { node, .. }
            | SceneEdit::CreateCollision { node, .. }
            | SceneEdit::CreateRagdoll { node, .. } => {
                self.written(node)?;
                Ok(node.clone())
            }
            // Properties are overridden inside an instance too, as `compose_scene` does.
            SceneEdit::Transform2D { node, .. }
            | SceneEdit::Transform3D { node, .. }
            | SceneEdit::Set { node, .. }
            | SceneEdit::Reset { node, .. }
            | SceneEdit::MakeUnique { node, .. }
            | SceneEdit::Cells { node, .. }
            | SceneEdit::BakeNavigation { node, .. } => {
                self.read(node)?;
                if let SceneEdit::Set {
                    value: PropertyValue::Node(target),
                    ..
                } = edit
                {
                    self.at(target)?;
                }
                Ok(node.clone())
            }
        }
    }
}
