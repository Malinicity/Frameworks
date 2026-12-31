//! Typed target requests and their resolution (plan 4). The adapter measures
//! (line of sight, floor, team); this decides. The same call revalidates at
//! commit. No engine handle is ever held here.

use crate::modules::domain_ids::ActorRef;

/// Below this length a direction is refused.
const SHORTEST: f32 = 1e-4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn minus(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    pub fn plus(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    pub fn scaled(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }

    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
}

/// A finite position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidPoint(Vec3);

impl ValidPoint {
    pub fn new(point: Vec3) -> Option<Self> {
        point.is_finite().then_some(Self(point))
    }

    pub fn get(self) -> Vec3 {
        self.0
    }
}

/// A normalized direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitVec3(Vec3);

impl UnitVec3 {
    pub fn new(vector: Vec3) -> Option<Self> {
        let length = vector.length();
        (length.is_finite() && length >= SHORTEST).then(|| Self(vector.scaled(length.recip())))
    }

    pub fn get(self) -> Vec3 {
        self.0
    }

    /// Turned around the vertical axis, for spreads of projectiles.
    pub fn yawed(self, radians: f32) -> Option<Self> {
        let (sin, cos) = radians.sin_cos();
        let Vec3 { x, y, z } = self.0;
        Self::new(Vec3::new(x * cos + z * sin, y, z * cos - x * sin))
    }
}

/// What a player or AI asks for, before anything is checked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetRequest {
    pub point: Option<Vec3>,
    pub target: Option<ActorRef>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResolvedTarget {
    SelfActor,
    Actor(ActorRef),
    Ground(ValidPoint),
    Direction(UnitVec3),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetShape {
    SelfCast,
    Actor,
    Ground,
    Direction,
    /// An actor when one is named, else the direction of the point.
    ActorOrDirection,
}

/// What an action accepts, from its `ActionMotion` row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetRule {
    pub shape: TargetShape,
    pub max_range: f32,
    /// Only for actions that document it: a far point is pulled into range.
    pub clamp_to_range: bool,
}

/// What the adapter measured about the named actor, now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidateFacts {
    pub actor: ActorRef,
    pub position: Vec3,
    pub alive: bool,
    pub hostile: bool,
    pub in_session: bool,
    pub line_of_sight: bool,
}

