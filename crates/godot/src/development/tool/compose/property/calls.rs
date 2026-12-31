//! The call method track of a node: what is called on it as the clip passes each time, held to
//! the arguments its method declares. `[node, [[time, method, [value]]]]`.

use super::super::act::{find, text};
use super::super::{Refused, Scene, Stop, refuse_property};
use super::keyed::{added, list, seconds};
use super::kinds::{Kind, converted, kind};
use godot::classes::animation::{FindMode, TrackType};
use godot::classes::{Animation, Node};
use godot::prelude::*;
use godot::register::info::MethodFlags;

/// What the engine says of the method `name` of a node.
fn declared(node: &Gd<Node>, name: &str) -> Option<VarDictionary> {
    node.get_method_list().iter_shared().find(|method| {
        method
            .get("name")
            .is_some_and(|held| held.to_string() == name)
    })
}

fn items(method: &VarDictionary, key: &str) -> VarArray {
    let held = method.get(key).into_iter();
    // The list of parameters is typed by the engine, the list of defaults is not.
    held.flat_map(|held| match held.try_to::<Array<VarDictionary>>() {
        Ok(typed) => typed.iter_shared().map(|item| item.to_variant()).collect(),
        Err(_) => held
            .try_to::<VarArray>()
            .into_iter()
            .flat_map(|held| held.iter_shared().collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    })
    .collect()
}

/// The values of one call, each as the parameter it fills takes it.
fn arguments(
    scene: &Scene,
    target: &Gd<Node>,
    method: &VarDictionary,
    given: &VarArray,
) -> Result<Option<VarArray>, Stop> {
    let parameters = items(method, "args");
    let defaulted = items(method, "default_args").len();
    let flags = method
        .get("flags")
        .and_then(|held| held.try_to::<i64>().ok());
    let open = flags.is_some_and(|held| held & MethodFlags::VARARG.ord() as i64 != 0);
    let least = parameters.len().saturating_sub(defaulted);
    if given.len() < least || (given.len() > parameters.len() && !open) {
        return Ok(None);
    }
    let mut made = VarArray::new();
    for index in 0..given.len() {
        let value = list(given, index)?;
        let parameter = parameters.get(index);
        let parameter = parameter.and_then(|held| held.try_to::<VarDictionary>().ok());
        let typed = parameter.filter(|held| {
            held.get("type")
                .and_then(|held| held.try_to::<i64>().ok())
                .is_some_and(|held| held != i64::from(VariantType::NIL.ord()))
        });
        let wanted = match typed {
            Some(held) => kind(&held),
            None => Kind::said(&text(&value, 0)?),
        };
        let Some(held) = converted(scene, Some(target), &wanted, &value)? else {
            return Ok(None);
        };
        made.push(&held);
    }
    Ok(Some(made))
}

/// Add calls of one node to its call method track in `clip`, made when it has none: a node has
/// one, however many times it is listed.
pub(super) fn track(
    scene: &Scene,
    base: &Gd<Node>,
    clip: &mut Gd<Animation>,
    held: &VarArray,
    length: f64,
) -> Result<(), Stop> {
    let at = text(held, 0)?;
    let target = find(scene, &at)?;
    let path = base.get_path_to(&target).to_string();
    let known = clip.find_track(&NodePath::from(&path), TrackType::METHOD);
    let index = if known < 0 {
        added(clip, TrackType::METHOD, &path)
    } else {
        known
    };
    let calls = list(held, 1)?;
    for place in 0..calls.len() {
        let call = list(&calls, place)?;
        let (time, name) = (seconds(&call, 0)?, text(&call, 1)?);
        let method = declared(&target, &name).ok_or_else(|| {
            Stop::Refused(Refused {
                code: "no_method",
                fields: vec![("node", at.clone()), ("method", name.clone())],
            })
        })?;
        // The engine keeps one key of a track at a time, so a second would replace the first.
        let unfit = || refuse_property("bad_value", &at, &name);
        let taken = clip.track_find_key_ex(index, time);
        if !(0.0..=length).contains(&time) || taken.find_mode(FindMode::APPROX).done() >= 0 {
            return Err(unfit());
        }
        let given = arguments(scene, &target, &method, &list(&call, 2)?)?;
        let mut key = VarDictionary::new();
        key.set("method", &StringName::from(name.as_str()).to_variant());
        key.set("args", &given.ok_or_else(unfit)?.to_variant());
        clip.track_insert_key(index, time, &key.to_variant());
    }
    Ok(())
}
