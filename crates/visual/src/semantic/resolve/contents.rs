//! The contracts of the nodes that read a table or play a timeline.

use super::{data, title};
use crate::graph::{Contract, DataType, Element, Float, Kind, Literal, Pin, PinSpec, ValueType};
use crate::semantic::Symbols;

/// What a timeline is told through the inputs of its node.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Command {
    Play,
    PlayFromStart,
    Reverse,
    ReverseFromEnd,
    Stop,
    SetTime,
    SetRate,
}

/// The names of the row to find.
const ROW_NAME: &str = "Name";
/// Whether the table has a row of the name.
pub const FOUND: Pin = Pin::Slot(0);
/// Where a timeline goes on each step it moves in, and once it ends.
pub const UPDATED: Pin = Pin::Next;
pub const FINISHED: Pin = Pin::Completed;

const START: Literal = Literal::Float(Float::ZERO);
const NORMAL: Literal = Literal::Float(Float::ONE);

impl Command {
    pub const ALL: [Self; 7] = [
        Self::Play,
        Self::PlayFromStart,
        Self::Reverse,
        Self::ReverseFromEnd,
        Self::Stop,
        Self::SetTime,
        Self::SetRate,
    ];

    pub const fn pin(self) -> Pin {
        match self {
            Self::Play => Pin::Enter,
            Self::PlayFromStart => Pin::Slot(0),
            Self::Reverse => Pin::Slot(1),
            Self::ReverseFromEnd => Pin::Slot(2),
            Self::Stop => Pin::Slot(3),
            Self::SetTime => Pin::Slot(4),
            Self::SetRate => Pin::Slot(6),
        }
    }

    pub fn of(pin: Pin) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.pin() == pin)
    }

    /// The one that takes the number of an input.
    pub fn taking(pin: Pin) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.takes() == Some(pin))
    }

    /// The input with the number it takes.
    pub const fn takes(self) -> Option<Pin> {
        match self {
            Self::SetTime => Some(Pin::Slot(5)),
            Self::SetRate => Some(Pin::Slot(7)),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::PlayFromStart => "Play from start",
            Self::Reverse => "Reverse",
            Self::ReverseFromEnd => "Reverse from end",
            Self::Stop => "Stop",
            Self::SetTime => "Set time",
            Self::SetRate => "Set rate",
        }
    }
}

/// The value an input of a timeline has while nothing is connected to it.
pub(in crate::semantic) fn given(pin: Pin) -> Option<&'static Literal> {
    if Command::SetRate.takes() == Some(pin) {
        return Some(&NORMAL);
    }
    (Command::SetTime.takes() == Some(pin)).then_some(&START)
}

impl Symbols {
    pub(super) fn content_contract(&self, kind: Kind) -> Option<Contract> {
        let number = DataType::Float.value();
        Some(match kind {
            Kind::Row(id) => {
                let held = self.content(id)?;
                let of = self.structure(held.table()?.of)?;
                Contract::resolved(
                    &title("Get row of ", &held.name),
                    Vec::from([PinSpec::named(Pin::Value, DataType::Text.value(), ROW_NAME)]),
                    Vec::from([
                        PinSpec::named(FOUND, DataType::Boolean.value(), "Found"),
                        PinSpec::named(Pin::Result, DataType::Struct(of.id).value(), &of.name),
                    ]),
                )
            }
            Kind::Rows(id) => {
                let held = self.content(id)?;
                held.table()?;
                Contract::resolved(
                    &title("Row names of ", &held.name),
                    Vec::new(),
                    Vec::from([data(Pin::Result, DataType::List(Element::Text))]),
                )
            }
            Kind::Timeline(id) => {
                let held = self.content(id)?;
                let timeline = held.timeline()?;
                let mut inputs = Vec::new();
                for command in Command::ALL {
                    let way = ValueType::Execution;
                    inputs.push(PinSpec::named(command.pin(), way, command.label()));
                    if let Some(pin) = command.takes() {
                        let label = if command == Command::SetTime {
                            "New time"
                        } else {
                            "Rate"
                        };
                        inputs.push(PinSpec::named(pin, number, label));
                    }
                }
                let mut outputs = Vec::from([
                    PinSpec::named(UPDATED, ValueType::Execution, "Update"),
                    PinSpec::named(FINISHED, ValueType::Execution, "Finished"),
                ]);
                let tracks = timeline.tracks.iter();
                outputs.extend(
                    tracks.map(|held| PinSpec::named(held.pin(), held.sort.value(), &held.name)),
                );
                outputs.push(PinSpec::named(Pin::Value, number, "Time"));
                Contract::resolved(&held.name, inputs, outputs)
            }
            _ => return None,
        })
    }
}