/// What the adapter measured about the requested point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundFacts {
    /// Navigable floor.
    pub navigable: bool,
    pub line_of_sight: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts {
    pub origin: Vec3,
    pub candidate: Option<CandidateFacts>,
    pub ground: Option<GroundFacts>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetRefusal {
    NoTarget,
    /// Dead, gone, or another life of the named actor.
    Gone,
    Friendly,
    OutOfRange,
    NoLineOfSight,
    NotNavigable,
    NullDirection,
    NotFinite,
}

/// Check a request against current facts.
pub fn resolve(
    rule: TargetRule,
    request: &TargetRequest,
    facts: &Facts,
) -> Result<ResolvedTarget, TargetRefusal> {
    if !facts.origin.is_finite() || !rule.max_range.is_finite() {
        return Err(TargetRefusal::NotFinite);
    }
    match rule.shape {
        TargetShape::SelfCast => Ok(ResolvedTarget::SelfActor),
        TargetShape::Actor => actor(rule, request, facts),
        TargetShape::Ground => ground(rule, request, facts),
        TargetShape::Direction => direction(request, facts),
        TargetShape::ActorOrDirection if request.target.is_some() => actor(rule, request, facts),
        TargetShape::ActorOrDirection => direction(request, facts),
    }
}

fn actor(
    rule: TargetRule,
    request: &TargetRequest,
    facts: &Facts,
) -> Result<ResolvedTarget, TargetRefusal> {
    let target = request.target.ok_or(TargetRefusal::NoTarget)?;
    let seen = facts.candidate.ok_or(TargetRefusal::Gone)?;
    if seen.actor != target || !seen.alive || !seen.in_session {
        return Err(TargetRefusal::Gone);
    }
    if !seen.hostile {
        return Err(TargetRefusal::Friendly);
    }
    if !seen.position.is_finite() {
        return Err(TargetRefusal::NotFinite);
    }
    if seen.position.minus(facts.origin).length() > rule.max_range {
        return Err(TargetRefusal::OutOfRange);
    }
    if !seen.line_of_sight {
        return Err(TargetRefusal::NoLineOfSight);
    }
    Ok(ResolvedTarget::Actor(target))
}

fn point_of(request: &TargetRequest) -> Result<ValidPoint, TargetRefusal> {
    let point = request.point.ok_or(TargetRefusal::NoTarget)?;
    ValidPoint::new(point).ok_or(TargetRefusal::NotFinite)
}

/// The point of a ground request after the range rule: where the adapter must
/// measure `GroundFacts`.
pub fn ground_point(
    rule: TargetRule,
    origin: Vec3,
    request: &TargetRequest,
) -> Result<ValidPoint, TargetRefusal> {
    let point = point_of(request)?;
    let offset = point.get().minus(origin);
    let length = offset.length();
    if length <= rule.max_range {
        return Ok(point);
    }
    if !rule.clamp_to_range || !length.is_finite() {
        return Err(TargetRefusal::OutOfRange);
    }
    let pulled = origin.plus(offset.scaled(rule.max_range / length));
    ValidPoint::new(pulled).ok_or(TargetRefusal::NotFinite)
}

fn ground(
    rule: TargetRule,
    request: &TargetRequest,
    facts: &Facts,
) -> Result<ResolvedTarget, TargetRefusal> {
    let point = ground_point(rule, facts.origin, request)?;
    let seen = facts.ground.ok_or(TargetRefusal::NotNavigable)?;
    if !seen.navigable {
        return Err(TargetRefusal::NotNavigable);
    }
    if !seen.line_of_sight {
        return Err(TargetRefusal::NoLineOfSight);
    }
    Ok(ResolvedTarget::Ground(point))
}

fn direction(request: &TargetRequest, facts: &Facts) -> Result<ResolvedTarget, TargetRefusal> {
    let offset = point_of(request)?.get().minus(facts.origin);
    UnitVec3::new(offset)
        .map(ResolvedTarget::Direction)
        .ok_or(TargetRefusal::NullDirection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::domain_ids::ActorId;

    fn actor_ref(id: u64) -> ActorRef {
        ActorRef {
            id: ActorId(id),
            generation: 0,
        }
    }

    fn request(point: Option<Vec3>, target: Option<ActorRef>) -> TargetRequest {
        TargetRequest { point, target }
    }

    fn rule(shape: TargetShape) -> TargetRule {
        TargetRule {
            shape,
            max_range: 10.0,
            clamp_to_range: false,
        }
    }

    fn facts(candidate: Option<CandidateFacts>) -> Facts {
        Facts {
            origin: Vec3::default(),
            candidate,
            ground: Some(GroundFacts {
                navigable: true,
                line_of_sight: true,
            }),
        }
    }

    #[test]
    fn actor_targets_are_validated_live() {
        let seen = CandidateFacts {
            actor: actor_ref(2),
            position: Vec3::new(3.0, 0.0, 0.0),
            alive: true,
            hostile: true,
            in_session: true,
            line_of_sight: true,
        };
        let ask = request(None, Some(actor_ref(2)));
        let check = |seen| resolve(rule(TargetShape::Actor), &ask, &facts(Some(seen)));
        assert_eq!(check(seen), Ok(ResolvedTarget::Actor(actor_ref(2))));
        let dead = CandidateFacts {
            alive: false,
            ..seen
        };
        assert_eq!(check(dead), Err(TargetRefusal::Gone));
        let friend = CandidateFacts {
            hostile: false,
            ..seen
        };
        assert_eq!(check(friend), Err(TargetRefusal::Friendly));
    }

    #[test]
    fn points_are_ranged_clamped_and_normalized() {
        let far = request(Some(Vec3::new(40.0, 0.0, 0.0)), None);
        let strict = resolve(rule(TargetShape::Ground), &far, &facts(None));
        assert_eq!(strict, Err(TargetRefusal::OutOfRange));
        let clamped = TargetRule {
            clamp_to_range: true,
            ..rule(TargetShape::Ground)
        };
        let point = ground_point(clamped, Vec3::default(), &far).map(ValidPoint::get);
        assert_eq!(point, Ok(Vec3::new(10.0, 0.0, 0.0)));
        let here = request(Some(Vec3::default()), None);
        let null = resolve(rule(TargetShape::Direction), &here, &facts(None));
        assert_eq!(null, Err(TargetRefusal::NullDirection));
        let nan = request(Some(Vec3::new(f32::NAN, 0.0, 0.0)), None);
        let refused = resolve(rule(TargetShape::Direction), &nan, &facts(None));
        assert_eq!(refused, Err(TargetRefusal::NotFinite));
    }
}
