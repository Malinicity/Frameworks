//! The names `project.godot` gives the layers of physics, rendering,
//! navigation and avoidance, under `[layer_names]`.

use super::text::{quoted, unquoted};
use super::write::{Setting, setting, write_settings};
use std::collections::BTreeMap;
use std::io;

const SECTION: &str = "layer_names";

/// One set of layers the engine names.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LayerKind {
    Physics2d,
    Physics3d,
    Render2d,
    Render3d,
    Navigation2d,
    Navigation3d,
    Avoidance,
}

impl LayerKind {
    pub const ALL: [Self; 7] = [
        Self::Physics2d,
        Self::Physics3d,
        Self::Render2d,
        Self::Render3d,
        Self::Navigation2d,
        Self::Navigation3d,
        Self::Avoidance,
    ];

    /// What the engine calls it under `layer_names/`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Physics2d => "2d_physics",
            Self::Physics3d => "3d_physics",
            Self::Render2d => "2d_render",
            Self::Render3d => "3d_render",
            Self::Navigation2d => "2d_navigation",
            Self::Navigation3d => "3d_navigation",
            Self::Avoidance => "avoidance",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// How many layers it has, numbered from 1.
    pub const fn count(self) -> u8 {
        match self {
            Self::Render2d | Self::Render3d => 20,
            _ => 32,
        }
    }

    fn key(self, number: u8) -> String {
        [self.name(), "/layer_", &number.to_string()].concat()
    }
}

/// The names given, by layer. A layer without one is not in it.
pub type LayerNames = BTreeMap<(LayerKind, u8), String>;

/// A layer and the name it is to have; `None` or a blank one takes it away.
pub type LayerChange = ((LayerKind, u8), Option<String>);

/// The names `settings` gives.
pub fn layer_names(settings: &str) -> LayerNames {
    let layers = LayerKind::ALL
        .into_iter()
        .flat_map(|kind| (1..=kind.count()).map(move |number| (kind, number)));
    let named = layers.filter_map(|(kind, number)| {
        let value = setting(settings, SECTION, &kind.key(number))?;
        let name = unquoted(value).filter(|name| !name.is_empty())?;
        Some(((kind, number), name))
    });
    named.collect()
}

/// `settings` with each layer of `changes` named as asked. A layer the engine
/// does not have, and a name with control characters, are refused.
pub fn with_layer_names(settings: &str, changes: &[LayerChange]) -> io::Result<String> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
    let mut held = Vec::new();
    for ((kind, number), name) in changes {
        if !(1..=kind.count()).contains(number) {
            let last = kind.count().to_string();
            return Err(refused(
                [kind.name(), " layers are numbered from 1 to ", &last].concat(),
            ));
        }
        let name = name.as_deref().map(str::trim);
        let name = name.filter(|name| !name.is_empty());
        if name.is_some_and(|name| name.chars().any(char::is_control)) {
            return Err(refused(String::from("A layer name is one line of text")));
        }
        held.push((kind.key(*number), name.map(quoted)));
    }
    let asked: Vec<Setting<'_>> = held
        .iter()
        .map(|(key, value)| Setting {
            section: SECTION,
            key,
            value: value.as_deref(),
        })
        .collect();
    write_settings(settings, &asked)
}

#[cfg(test)]
mod tests {
    use super::{LayerKind, LayerNames, layer_names, with_layer_names};

    #[test]
    fn layer_names_are_written_read_and_taken_away() -> std::io::Result<()> {
        let source = "config_version=5\n\n[application]\n\nconfig/name=\"A\"\n";
        let world = (LayerKind::Physics3d, 1);
        let player = (LayerKind::Physics3d, 2);
        let named = with_layer_names(
            source,
            &[
                (world, Some(String::from(" World "))),
                (player, Some(String::from("Player \"one\""))),
            ],
        )?;
        assert!(named.contains("[layer_names]\n\n3d_physics/layer_1=\"World\"\n"));
        let held = layer_names(&named);
        assert_eq!(held.get(&world).map(String::as_str), Some("World"));
        assert_eq!(
            held.get(&player).map(String::as_str),
            Some("Player \"one\"")
        );
        let gone = with_layer_names(&named, &[(world, None), (player, Some(String::new()))])?;
        assert_eq!(layer_names(&gone), LayerNames::new());
        assert!(with_layer_names(source, &[((LayerKind::Render2d, 21), None)]).is_err());
        assert!(with_layer_names(source, &[((LayerKind::Avoidance, 0), None)]).is_err());
        Ok(())
    }
}
