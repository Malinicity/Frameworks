//! Identities and closed catalogs of the game. Engine independent: nothing here
//! derives from a memory address, a mutable array index or an engine instance id.

use crate::data;

/// Never reused within a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorId(pub u64);

/// One life of one actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorRef {
    pub id: ActorId,
    pub generation: u32,
}

/// The scenes of the world, in the order they are reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sector {
    Refuge,
    SectorA,
}

impl From<data::Sector> for Sector {
    fn from(held: data::Sector) -> Self {
        match held {
            data::Sector::Refuge => Self::Refuge,
            data::Sector::A => Self::SectorA,
        }
    }
}

/// A place a save restores to, marked in its sector's scene under this name:
/// the `SafeAnchor` of an `Encounter` row, or a row of the `Anchor` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorId {
    name: String,
    sector: Sector,
}

impl AnchorId {
    pub fn from_name(name: &str) -> Option<Self> {
        let safe = data::encounter::names()
            .iter()
            .filter_map(|row| data::encounter::row(row))
            .find(|row| row.safe_anchor == name)
            .map(|row| row.sector);
        let sector = safe.or_else(|| data::anchor::row(name).map(|row| row.sector))?;
        Some(Self {
            name: name.to_owned(),
            sector: sector.into(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn sector(&self) -> Sector {
        self.sector
    }
}

/// A row of the `Encounter` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EncounterId(&'static str);

impl EncounterId {
    /// Every encounter, in the order of the table.
    pub fn all() -> impl Iterator<Item = Self> {
        data::encounter::names().iter().copied().map(Self)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().find(|id| id.0 == name)
    }

    pub fn name(self) -> &'static str {
        self.0
    }

    /// An id no table holds, for tests of rules that read no row.
    #[cfg(test)]
    pub fn synthetic(name: &'static str) -> Self {
        Self(name)
    }
}

/// The sector the `Encounter` row of an encounter names; none without the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed(pub Option<Sector>);

impl PartialEq<Sector> for Placed {
    fn eq(&self, sector: &Sector) -> bool {
        self.0 == Some(*sector)
    }
}

impl EncounterId {
    pub fn sector(self) -> Placed {
        Placed(data::encounter::row(self.name()).map(|row| row.sector.into()))
    }
}

/// Stable across loads: encounter plus ordinal of the spawn in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpawnId {
    pub encounter: EncounterId,
    pub ordinal: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_places_its_encounter_and_anchors() {
        assert!(EncounterId::all().all(|id| id.sector().0.is_some()));
        assert!(EncounterId::all().all(|id| {
            data::encounter::row(id.name())
                .and_then(|row| AnchorId::from_name(&row.safe_anchor))
                .is_some()
        }));
        assert!(data::anchor::names()
            .iter()
            .all(|name| AnchorId::from_name(name).is_some()));
    }
}
