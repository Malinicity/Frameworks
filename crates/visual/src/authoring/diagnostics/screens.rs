//! What a widget or a state machine lacks, or names and does not have.

use super::{Code, Diagnostic};
use crate::authoring::Authoring;
use crate::semantic::{AnimationFault, Held, WidgetFault};

impl Authoring {
    /// One finding for each, about the content; its `faults` say which part.
    pub(super) fn check_screens(&self, found: &mut Vec<Diagnostic>) {
        let Some((graph, _)) = self.graphs().next() else {
            return;
        };
        let symbols = &self.symbols;
        for content in &symbols.contents {
            let codes: Vec<Code> = match &content.what {
                Held::Widget(widget) => {
                    let faults = widget.faults(|id| symbols.function(id).is_some());
                    let codes = faults.into_iter().map(|fault| match fault {
                        WidgetFault::Focus { .. } => Code::MissingFocusTarget,
                        WidgetFault::Handler { .. } => Code::MissingHandler,
                    });
                    codes.collect()
                }
                Held::Animation(animation) => {
                    let faults = animation.faults().into_iter();
                    let codes = faults.map(|fault| match fault {
                        AnimationFault::Clip(_) | AnimationFault::Mark(_) => Code::MissingClip,
                        AnimationFault::Source(_) | AnimationFault::Target(_) => {
                            Code::MissingAnimationState
                        }
                        AnimationFault::Parameter(_) => Code::MissingAnimationParameter,
                    });
                    codes.collect()
                }
                _ => continue,
            };
            found.extend(codes.into_iter().map(|code| Diagnostic {
                code,
                graph,
                node: None,
                pin: None,
                symbol: Some(content.id),
            }));
        }
    }
}
