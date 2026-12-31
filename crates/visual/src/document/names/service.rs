//! The words of the nodes that do a frequent job of a game.

use super::canonical;
use crate::graph::{AbilityNode, Carrier, Kind, Moved, Service, Severity, Space, SymbolId, Until};

const SERVICE: &str = "do:";

const WORDS: [(Service, &str); 52] = [
    (Service::Find, "get-node"),
    (Service::Spawn, "spawn"),
    (Service::Load, "load"),
    (Service::Slide(Space::Plane), "slide-2d"),
    (Service::Slide(Space::Solid), "slide-3d"),
    (Service::Ray(Space::Plane), "ray-2d"),
    (Service::Ray(Space::Solid), "ray-3d"),
    (Service::Overlap(Space::Plane), "overlap-2d"),
    (Service::Overlap(Space::Solid), "overlap-3d"),
    (Service::Line(Space::Plane), "line-2d"),
    (Service::Line(Space::Solid), "line-3d"),
    (Service::Measure, "measure"),
    (Service::Warn, "warn"),
    (Service::Complain, "error"),
    (Service::Create, "create"),
    (Service::Animate(Until::Started), "animate"),
    (Service::Animate(Until::Ended), "animate-wait"),
    (Service::Sound(Until::Started), "sound"),
    (Service::Sound(Until::Ended), "sound-wait"),
    (
        Service::Change(Moved::Number, Until::Started),
        "tween-number",
    ),
    (
        Service::Change(Moved::Number, Until::Ended),
        "tween-number-wait",
    ),
    (Service::Change(Moved::Plane, Until::Started), "tween-2d"),
    (Service::Change(Moved::Plane, Until::Ended), "tween-2d-wait"),
    (Service::Change(Moved::Solid, Until::Started), "tween-3d"),
    (Service::Change(Moved::Solid, Until::Ended), "tween-3d-wait"),
    (Service::Change(Moved::Color, Until::Started), "tween-color"),
    (
        Service::Change(Moved::Color, Until::Ended),
        "tween-color-wait",
    ),
    (Service::Walk(Space::Plane, Until::Started), "navigate-2d"),
    (
        Service::Walk(Space::Plane, Until::Ended),
        "navigate-2d-wait",
    ),
    (Service::Walk(Space::Solid, Until::Started), "navigate-3d"),
    (
        Service::Walk(Space::Solid, Until::Ended),
        "navigate-3d-wait",
    ),
    (Service::Head(Space::Plane), "head-2d"),
    (Service::Head(Space::Solid), "head-3d"),
    (Service::ShowValue, "show-value"),
    (Service::ShowText, "show-text"),
    (Service::Save, "save"),
    (Service::Restore, "restore"),
    (Service::Delete, "delete-save"),
    (Service::Host(Carrier::Direct), "host"),
    (Service::Host(Carrier::Web), "host-web"),
    (Service::Join(Carrier::Direct), "join"),
    (Service::Join(Carrier::Web), "join-web"),
    (Service::Leave, "leave"),
    (Service::Sender, "sender"),
    (Service::Peer, "own-peer"),
    (Service::Rules, "has-authority"),
    (Service::Entrust, "set-authority"),
    (Service::Selected, "selected"),
    (Service::Rename, "rename-file"),
    (Service::Report(Severity::Info), "report-info"),
    (Service::Report(Severity::Warning), "report-warning"),
    (Service::Report(Severity::Error), "report-error"),
];

pub(super) fn read(word: &str) -> Option<Kind> {
    let rest = word.strip_prefix(SERVICE)?;
    let (word, of) = match rest.split_once(':') {
        Some((word, digits)) => (word, Some(SymbolId::new(canonical(digits)?))),
        None => (rest, None),
    };
    let ability = || {
        AbilityNode::ALL
            .into_iter()
            .find(|held| held.word() == word)
    };
    let service = super::value(&WORDS, word).or_else(|| ability().map(Service::Ability))?;
    service.takes_class(of.is_some()).then_some(())?;
    Some(Kind::Service(service, of))
}

pub(super) fn write(service: Service, of: Option<SymbolId>, out: &mut String) {
    out.push_str(SERVICE);
    match service {
        Service::Ability(node) => out.push_str(node.word()),
        _ => out.push_str(super::name(&WORDS, service).map_or("", |word| word)),
    }
    if let Some(of) = of {
        out.push(':');
        out.push_str(&of.number().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::{Service, read, write};
    use crate::graph::{Kind, SymbolId};

    #[test]
    fn every_job_reads_back_from_its_word() {
        for service in Service::ALL {
            for of in [None, Some(SymbolId::new(12))] {
                let mut word = String::new();
                write(service, of, &mut word);
                let held = service.takes_class(of.is_some());
                let wanted = held.then_some(Kind::Service(service, of));
                assert_eq!(read(&word), wanted, "{word}");
            }
        }
        assert_eq!(read("do:get-node:012"), None);
        assert_eq!(read("do:fly"), None);
    }
}
