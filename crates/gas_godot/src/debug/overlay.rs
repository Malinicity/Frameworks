//! A label that shows one page of one entity, kept fresh while it is visible.

use super::pages::{Page, Watched};
use super::{rows_of, run};
use crate::{AbilitySystemComponent, with_world};
use gas_core::identity::EntityId;
use gas_core::observe::{AttributeHistory, DEFAULT_LIMIT};
use gas_core::world::{ListenerId, World};
use godot::classes::{ILabel, Label};
use godot::prelude::*;
use std::rc::Rc;

const REFRESH_SECONDS: f64 = 0.25;

struct Watch {
    entity: EntityId,
    history: Rc<AttributeHistory>,
    listener: ListenerId,
}

impl Watch {
    fn start(world: &mut World, entity: EntityId) -> Option<Self> {
        let (history, listener) = AttributeHistory::watch(world, entity, DEFAULT_LIMIT)?;
        Some(Self {
            entity,
            history,
            listener,
        })
    }
}

#[derive(GodotClass)]
#[class(base = Label)]
pub struct GasOverlay {
    /// The owner name of the entity shown; the first one found when empty.
    #[export]
    entity: GString,
    /// One of attributes, effects, abilities, tags, scopes.
    #[export]
    page: GString,
    since: f64,
    watch: Option<Watch>,
    base: Base<Label>,
}

#[godot_api]
impl ILabel for GasOverlay {
    fn init(base: Base<Label>) -> Self {
        Self {
            entity: GString::new(),
            page: GString::from("attributes"),
            since: REFRESH_SECONDS,
            watch: None,
            base,
        }
    }

    fn process(&mut self, delta: f64) {
        if !self.base().is_visible_in_tree() {
            return;
        }
        self.since += delta;
        if self.since < REFRESH_SECONDS {
            return;
        }
        self.since = 0.0;
        let text = self.draw();
        self.base_mut().set_text(&text);
    }

    fn exit_tree(&mut self) {
        self.unwatch();
    }
}

#[godot_api]
impl GasOverlay {
    /// Run a console line such as `gas.list` and return what it says.
    #[func]
    fn run_command(&self, line: GString) -> GString {
        GString::from(run(&line.to_string(), &self.base().clone().upcast()).as_str())
    }
}

impl GasOverlay {
    fn unwatch(&mut self) {
        let Some(held) = self.watch.take() else {
            return;
        };
        let stopped = with_world(|world| world.unlisten(held.entity, held.listener));
        if stopped.is_err() {
            crate::report::report(&["GAS_Core: the overlay could not stop watching."]);
        }
    }

    fn target(&self) -> Option<Gd<AbilitySystemComponent>> {
        let known = super::entities(&self.base().clone().upcast());
        let wanted = self.entity.to_string();
        let mut known = known.into_iter();
        known
            .find(|(name, _)| wanted.is_empty() || *name == wanted)
            .map(|(_, component)| component)
    }

    fn draw(&mut self) -> GString {
        let wanted = self.page.to_string();
        let Some(page) = Page::parse(&wanted) else {
            self.unwatch();
            return GString::from(Page::unknown(&wanted).as_str());
        };
        let Some(component) = self.target() else {
            self.unwatch();
            return GString::from("GAS_Core: no ability system to show.");
        };
        let Some(entity) = component.bind().entity() else {
            return GString::new();
        };
        if self.watch.as_ref().is_none_or(|held| held.entity != entity) {
            self.unwatch();
            if let Ok(started) = with_world(|world| Watch::start(world, entity)) {
                self.watch = started;
            }
        }
        let changes = match &self.watch {
            Some(held) => held.history.recent(0),
            None => Vec::new(),
        };
        let watched = Watched { changes: &changes };
        let rows = rows_of(&component, page, &watched);
        let mut lines = vec![page.title().to_owned()];
        lines.extend(rows.iter().map(|row| {
            let mark = if row.notable { "! " } else { "  " };
            [mark, &row.said()].concat()
        }));
        if rows.is_empty() {
            lines.push("  nothing yet".to_owned());
        }
        GString::from(lines.join("\n").as_str())
    }
}
