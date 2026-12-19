//! The words of the nodes that join a signal to a function.

use super::canonical;
use crate::graph::{Kind, Listen, SymbolId, Tie};

const fn connect(deferred: bool, once: bool) -> Tie {
    Tie::Connect { deferred, once }
}

const WORDS: [(Tie, &str); 7] = [
    (connect(false, false), "connect="),
    (connect(true, false), "connect_deferred="),
    (connect(false, true), "connect_once="),
    (connect(true, true), "connect_deferred_once="),
    (Tie::Disconnect, "disconnect="),
    (Tie::DisconnectAll, "disconnect_all="),
    (Tie::Asks, "is_connected="),
];

pub(super) fn read(word: &str) -> Option<Kind> {
    let found = WORDS.iter().find_map(|(tie, text)| {
        let rest = word.strip_prefix(text)?;
        Some((*tie, rest))
    });
    let (tie, rest) = found?;
    let id = |digits| canonical(digits).map(SymbolId::new);
    let (signal, method) = match rest.split_once(':') {
        Some((signal, method)) => (id(signal)?, Some(id(method)?)),
        None => (id(rest)?, None),
    };
    Some(Kind::Listen(Listen {
        tie,
        signal,
        method,
    }))
}

pub(super) fn write(link: Listen, out: &mut String) {
    let word = WORDS.iter().find(|(tie, _)| *tie == link.tie);
    out.push_str(word.map_or("", |(_, text)| text));
    out.push_str(&link.signal.number().to_string());
    if let Some(method) = link.method {
        out.push(':');
        out.push_str(&method.number().to_string());
    }
}
