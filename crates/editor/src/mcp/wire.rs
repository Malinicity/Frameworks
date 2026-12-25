//! JSON-RPC 2.0 as the stdio transport frames it: one message a line, read
//! within a limit, and written whole.

use crate::api::{members, number, object, text};
use builder::{Json, parse_json};
use std::io::{self, BufRead, ErrorKind, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

pub(super) const PARSE_ERROR: i32 = -32700;
pub(super) const INVALID_REQUEST: i32 = -32600;
pub(super) const METHOD_NOT_FOUND: i32 = -32601;
pub(super) const INVALID_PARAMS: i32 = -32602;
pub(super) const INTERNAL_ERROR: i32 = -32603;

/// One line of the input.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Line {
    Held(Vec<u8>),
    /// Over the limit: it was read past and none of it kept.
    TooLong,
    End,
}

/// The next line of `input`, keeping at most `most` bytes of it.
pub(super) fn line(input: &mut impl BufRead, most: usize) -> io::Result<Line> {
    let mut held = Vec::new();
    let mut over = false;
    loop {
        let buffer = match input.fill_buf() {
            Ok(buffer) => buffer,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if buffer.is_empty() {
            return Ok(match (over, held.is_empty()) {
                (true, _) => Line::TooLong,
                (false, true) => Line::End,
                (false, false) => Line::Held(held),
            });
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let part = buffer.split(|byte| *byte == b'\n').next();
        match part {
            Some(part) if !over && part.len() <= most - held.len() => held.extend_from_slice(part),
            _ => {
                over = true;
                held = Vec::new();
            }
        }
        let used = end.map_or(buffer.len(), |end| end + 1);
        input.consume(used);
        if end.is_some() {
            return Ok(if over {
                Line::TooLong
            } else {
                Line::Held(held)
            });
        }
    }
}

/// What a client sends.
#[derive(Debug, PartialEq)]
pub(super) enum Incoming {
    Request {
        id: Json,
        method: String,
        params: Vec<(String, Json)>,
    },
    Notification {
        method: String,
        params: Vec<(String, Json)>,
    },
    /// An answer. This server asks nothing, so it is left alone.
    Response,
}

/// A message that cannot be taken, and the identity of its request when one
/// could be read.
#[derive(Debug, PartialEq)]
pub(super) struct Fault {
    pub(super) id: Option<Json>,
    pub(super) code: i32,
    pub(super) message: &'static str,
}

fn fault(id: Option<Json>, code: i32, message: &'static str) -> Fault {
    Fault { id, code, message }
}

/// A request is named by text or by a whole number.
fn identity(held: &Json) -> bool {
    match held {
        Json::Text(_) => true,
        Json::Number(digits) => {
            !digits.contains(['.', 'e', 'E']) && held.whole().is_some() && held.write().is_some()
        }
        _ => false,
    }
}

pub(super) fn read(bytes: &[u8]) -> Result<Incoming, Fault> {
    let held = std::str::from_utf8(bytes).ok().and_then(parse_json);
    let held = held.ok_or_else(|| fault(None, PARSE_ERROR, "The message is not JSON"))?;
    let not_one = "The message is not a JSON-RPC 2.0 request";
    let id = held.get("id").filter(|id| identity(id)).cloned();
    let refused = |message| fault(id.clone(), INVALID_REQUEST, message);
    let stated = held.get("id").is_some();
    let members = members(held).map_err(|_| refused(not_one))?;
    let (mut version, mut method, mut params, mut answer) = (None, None, None, false);
    for (name, value) in members {
        match name.as_str() {
            "jsonrpc" => version = Some(value),
            "method" => method = Some(value),
            "params" => params = Some(value),
            "result" | "error" => answer = true,
            _ => {}
        }
    }
    if version.as_ref().and_then(Json::text) != Some("2.0") {
        return Err(refused(not_one));
    }
    let method = match method {
        Some(Json::Text(method)) => method,
        None if answer => return Ok(Incoming::Response),
        _ => return Err(refused(not_one)),
    };
    if stated && id.is_none() {
        return Err(refused("The id must be text or a whole number"));
    }
    let params = match params {
        None => Ok(Vec::new()),
        Some(held) => crate::api::members(held),
    };
    let Some(id) = id else {
        // A notification is never answered, so what cannot be read of it is left out.
        let params = params.into_iter().flatten().collect();
        return Ok(Incoming::Notification { method, params });
    };
    let params = match params {
        Ok(params) => params,
        Err(_) => return Err(fault(Some(id), INVALID_PARAMS, "params must be an object")),
    };
    Ok(Incoming::Request { id, method, params })
}

pub(super) fn result(id: &Json, result: Json) -> Json {
    object([
        ("jsonrpc", text("2.0")),
        ("id", id.clone()),
        ("result", result),
    ])
}

/// A protocol error. Without an identity it states none.
pub(super) fn error(id: Option<&Json>, code: i32, message: &str, data: Option<Json>) -> Json {
    let mut held = Vec::from([
        (String::from("code"), Json::Number(code.to_string().into())),
        (String::from("message"), text(message)),
    ]);
    held.extend(data.map(|data| (String::from("data"), data)));
    let mut members = Vec::from([(String::from("jsonrpc"), text("2.0"))]);
    members.extend(id.map(|id| (String::from("id"), id.clone())));
    members.push((String::from("error"), Json::Object(held)));
    Json::Object(members)
}

/// Lock what a thread that failed may have left: every value here is whole
/// between two operations.
pub(super) fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    match lock.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The output, shared by the thread that reads and the one that works.
pub(super) struct Out<W> {
    writer: Mutex<W>,
    /// A message could not be written: the client is gone.
    lost: AtomicBool,
}

impl<W: Write> Out<W> {
    pub(super) fn new(writer: W) -> Self {
        Self {
            writer: Mutex::new(writer),
            lost: AtomicBool::new(false),
        }
    }

    pub(super) fn send(&self, message: &Json) {
        let Some(mut line) = message.write() else {
            self.lost.store(true, Ordering::Release);
            return;
        };
        line.push('\n');
        let mut writer = held(&self.writer);
        let written = writer
            .write_all(line.as_bytes())
            .and_then(|()| writer.flush());
        if written.is_err() {
            self.lost.store(true, Ordering::Release);
        }
    }

    pub(super) fn lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }
}

/// The error of a request beyond what the server holds at once.
pub(super) fn busy(id: &Json, most: usize) -> Json {
    let held = Some(object([("most", number(most as u64))]));
    error(Some(id), INTERNAL_ERROR, "Too many calls are waiting", held)
}
