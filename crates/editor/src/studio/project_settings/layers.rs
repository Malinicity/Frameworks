//! The Layer Names of Project Settings as they are being edited: the set of
//! layers shown and what is typed for each layer.

use builder::{LayerChange, LayerKind, LayerNames};

#[derive(Clone, Debug)]
pub enum Msg {
    Kind(LayerKind),
    Name(u8, String),
}

#[derive(Clone, Debug)]
pub struct Panel {
    kind: LayerKind,
    typed: LayerNames,
}

impl Default for Panel {
    fn default() -> Self {
        Self::of(&LayerNames::new())
    }
}

impl Panel {
    pub fn of(names: &LayerNames) -> Self {
        Self {
            kind: LayerKind::Physics3d,
            typed: names.clone(),
        }
    }

    pub const fn kind(&self) -> LayerKind {
        self.kind
    }

    pub fn name(&self, number: u8) -> &str {
        let typed = self.typed.get(&(self.kind, number));
        typed.map_or("", String::as_str)
    }

    pub fn apply(&mut self, message: Msg) {
        match message {
            Msg::Kind(kind) => self.kind = kind,
            Msg::Name(number, typed) => {
                self.typed.insert((self.kind, number), typed);
            }
        }
    }

    /// The layers typed to be other than `held` has them.
    pub fn changes(&self, held: &LayerNames) -> Vec<LayerChange> {
        let other = self.typed.iter().filter(|(layer, typed)| {
            let before = held.get(layer).map_or("", String::as_str);
            typed.trim() != before.trim()
        });
        other
            .map(|(layer, typed)| (*layer, Some(typed.clone())))
            .collect()
    }
}
