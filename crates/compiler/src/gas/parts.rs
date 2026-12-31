//! The rows beside an effect: the tags it carries, asks for and acts on in
//! `EffectTag`, the abilities it grants in `EffectGrant` and the cues it plays
//! in `EffectCue`. Each row names its effect.

use crate::emit::quoted;
use crate::relations;
use crate::rows::{has, table, text};
use visual::semantic::{Structure, Symbols, Table};

const WRONG: &str = "A field of an effect row has the wrong kind of value.";
const SEVERAL: &str = "A document holds one table of each kind of effect row.";
const INSTANT: &str =
    "An instant effect does not stay, so it cannot grant, give immunity or block abilities.";

/// What the tag of an `EffectTag` row is to its effect.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Asset,
    Grant,
    Require,
    Forbid,
    OngoingRequire,
    OngoingForbid,
    RemovalRequire,
    RemovalForbid,
    Immunity,
    Remove,
    BlockAbilities,
    CancelAbilities,
}

fn role(name: &str) -> Result<Role, &'static str> {
    Ok(match name {
        "Asset" => Role::Asset,
        "Grant" => Role::Grant,
        "Require" => Role::Require,
        "Forbid" => Role::Forbid,
        "OngoingRequire" => Role::OngoingRequire,
        "OngoingForbid" => Role::OngoingForbid,
        "RemovalRequire" => Role::RemovalRequire,
        "RemovalForbid" => Role::RemovalForbid,
        "Immunity" => Role::Immunity,
        "Remove" => Role::Remove,
        "BlockAbilities" => Role::BlockAbilities,
        "CancelAbilities" => Role::CancelAbilities,
        _ => {
            return Err(
                "Role of an effect tag is Asset, Grant, Require, Forbid, OngoingRequire, OngoingForbid, RemovalRequire, RemovalForbid, Immunity, Remove, BlockAbilities or CancelAbilities.",
            );
        }
    })
}

/// The rows of the three tables, each held to what it names.
#[derive(Default)]
pub(super) struct Parts<'a> {
    tags: Vec<(&'a str, Role, &'a str)>,
    grants: Vec<(&'a str, &'a str)>,
    cues: Vec<(&'a str, &'a str)>,
}

/// The one table of this structure, unless it is a structure of the game's own, with
/// every name of its rows found.
fn found<'a>(
    symbols: &'a Symbols,
    name: &str,
) -> Result<Option<(&'a Structure, &'a Table)>, &'static str> {
    let found = table(symbols, name, SEVERAL)?.filter(|(structure, _)| has(structure, "Effect"));
    if let Some((structure, held)) = found {
        relations::admit(symbols, structure, &held.rows, |_| true)?;
    }
    Ok(found)
}

/// The rows of a table that pairs an effect with what `column` names; `twice` refuses
/// the same pair again.
fn pairs<'a>(
    symbols: &'a Symbols,
    name: &str,
    column: &str,
    twice: &'static str,
) -> Result<Vec<(&'a str, &'a str)>, &'static str> {
    let mut out = Vec::new();
    let Some((structure, held)) = found(symbols, name)? else {
        return Ok(out);
    };
    for row in &held.rows {
        let effect = text(structure, &row.value, "Effect", WRONG)?;
        let other = text(structure, &row.value, column, WRONG)?;
        if out.contains(&(effect, other)) {
            return Err(twice);
        }
        out.push((effect, other));
    }
    Ok(out)
}

/// The rows of `EffectTag`, `EffectGrant` and `EffectCue` of a document.
pub(super) fn parts(symbols: &Symbols) -> Result<Parts<'_>, &'static str> {
    let mut out = Parts {
        grants: pairs(
            symbols,
            "EffectGrant",
            "Ability",
            "Two rows give an effect the same ability.",
        )?,
        cues: pairs(
            symbols,
            "EffectCue",
            "Tag",
            "Two rows give an effect the same cue.",
        )?,
        tags: Vec::new(),
    };
    let Some((structure, held)) = found(symbols, "EffectTag")? else {
        return Ok(out);
    };
    for row in &held.rows {
        let effect = text(structure, &row.value, "Effect", WRONG)?;
        let role = role(text(structure, &row.value, "Role", WRONG)?)?;
        let tag = text(structure, &row.value, "Tag", WRONG)?;
        if out.tags.contains(&(effect, role, tag)) {
            return Err("Two rows give an effect the same tag in the same role.");
        }
        out.tags.push((effect, role, tag));
    }
    Ok(out)
}

pub(crate) fn tag_list(tags: &[&str]) -> String {
    let found: Vec<String> = tags
        .iter()
        .map(|tag| ["table.find(", &quoted(tag), ")?"].concat())
        .collect();
    ["vec![", &found.join(", "), "]"].concat()
}

/// A condition on tags, with the one condition that may be nested in it.
pub(crate) fn expression(operator: &str, tags: &[&str], nested: Option<String>) -> String {
    let nested = nested.map_or_else(
        || "Vec::new()".to_owned(),
        |one| ["vec![", &one, "]"].concat(),
    );
    [
        "gas_core::tags::TagQueryExpression { operator: gas_core::tags::Operator::",
        operator,
        ", tags: ",
        &tag_list(tags),
        ", expressions: ",
        &nested,
        " }",
    ]
    .concat()
}

pub(crate) fn query(expression: &str) -> String {
    ["gas_core::tags::TagQuery::new(", expression, ")"].concat()
}

/// The application requirement: every tag of `required`, none of `forbidden`.
/// The query of what is required and forbidden together, none when both are empty.
fn asked(required: &[&str], forbidden: &[&str]) -> Option<String> {
    let none = (!forbidden.is_empty()).then(|| expression("NoneOf", forbidden, None));
    if required.is_empty() {
        return none.map(|none| query(&none));
    }
    Some(query(&expression("AllOf", required, none)))
}

