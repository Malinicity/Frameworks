//! The exchange between the running interface and the platform provider.

use super::{Behavior, Collect, Request, Snapshot};
use crate::graph::PinPress;
use crate::studio::Message;
use accesskit::{Affine, NodeId, TreeId, TreeInfo, TreeUpdate};
use iced::advanced::widget::operation::{Focusable, Outcome, TextInput};
use iced::advanced::widget::{Id, Operation, operate};
use iced::{Event, Rectangle, Task, event, mouse, window};
use visual::graph::Endpoint;

#[derive(Clone, Debug)]
pub enum Signal {
    Opened(window::Id),
    Scale(f32),
    /// The operating system provider could not be attached to the window.
    Unavailable,
    Request(Request),
    /// Something that moves or changes controls without a message of its own.
    Stirred,
    Walked(Snapshot),
    /// One end of a connection to make was activated.
    Pin(crate::graph::PinPress),
}

/// Events after which the published tree may be out of date.
pub fn stirred(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    let signal = match event {
        Event::Window(window::Event::Rescaled(scale)) => Signal::Scale(scale),
        Event::Window(window::Event::Resized(_))
        | Event::Mouse(mouse::Event::WheelScrolled { .. } | mouse::Event::ButtonReleased(_))
        | Event::Keyboard(iced::keyboard::Event::KeyReleased { .. }) => Signal::Stirred,
        _ => return None,
    };
    Some(Message::Access(signal))
}

/// Starts answering for a window that exists but has not been shown yet.
pub fn open<T: Send + 'static>(
    id: window::Id,
    then: impl Fn(Signal) -> T + Send + 'static,
) -> Task<T> {
    let (sender, requests) = iced::futures::channel::mpsc::unbounded();
    #[cfg(windows)]
    let attach = window::run(id, move |window| super::platform::attach(window, sender));
    #[cfg(not(windows))]
    let attach = {
        drop(sender);
        Task::done(true)
    };
    let show = attach.then(move |attached| {
        let report = if attached {
            Task::none()
        } else {
            Task::done(Signal::Unavailable)
        };
        Task::batch([
            window::set_mode(id, window::Mode::Windowed),
            window::scale_factor(id).map(Signal::Scale),
            report,
        ])
    });
    let asked = Task::run(requests, Signal::Request);
    Task::batch([show, asked]).map(then)
}

/// Gives the keyboard to one text field and takes it from every other widget.
struct Reach {
    target: usize,
    fields: usize,
    reached: bool,
}

impl Operation for Reach {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text_input(&mut self, _: Option<&Id>, _: Rectangle, _: &mut dyn TextInput) {
        self.reached = self.fields == self.target;
        self.fields += 1;
    }

    fn focusable(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
        if std::mem::take(&mut self.reached) {
            state.focus();
        } else {
            state.unfocus();
        }
    }

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

pub enum Join {
    Started,
    Abandoned,
    Ready(Endpoint, Endpoint),
}

#[derive(Debug, Default)]
pub struct Bridge {
    window: Option<window::Id>,
    scale: f32,
    published: Snapshot,
    /// The control assistive technology is on, when it is not a text field.
    cursor: Option<NodeId>,
    /// The first end of a connection being made.
    pending: Option<PinPress>,
}

impl Bridge {
    pub fn opened(&mut self, id: window::Id) -> Task<Message> {
        self.window = Some(id);
        self.scale = 1.0;
        open(id, Message::Access)
    }

    /// A client has connected. Scale changes are only followed from now on, so
    /// the current one is read before the first walk.
    pub fn activated(&self) -> Task<Message> {
        match self.window {
            Some(id) => window::scale_factor(id).map(|scale| Message::Access(Signal::Scale(scale))),
            None => Task::none(),
        }
    }

    pub fn rescale(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// Walks the interface as it is now, if anyone is listening.
    pub fn refresh(&self) -> Task<Message> {
        if !super::active() {
            return Task::none();
        }
        operate(Collect::default()).map(|snapshot| Message::Access(Signal::Walked(snapshot)))
    }

    pub fn publish(&mut self, snapshot: Snapshot) -> Task<Message> {
        self.published = snapshot;
        self.send()
    }

    fn send(&self) -> Task<Message> {
        let Some(id) = self.window else {
            return Task::none();
        };
        let mut nodes = self.published.nodes.clone();
        if let Some((_, root)) = nodes.first_mut() {
            root.set_transform(Affine::scale(f64::from(self.scale)));
        }
        let present = |node: &NodeId| nodes.iter().any(|(id, _)| id == node);
        let cursor = self.cursor.filter(present);
        let focus = cursor.or(self.published.focused);
        let update = TreeUpdate {
            focus: match focus {
                Some(node) => node,
                None => super::collect::ROOT,
            },
            nodes,
            tree: Some(TreeInfo::new(super::collect::ROOT)),
            tree_id: TreeId::ROOT,
        };
        #[cfg(windows)]
        return window::run(id, move |_| super::platform::publish(update)).discard();
        #[cfg(not(windows))]
        {
            drop((id, update));
            Task::none()
        }
    }

    /// Takes one activated end. Returns the output and input once there are both.
    pub fn join(&mut self, pin: PinPress) -> Join {
        match self.pending.take() {
            Some(first) if first.tab == pin.tab && first.revision == pin.revision => {
                if first.endpoint == pin.endpoint && first.output == pin.output {
                    return Join::Abandoned;
                }
                match (first.output, pin.output) {
                    (true, false) => return Join::Ready(first.endpoint, pin.endpoint),
                    (false, true) => return Join::Ready(pin.endpoint, first.endpoint),
                    _ => {}
                }
            }
            _ => {}
        }
        self.pending = Some(pin);
        Join::Started
    }

    fn behavior(&self, node: NodeId) -> Option<&Behavior> {
        let mut behaviors = self.published.behaviors.iter();
        behaviors.find_map(|(id, behavior)| (*id == node).then_some(behavior))
    }

    /// The message a press stands for.
    pub fn pressed(&self, node: NodeId) -> Option<Message> {
        match self.behavior(node)? {
            Behavior::Press(message) => Some(message.as_ref().clone()),
            Behavior::Field(_) => None,
        }
    }

    pub fn focus(&mut self, node: NodeId) -> Task<Message> {
        match self.behavior(node) {
            Some(Behavior::Field(field)) => {
                let reach = Reach {
                    target: *field,
                    fields: 0,
                    reached: false,
                };
                self.cursor = None;
                operate(reach).discard().chain(self.refresh())
            }
            Some(Behavior::Press(_)) => {
                self.cursor = Some(node);
                self.send()
            }
            None => Task::none(),
        }
    }
}
