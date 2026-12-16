use visual::graph::{
    Edit, Endpoint, FrameRect, GraphError, Kind, NodeId, Pin, Position, Revision, Session,
};

pub(super) const NODE_RESERVE: usize = 16_384;
const HISTORY_RESERVE: usize = 4_096;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GraphTab {
    #[default]
    Event,
    Initialization,
    Death,
}

impl GraphTab {
    pub const ALL: [Self; 3] = [Self::Event, Self::Initialization, Self::Death];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Event => "Event Graph",
            Self::Initialization => "Initialization",
            Self::Death => "Death Flow",
        }
    }

    pub const fn bit(self) -> u8 {
        match self {
            Self::Event => 1,
            Self::Initialization => 2,
            Self::Death => 4,
        }
    }
}

struct Document {
    session: Session,
    baseline: Revision,
}

impl Document {
    fn new(tab: GraphTab) -> Result<Self, GraphError> {
        let mut session = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
        match tab {
            GraphTab::Event => sample(&mut session)?,
            GraphTab::Initialization => {
                let event = add(&mut session, Kind::Damage, 70, 100)?;
                session.apply(
                    session.revision(),
                    Edit::Rename(event, String::from("On Ready")),
                )?;
                add(&mut session, Kind::SetHealth, 350, 100)?;
            }
            GraphTab::Death => {
                add(&mut session, Kind::Death, 100, 100)?;
            }
        }
        session.clear_history();
        let baseline = session.revision();
        Ok(Self { session, baseline })
    }
}

pub struct Workspace {
    event: Document,
    initialization: Document,
    death: Document,
    pub active: GraphTab,
    pub opened: u8,
}

impl Workspace {
    pub fn new() -> Result<Self, GraphError> {
        Ok(Self {
            event: Document::new(GraphTab::Event)?,
            initialization: Document::new(GraphTab::Initialization)?,
            death: Document::new(GraphTab::Death)?,
            active: GraphTab::Event,
            opened: GraphTab::Event.bit(),
        })
    }

    fn document(&self) -> &Document {
        match self.active {
            GraphTab::Event => &self.event,
            GraphTab::Initialization => &self.initialization,
            GraphTab::Death => &self.death,
        }
    }

    pub fn session(&self) -> &Session {
        &self.document().session
    }

    pub fn session_mut(&mut self) -> &mut Session {
        match self.active {
            GraphTab::Event => &mut self.event.session,
            GraphTab::Initialization => &mut self.initialization.session,
            GraphTab::Death => &mut self.death.session,
        }
    }

    pub fn revision(&self) -> u64 {
        self.session()
            .revision()
            .number()
            .saturating_sub(self.document().baseline.number())
    }

    pub fn is_initial(&self) -> bool {
        self.session().revision() == self.document().baseline
    }

    pub fn open(&mut self, tab: GraphTab) {
        self.active = tab;
        self.opened |= tab.bit();
    }

    pub fn next_open(&self, reverse: bool) -> GraphTab {
        let mut tabs = GraphTab::ALL
            .into_iter()
            .cycle()
            .skip_while(|tab| *tab != self.active)
            .skip(1)
            .take(3)
            .filter(|tab| self.opened & tab.bit() != 0 && *tab != self.active);
        let next = if reverse { tabs.last() } else { tabs.next() };
        match next {
            Some(tab) => tab,
            None => self.active,
        }
    }

    pub fn close(&mut self, tab: GraphTab) {
        let remaining = self.opened & !tab.bit();
        if remaining == 0 {
            return;
        }
        self.opened = remaining;
        if self.active == tab
            && let Some(next) = GraphTab::ALL
                .into_iter()
                .find(|entry| self.opened & entry.bit() != 0)
        {
            self.active = next;
        }
    }
}

fn add(session: &mut Session, kind: Kind, x: i32, y: i32) -> Result<NodeId, GraphError> {
    session
        .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
        .ok_or(GraphError::MissingNode)
}

fn sample(session: &mut Session) -> Result<(), GraphError> {
    let event = add(session, Kind::Damage, 34, 115)?;
    let health = add(session, Kind::Health, 62, 265)?;
    let subtract = add(session, Kind::Subtract, 268, 190)?;
    let setter = add(session, Kind::SetHealth, 493, 112)?;
    let compare = add(session, Kind::Compare, 493, 276)?;
    let branch = add(session, Kind::Branch, 719, 112)?;
    let death = add(session, Kind::Death, 934, 112)?;
    for (a, ap, b, bp) in [
        (event, Pin::Next, setter, Pin::Enter),
        (health, Pin::Value, subtract, Pin::Left),
        (event, Pin::Amount, subtract, Pin::Right),
        (subtract, Pin::Result, setter, Pin::Value),
        (subtract, Pin::Result, compare, Pin::Left),
        (setter, Pin::Next, branch, Pin::Enter),
        (compare, Pin::Result, branch, Pin::Condition),
        (branch, Pin::True, death, Pin::Enter),
    ] {
        session.apply(
            session.revision(),
            Edit::Connect(Endpoint { node: a, pin: ap }, Endpoint { node: b, pin: bp }),
        )?;
    }
    session.add_frame(
        session.revision(),
        "Update player health when damage is received",
        FrameRect::new(Position::new(15, 62), 1135, 365)?,
        &[event, health, subtract, setter, compare, branch, death],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_graphs_are_independent() -> Result<(), GraphError> {
        let mut workspace = Workspace::new()?;
        assert_eq!(workspace.session().graph().nodes().count(), 7);
        assert_eq!(workspace.session().graph().edges().count(), 8);
        assert_eq!(workspace.revision(), 0);
        assert_eq!(workspace.session().graph().frames().count(), 1);
        workspace.open(GraphTab::Initialization);
        assert_eq!(workspace.session().graph().nodes().count(), 2);
        workspace.open(GraphTab::Death);
        assert_eq!(workspace.session().graph().nodes().count(), 1);
        workspace.open(GraphTab::Event);
        assert_eq!(workspace.session().graph().edges().count(), 8);
        workspace.close(GraphTab::Event);
        assert_ne!(workspace.active, GraphTab::Event);
        Ok(())
    }
}
