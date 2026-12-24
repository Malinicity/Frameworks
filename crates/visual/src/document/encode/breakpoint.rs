//! What a breakpoint does, in the words of its node's line. A breakpoint that
//! only stops says nothing here.

use super::Writer;
use crate::document::names::write_pin;
use crate::graph::{Constant, Hits, Trigger, Watched};

impl Writer {
    /// Whether every value it reads could be written.
    pub(super) fn trigger(&mut self, trigger: &Trigger) -> bool {
        if trigger.off {
            self.word(" off");
        }
        if let Some(condition) = trigger.condition {
            self.word(" when ");
            if !self.watched(condition.value) {
                return false;
            }
            let ty = match condition.against {
                Constant::Integer(_) => "integer",
                Constant::Float(_) => "float",
                Constant::Boolean(_) => "boolean",
            };
            self.word(" ").word(condition.compare.sign());
            self.word(" ").word(ty);
            self.word(" ").word(&condition.against.written());
        }
        if let Some(hits) = trigger.hits {
            let how = match hits {
                Hits::Exactly(_) => "exactly",
                Hits::From(_) => "from",
                Hits::Every(_) => "every",
            };
            self.word(" hits ").word(how);
            self.word(" ").number(hits.number());
        }
        let Some(log) = &trigger.log else {
            return true;
        };
        self.word(" log ").text(&log.text);
        log.values.iter().all(|held| {
            self.word(" show ");
            self.watched(*held)
        })
    }

    fn watched(&mut self, watched: Watched) -> bool {
        match watched {
            Watched::Output { node, pin } => {
                self.word("output ").number(node);
                self.word(" ");
                write_pin(pin, &mut self.0)
            }
            Watched::Variable(id) => {
                self.word("variable ").number(id.number());
                true
            }
        }
    }
}
