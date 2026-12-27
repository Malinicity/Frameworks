//! The parameters of a request. A verb takes the ones it knows by name, and
//! what is left over is refused.

use super::contract::{Code, Refusal, Request, Revision, members};
use builder::Json;
use visual::document::GraphId;
use visual::graph::SymbolId;

/// Which part of a list is asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Window {
    pub(crate) offset: usize,
    pub(crate) limit: usize,
}

pub(crate) struct Params {
    left: Vec<(String, Json)>,
}

pub(crate) fn wrong(name: &str, expected: &str) -> Refusal {
    let message = ["The parameter `", name, "` must be ", expected].concat();
    Refusal::new(Code::Malformed, message)
}

fn required<T>(name: &str, held: Option<T>) -> Result<T, Refusal> {
    held.ok_or_else(|| {
        let message = ["The parameter `", name, "` is missing"].concat();
        Refusal::new(Code::Malformed, message)
    })
}

impl Params {
    pub(crate) fn of(request: &Request) -> Self {
        Self {
            left: request.params.clone(),
        }
    }

    /// The members of an object inside of a request, taken in the same way.
    pub(crate) fn within(name: &str, held: Json) -> Result<Self, Refusal> {
        match held {
            Json::Object(_) => members(held).map(|left| Self { left }),
            _ => Err(wrong(name, "an object")),
        }
    }

    pub(crate) fn take(&mut self, name: &str) -> Option<Json> {
        let at = self.left.iter().position(|(held, _)| held == name)?;
        Some(self.left.swap_remove(at).1)
    }

    pub(crate) fn given(&mut self, name: &str) -> Result<Json, Refusal> {
        required(name, self.take(name))
    }

    pub(crate) fn text(&mut self, name: &str) -> Result<String, Refusal> {
        match self.given(name)? {
            Json::Text(held) => Ok(held),
            _ => Err(wrong(name, "text")),
        }
    }

    pub(crate) fn optional_text(&mut self, name: &str) -> Result<Option<String>, Refusal> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Text(held)) => Ok(Some(held)),
            Some(_) => Err(wrong(name, "text")),
        }
    }

    pub(crate) fn flag(&mut self, name: &str) -> Result<Option<bool>, Refusal> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Bool(held)) => Ok(Some(held)),
            Some(_) => Err(wrong(name, "true or false")),
        }
    }

    pub(crate) fn list(&mut self, name: &str) -> Result<Vec<Json>, Refusal> {
        match self.given(name)? {
            Json::List(held) => Ok(held),
            _ => Err(wrong(name, "a list")),
        }
    }

    /// A whole number of either sign, when it is given.
    pub(crate) fn signed(&mut self, name: &str) -> Result<Option<i32>, Refusal> {
        let Some(held) = self.take(name) else {
            return Ok(None);
        };
        let number = held.whole().and_then(|held| i32::try_from(held).ok());
        number
            .map(Some)
            .ok_or_else(|| wrong(name, "a whole number"))
    }

    /// A count of at least 1 and at most `most`, or `otherwise`.
    pub(crate) fn up_to(
        &mut self,
        name: &str,
        otherwise: usize,
        most: usize,
    ) -> Result<usize, Refusal> {
        let held = self.or(name, otherwise)?;
        if held == 0 {
            return Err(wrong(name, "at least 1"));
        }
        if held > most {
            let message = [name, " is at most ", &most.to_string()].concat();
            return Err(Refusal::new(Code::PayloadTooLarge, message));
        }
        Ok(held)
    }

    /// A whole number that is not negative and fits `T`, when it is given.
    pub(crate) fn optional<T: TryFrom<i64>>(&mut self, name: &str) -> Result<Option<T>, Refusal> {
        let Some(held) = self.take(name) else {
            return Ok(None);
        };
        let number = held.whole().filter(|number| *number >= 0);
        let number = number.and_then(|number| T::try_from(number).ok());
        let number = number.ok_or_else(|| wrong(name, "a whole number that is not negative"))?;
        Ok(Some(number))
    }

    /// The same, with what is meant when it is not given.
    fn or<T: TryFrom<i64>>(&mut self, name: &str, otherwise: T) -> Result<T, Refusal> {
        Ok(match self.optional(name)? {
            Some(held) => held,
            None => otherwise,
        })
    }

    pub(crate) fn number<T: TryFrom<i64>>(&mut self, name: &str) -> Result<T, Refusal> {
        let held = self.optional(name)?;
        required(name, held)
    }

    pub(crate) fn graph(&mut self) -> Result<GraphId, Refusal> {
        self.number("graph").map(GraphId::new)
    }

    pub(crate) fn symbol(&mut self) -> Result<SymbolId, Refusal> {
        self.number("symbol").map(SymbolId::new)
    }

    pub(crate) fn node(&mut self) -> Result<Option<usize>, Refusal> {
        self.optional("node")
    }

    /// The same, with what is meant when it is not given.
    pub(crate) fn signed_or(&mut self, name: &str, otherwise: i32) -> Result<i32, Refusal> {
        Ok(match self.signed(name)? {
            Some(held) => held,
            None => otherwise,
        })
    }

    /// The revision the document is expected to still be at.
    pub(crate) fn revision(&mut self) -> Result<Option<Revision>, Refusal> {
        let Some(held) = self.take("revision") else {
            return Ok(None);
        };
        let read = Revision::read(&held);
        let read = read.ok_or_else(|| wrong("revision", "a revision as an answer states it"))?;
        Ok(Some(read))
    }

    /// `offset` and `limit`, of at most `most` items at a time.
    pub(crate) fn window(&mut self, most: usize) -> Result<Window, Refusal> {
        let offset = self.or("offset", 0)?;
        let limit = self.or("limit", most)?;
        if limit == 0 {
            return Err(wrong("limit", "at least 1"));
        }
        if limit > most {
            let message = ["A page holds at most ", &most.to_string(), " items"].concat();
            return Err(Refusal::new(Code::PayloadTooLarge, message));
        }
        Ok(Window { offset, limit })
    }

    /// Refuse what the verb did not take.
    pub(crate) fn end(self) -> Result<(), Refusal> {
        if self.left.is_empty() {
            Ok(())
        } else {
            let why = "The verb does not take one of the parameters";
            Err(Refusal::new(Code::Malformed, why))
        }
    }
}