/// The requirements component: what the target is asked at application, what keeps the
/// effect on, and what takes it away. None when the effect asks nothing.
fn requirements(queries: [Option<String>; 3]) -> Option<String> {
    if queries.iter().all(Option::is_none) {
        return None;
    }
    let [application, ongoing, removal] = queries.map(|held| match held {
        Some(held) => held,
        None => "gas_core::tags::TagQuery::default()".to_owned(),
    });
    Some(
        [
            "gas_core::effects::Component::Requirements { application: ",
            &application,
            ", ongoing: ",
            &ongoing,
            ", removal: ",
            &removal,
            " }",
        ]
        .concat(),
    )
}

impl<'a> Parts<'a> {
    fn of(&self, effect: &str, role: Role) -> Vec<&'a str> {
        self.tags
            .iter()
            .filter(|row| row.0 == effect && row.1 == role)
            .map(|row| row.2)
            .collect()
    }

    /// The components of `effect`, in the order the core judges and applies them.
    /// `granted` is the tag of its `Grants` column, `chance` its chance.
    pub(super) fn components(
        &self,
        effect: &str,
        lasting: bool,
        granted: &str,
        chance: Option<String>,
    ) -> Result<Vec<String>, &'static str> {
        let abilities: Vec<&str> = self
            .grants
            .iter()
            .filter(|row| row.0 == effect)
            .map(|row| row.1)
            .collect();
        let rows = self.of(effect, Role::Grant);
        let immunity = self.of(effect, Role::Immunity);
        let blocked = self.of(effect, Role::BlockAbilities);
        let holds = [&rows, &immunity, &blocked, &abilities];
        if !lasting && holds.iter().any(|held| !held.is_empty()) {
            return Err(INSTANT);
        }
        let while_there = [
            Role::OngoingRequire,
            Role::OngoingForbid,
            Role::RemovalRequire,
            Role::RemovalForbid,
        ];
        if !lasting
            && while_there
                .iter()
                .any(|role| !self.of(effect, *role).is_empty())
        {
            return Err("An instant effect does not stay, so it takes no Ongoing or Removal row.");
        }
        let mut out = Vec::new();
        let component = |kind: &str, held: &str| {
            ["gas_core::effects::Component::", kind, "(", held, ")"].concat()
        };
        let asset = self.of(effect, Role::Asset);
        if !asset.is_empty() {
            out.push(component("AssetTags", &tag_list(&asset)));
        }
        let mut target: Vec<&str> = (!granted.is_empty())
            .then_some(granted)
            .into_iter()
            .collect();
        if rows.contains(&granted) {
            return Err("An effect is granted a tag once: in Grants or in a row of EffectTag.");
        }
        target.extend(rows.iter().copied());
        if !target.is_empty() {
            out.push(component("TargetTags", &tag_list(&target)));
        }
        let pair = |require, forbid| asked(&self.of(effect, require), &self.of(effect, forbid));
        out.extend(requirements([
            pair(Role::Require, Role::Forbid),
            pair(Role::OngoingRequire, Role::OngoingForbid),
            pair(Role::RemovalRequire, Role::RemovalForbid),
        ]));
        out.extend(chance);
        let any = |tags: &[&str]| query(&expression("AnyOf", tags, None));
        if !blocked.is_empty() {
            out.push(component("BlockAbilities", &any(&blocked)));
        }
        let cancelled = self.of(effect, Role::CancelAbilities);
        if !cancelled.is_empty() {
            out.push(component("CancelAbilities", &any(&cancelled)));
        }
        if !abilities.is_empty() {
            let grants: Vec<String> = abilities
                .iter()
                .map(|ability| {
                    [
                        "gas_core::effects::AbilityGrant { ability: gas_core::identity::DefinitionId::from_path(",
                        &quoted(ability),
                        ")?, level: None, input: None, removal: gas_core::effects::GrantRemoval::CancelAndRemove }",
                    ]
                    .concat()
                })
                .collect();
            let grants = ["vec![", &grants.join(", "), "]"].concat();
            out.push(component("GrantAbilities", &grants));
        }
        for (kind, tags) in [
            ("Immunity", immunity),
            ("RemoveOther", self.of(effect, Role::Remove)),
        ] {
            if !tags.is_empty() {
                let matched = [
                    "gas_core::effects::EffectQuery { asset_tags: ",
                    &any(&tags),
                    ", ..gas_core::effects::EffectQuery::default() }",
                ]
                .concat();
                out.push(component(kind, &matched));
            }
        }
        Ok(out)
    }

    /// The statement that binds the cues of `effect`: once for an instant one,
    /// while it is there for the rest, and at each period of a periodic one.
    pub(super) fn cues(&self, effect: &str, lasting: bool, periodic: bool) -> String {
        let kinds: &[&str] = match (lasting, periodic) {
            (false, _) => &["OnApplication"],
            (true, false) => &["Persistent"],
            (true, true) => &["Persistent", "OnPeriodic"],
        };
        let mut bound = Vec::new();
        for (_, tag) in self.cues.iter().filter(|row| row.0 == effect) {
            for kind in kinds {
                bound.push(
                    [
                        "gas_core::effects::CueBinding { tag: table.find(",
                        &quoted(tag),
                        ")?, kind: gas_core::effects::CueKind::",
                        kind,
                        ", magnitude_attribute: None, min_level: 0.0, max_level: 0.0, local_only: false }",
                    ]
                    .concat(),
                );
            }
        }
        if bound.is_empty() {
            return String::new();
        }
        ["    effect.cues = vec![", &bound.join(", "), "];\n"].concat()
    }
}
