//! Requests from assistive technology, carried out as ordinary messages.

use super::{Message, Studio};
use crate::access::{Join, Request, Signal};
use iced::Task;
use visual::graph::Edit;

impl Studio {
    pub(super) fn assist(&mut self, signal: Signal) -> Task<Message> {
        match signal {
            Signal::Opened(id) => self.bridge.opened(id),
            Signal::Unavailable => {
                self.status = "Screen reader support could not be started";
                Task::none()
            }
            Signal::Scale(scale) => {
                self.bridge.rescale(scale);
                self.bridge.refresh()
            }
            Signal::Stirred => self.bridge.refresh(),
            Signal::Request(Request::Activated) => self.bridge.activated(),
            Signal::Walked(snapshot) => self.bridge.publish(snapshot),
            Signal::Pin(pin) => match self.bridge.join(pin) {
                Join::Started => {
                    self.status = if pin.output {
                        "Connection started · choose an input pin"
                    } else {
                        "Connection started · choose an output pin"
                    };
                    Task::none()
                }
                Join::Abandoned => {
                    self.status = "Connection abandoned";
                    Task::none()
                }
                Join::Ready(from, to) => self.update(Message::Commit(
                    pin.tab,
                    pin.revision,
                    Edit::Connect(from, to),
                )),
            },
            Signal::Request(Request::Focus(node)) => self.bridge.focus(node),
            Signal::Request(Request::Press(node)) => match self.bridge.pressed(node) {
                Some(message) => Task::batch([self.update(message), self.bridge.refresh()]),
                None => Task::none(),
            },
        }
    }
}

#[cfg(test)]
mod tests;
