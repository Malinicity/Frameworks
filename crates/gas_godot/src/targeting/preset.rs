//! A preset: steps that each take the aim so far and give the next, so that
//! choosing who a power reaches is data that can be read.

use super::request::{Ray, Sweep};
use super::service::{overlap_3d, raycast_3d};
use crate::{AbilitySystemComponent, node_of, with_world};
use gas_core::identity::EntityId;
use gas_core::signals::{Actor, TargetData, TargetHit};
use gas_core::tags::TagQuery;
use godot::classes::Node3D;
use godot::prelude::*;

#[derive(Clone, Debug)]
pub enum Step {
    /// The avatar itself.
    SelectSource,
    /// Every entity within `radius` of the avatar, moved by `offset`.
    SelectAoe {
        radius: f32,
        offset: Vector3,
        mask: u32,
        areas: bool,
    },
    /// The first body in front of the avatar, and where the line lands.
    SelectTrace {
        length: f32,
        offset: Vector3,
        mask: u32,
        keep_impact: bool,
    },
    /// Keep the bodies that are of the engine class, or those that are not.
    FilterByClass { class: StringName, invert: bool },
    /// Keep the bodies whose entity matches the query, or those that do not.
    FilterByTags { query: TagQuery, invert: bool },
    /// Order by distance from the avatar and keep the first `keep`, all when
    /// zero. Places with nobody on them stay.
    SortByDistance { descending: bool, keep: usize },
}

#[derive(Clone, Debug, Default)]
pub struct Preset {
    pub steps: Vec<Step>,
}

struct Source {
    entity: EntityId,
    body: Gd<Node>,
}

fn source_of(component: &Gd<AbilitySystemComponent>) -> Option<Source> {
    let entity = component.bind().entity()?;
    let actor = with_world(|world| world.effect_target(entity)).ok()?;
    Some(Source {
        entity,
        body: node_of(actor)?,
    })
}

fn spatial(source: &Source) -> Option<Gd<Node3D>> {
    source.body.clone().try_cast::<Node3D>().ok()
}

impl Preset {
    pub fn execute(&self, source: &Gd<AbilitySystemComponent>) -> TargetData {
        let mut carried = TargetData::new();
        let Some(source) = source_of(source) else {
            return carried;
        };
        for step in &self.steps {
            carried = step.run(carried, &source);
        }
        carried
    }
}

impl Step {
    fn run(&self, mut carried: TargetData, source: &Source) -> TargetData {
        match self {
            Self::SelectSource => {
                carried.push(TargetHit::body(object(&source.body), Some(source.entity)));
            }
            Self::SelectAoe {
                radius,
                offset,
                mask,
                areas,
            } => {
                let Some((body, world)) =
                    spatial(source).and_then(|body| Some((body.clone(), body.get_world_3d()?)))
                else {
                    return carried;
                };
                let sweep = Sweep {
                    center: body.get_global_position() + *offset,
                    radius: *radius,
                    mask: *mask,
                    areas: *areas,
                    ..Sweep::default()
                };
                for hit in overlap_3d(Some(source.entity), &world, &sweep).hits() {
                    carried.push(*hit);
                }
            }
            Self::SelectTrace {
                length,
                offset,
                mask,
                keep_impact,
            } => {
                let Some((body, world)) =
                    spatial(source).and_then(|body| Some((body.clone(), body.get_world_3d()?)))
                else {
                    return carried;
                };
                let from = body.get_global_position() + *offset;
                let ahead = -body.get_global_basis().col_c().normalized();
                let ray = Ray {
                    from,
                    to: from + ahead * *length,
                    mask: *mask,
                    ..Ray::default()
                };
                for hit in raycast_3d(Some(source.entity), &world, &ray).hits() {
                    carried.push(TargetHit {
                        place: None,
                        ..*hit
                    });
                    if let (true, Some(place)) = (*keep_impact, hit.place) {
                        carried.push(TargetHit::place(place));
                    }
                }
            }
            Self::FilterByClass { class, invert } => {
                filter(&mut carried, *invert, |node| {
                    node.is_class(&class.to_string())
                });
            }
            Self::FilterByTags { query, invert } => {
                filter(&mut carried, *invert, |node| matches_tags(node, query));
            }
            Self::SortByDistance { descending, keep } => {
                return sorted(&carried, source, *descending, *keep);
            }
        }
        carried
    }
}

fn object(node: &Gd<Node>) -> u64 {
    node.instance_id().to_i64().cast_unsigned()
}

/// Drop the bodies for which `matches` equals `invert`.
fn filter(data: &mut TargetData, invert: bool, matches: impl Fn(&Gd<Node>) -> bool) {
    let held: Vec<Actor> = data.colliders().map(|(actor, _)| actor).collect();
    for actor in held {
        let found = node_of(actor).is_some_and(|node| matches(&node));
        if found == invert {
            data.remove(actor);
        }
    }
}

fn matches_tags(node: &Gd<Node>, query: &TagQuery) -> bool {
    let Some(entity) = crate::find_for_node(node).and_then(|held| held.bind().entity()) else {
        return false;
    };
    with_world(|world| world.tags(entity).is_some_and(|tags| query.matches(tags))) == Ok(true)
}

fn distance(actor: Actor, from: Vector3) -> f32 {
    node_of(actor)
        .and_then(|node| node.try_cast::<Node3D>().ok())
        .map_or(f32::INFINITY, |body| {
            body.get_global_position().distance_to(from)
        })
}

/// Insertion order is kept among bodies at the same distance.
fn sorted(data: &TargetData, source: &Source, descending: bool, keep: usize) -> TargetData {
    let Some(from) = spatial(source).map(|body| body.get_global_position()) else {
        return data.clone();
    };
    let mut ordered: Vec<(Actor, f32)> = Vec::new();
    for (actor, _) in data.colliders() {
        let mine = distance(actor, from);
        let mut at = ordered.len();
        for (index, (_, theirs)) in ordered.iter().enumerate() {
            if (mine < *theirs) != descending && (mine - *theirs).abs() > f32::EPSILON * 8.0 {
                at = index;
                break;
            }
        }
        ordered.insert(at, (actor, mine));
    }
    if keep > 0 {
        ordered.truncate(keep);
    }
    let mut answer = TargetData::new();
    for (actor, _) in ordered {
        if let Some(hit) = data.first_hit_for(actor) {
            answer.push(*hit);
        }
    }
    for hit in data.hits().iter().filter(|hit| hit.collider.is_none()) {
        answer.push(*hit);
    }
    answer
}
