//! What a warmed cue asks of the Rust allocator, from the call that plays it to
//! whatever receives it: nobody, a handler, the method of its target, a scene.

use crate::{GasProbe, check, counted};
use gas_core::identity::EntityId;
use gas_core::signals::CueParams;
use gas_core::tags::TagId;
use gas_godot::{
    AbilitySystemComponent, CueArgs, CueEffectSet, CueHandler, CueNotify, bind_cue, bind_handler,
    fire_cue, library, pooled_count, unbind_cue, with_world,
};
use godot::classes::{
    AudioServer, AudioStream, AudioStreamPlayer, AudioStreamPlayer3D, AudioStreamWav, Node, Node3D,
    PackedScene,
};
use godot::global::Error;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// No handler and no scene takes it.
pub(crate) const UNHEARD: &str = "GameplayCue.Unheard";
/// A handler written in Rust takes it.
pub(crate) const HANDLED: &str = "GameplayCue.Handled";
/// A scene takes it.
pub(crate) const STAGED: &str = "GameplayCue.Staged";
/// An audio bus the probe adds for the sounds of a cue.
const CUE_BUS: &str = "Cues";

/// What the handler of [`HANDLED`] was told, and what it keeps when asked to.
#[derive(Default)]
struct Counter {
    executed: Cell<u64>,
    added: Cell<u64>,
    ticked: Cell<u64>,
    removed: Cell<u64>,
    keeping: Cell<bool>,
    kept: RefCell<Option<Gd<CueArgs>>>,
    /// The object the last cue it was told came in.
    last: Cell<i64>,
}

impl Counter {
    fn hear(&self, args: &Gd<CueArgs>) {
        self.last.set(args.instance_id().to_i64());
        if self.keeping.get() {
            *self.kept.borrow_mut() = Some(args.clone());
        }
    }
}

impl CueHandler for Counter {
    fn on_execute(&self, args: &Gd<CueArgs>) {
        self.executed.set(self.executed.get() + 1);
        self.hear(args);
    }
    fn on_active(&self, args: &Gd<CueArgs>) {
        self.added.set(self.added.get() + 1);
        self.hear(args);
    }
    fn while_active(&self, _args: &Gd<CueArgs>) {
        self.ticked.set(self.ticked.get() + 1);
    }
    fn on_removed(&self, args: &Gd<CueArgs>) {
        self.removed.set(self.removed.get() + 1);
        self.hear(args);
    }
}

/// A body that is told what is played on it.
#[derive(GodotClass)]
#[class(init, base=Node)]
struct ProbeHeeder {
    told: u64,
    base: Base<Node>,
}

#[godot_api]
impl ProbeHeeder {
    #[func]
    fn handle_gameplay_cue(&mut self, _tag: StringName, _what: i64, _args: Gd<CueArgs>) {
        self.told += 1;
    }
}

/// What the frames of a running cue are measured with.
#[derive(Default)]
pub(crate) struct Frames {
    seen: u32,
    before: u64,
    ticks: u64,
    handler: Option<Rc<Counter>>,
}

fn said(name: &str, made: u64, expected: u64) -> bool {
    let line = ["cost ", name, " ", &made.to_string()].concat();
    godot::global::print(&[GString::from(&line).to_variant()]);
    check(&["cue_", name].concat(), made == expected)
}

fn entity(component: &Gd<AbilitySystemComponent>) -> Option<EntityId> {
    component.bind().entity()
}

fn tag(name: &str) -> Option<TagId> {
    with_world(|world| world.table().find(name)).ok().flatten()
}

fn execute(entity: EntityId, params: CueParams) -> bool {
    with_world(|world| world.execute_cue(entity, params)).is_ok_and(|played| played)
}

fn add_and_remove(entity: EntityId, tag: TagId) -> bool {
    let added = with_world(|world| world.add_cue(entity, CueParams::new(tag)));
    let Ok(Some(handle)) = added else {
        return false;
    };
    with_world(|world| world.remove_cue(entity, handle)).is_ok_and(|removed| removed)
}

fn effect_execute(entity: EntityId, name: &str) -> bool {
    let Some(definition) = library().and_then(|library| library.find_effect(name).cloned()) else {
        return false;
    };
    with_world(|world| world.apply(entity, None, &definition, 1.0)).is_ok_and(|done| done.is_ok())
}

fn effect_add_and_remove(entity: EntityId, name: &str) -> bool {
    let Some(definition) = library().and_then(|library| library.find_effect(name).cloned()) else {
        return false;
    };
    with_world(|world| {
        world.apply(entity, None, &definition, 1.0).is_ok()
            && world.remove_effects_of(entity, &definition) == 1
    })
    .is_ok_and(|done| done)
}

/// A scene that plays a burst and, while it lasts, keeps what it made; it goes `delay`
/// seconds after it is executed.
fn stage(delay: f64) -> bool {
    let mut spark = PackedScene::new_gd();
    let node = Node::new_alloc();
    let packed = spark.pack(&node) == Error::OK;
    node.free();
    let mut set = CueEffectSet::new_gd();
    set.bind_mut().particles.push(&spark);
    let mut cue = CueNotify::new_alloc();
    cue.set("burst", &set.to_variant());
    cue.set("on_application", &set.to_variant());
    cue.set("destroy_delay", &delay.to_variant());
    let mut scene = PackedScene::new_gd();
    let held = packed && scene.pack(&cue) == Error::OK && bind_cue(STAGED, &scene);
    cue.free();
    held
}

/// Bind a burst of one sound whose set names `bus` and `reach`, or keeps what it was made
/// with.
fn voiced(bus: Option<&str>, reach: Option<f64>) -> bool {
    let sound = AudioStreamWav::new_gd().upcast::<AudioStream>();
    let mut set = CueEffectSet::new_gd();
    set.bind_mut().sounds.push(&sound);
    if let Some(bus) = bus {
        set.set("bus", &StringName::from(bus).to_variant());
    }
    if let Some(reach) = reach {
        set.set("max_distance", &reach.to_variant());
    }
    let mut cue = CueNotify::new_alloc();
    cue.set("burst", &set.to_variant());
    let mut scene = PackedScene::new_gd();
    let held = scene.pack(&cue) == Error::OK && bind_cue(STAGED, &scene);
    cue.free();
    held
}

/// The bus of each sound playing on `target`, and how far one in space carries; they
/// are stopped.
fn voices(target: &Gd<Node>) -> Vec<(String, Option<f32>)> {
    let mut held = Vec::new();
    for child in target.get_children().iter_shared() {
        match child.try_cast::<AudioStreamPlayer>() {
            Ok(mut flat) => {
                held.push((flat.get_bus().to_string(), None));
                flat.stop();
            }
            Err(child) => {
                if let Ok(mut spatial) = child.try_cast::<AudioStreamPlayer3D>() {
                    let reach = spatial.get_max_distance();
                    held.push((spatial.get_bus().to_string(), Some(reach)));
                    spatial.stop();
                }
            }
        }
    }
    held
}

/// Bind a burst of one sound whose set holds the named properties.
fn tuned(held: &[(&str, Variant)]) -> bool {
    let sound = AudioStreamWav::new_gd().upcast::<AudioStream>();
    let mut set = CueEffectSet::new_gd();
    set.bind_mut().sounds.push(&sound);
    for (name, value) in held {
        set.set(*name, value);
    }
    let mut cue = CueNotify::new_alloc();
    cue.set("burst", &set.to_variant());
    let mut scene = PackedScene::new_gd();
    let packed = scene.pack(&cue) == Error::OK && bind_cue(STAGED, &scene);
    cue.free();
    packed
}

/// The gain, the pitch and, in space, the attenuation model of each sound playing on
/// `target`; they are stopped.
fn tones(target: &Gd<Node>) -> Vec<(f32, f32, Option<i32>)> {
    let mut held = Vec::new();
    for child in target.get_children().iter_shared() {
        match child.try_cast::<AudioStreamPlayer>() {
            Ok(mut flat) => {
                held.push((flat.get_volume_db(), flat.get_pitch_scale(), None));
                flat.stop();
            }
            Err(child) => {
                if let Ok(mut spatial) = child.try_cast::<AudioStreamPlayer3D>() {
                    let model = Some(spatial.get_attenuation_model().ord());
                    held.push((spatial.get_volume_db(), spatial.get_pitch_scale(), model));
                    spatial.stop();
                }
            }
        }
    }
    held
}

fn playing(body: &Gd<Node>) -> Option<Gd<CueNotify>> {
    let children = body.get_children();
    let mut children = children.iter_shared();
    children.find_map(|child| child.try_cast::<CueNotify>().ok())
}

impl GasProbe {
    pub(crate) fn cued(&mut self) -> bool {
        let cued = self.component("Cued/AbilitySystemComponent");
        let heeding = self.component("Heeding/AbilitySystemComponent");
        let tags = [UNHEARD, HANDLED, STAGED].map(tag);
        let (Some(hero), Some(heeded)) = (entity(&cued), entity(&heeding)) else {
            return check("the_cue_entities_spawned", false);
        };
        let [Some(unheard), Some(handled), Some(staged)] = tags else {
            return check("the_cue_tags_are_declared", false);
        };
        let counter = Rc::new(Counter::default());
        let bound = bind_handler(HANDLED, Default::default(), Rc::clone(&counter) as _);
        let mut held = check("the_cue_receivers_are_bound", bound && stage(2.0));
        let mut done = true;
        let made = counted::made(|| done &= execute(hero, CueParams::new(unheard)));
        held &= said("unheard_execute", made, 0);
        let made = counted::made(|| done &= add_and_remove(hero, unheard));
        held &= said("unheard_add_remove", made, 0);
        let made = counted::made(|| done &= execute(hero, CueParams::new(handled)));
        held &= said("handled_execute", made, 0);
        let made = counted::made(|| done &= add_and_remove(hero, handled));
        held &= said("handled_add_remove", made, 0);

        let body = self.base().get_node_as::<ProbeHeeder>("Heeding");
        let made = counted::made(|| done &= execute(heeded, CueParams::new(unheard)));
        held &= said("target_execute", made, 0);
        let made = counted::made(|| done &= add_and_remove(heeded, handled));
        held &= said("target_add_remove", made, 0);
        let body_node = body.clone().upcast::<Node>();
        let made = counted::made(|| done &= fire_cue(&body_node, HANDLED));
        held &= said("fired", made, 0);
        let named = StringName::from(HANDLED);
        let made = counted::made(|| done &= cued.bind().execute_gameplay_cue(named.clone()));
        held &= said("component_execute", made, 0);
        held &= check("the_target_was_told", body.bind().told > 0);

        let made = counted::made(|| done &= effect_execute(hero, "Spark"));
        held &= said("effect_execute", made, 0);
        let made = counted::made(|| done &= effect_add_and_remove(hero, "Aura"));
        held &= said("effect_add_remove", made, 0);

        let cued_body = self.base().get_node_as::<Node>("Cued");
        let made = counted::made(|| done &= add_and_remove(hero, staged));
        held &= said("staged_add_remove", made, 0);
        let finish = StringName::from("finish_cue");
        let nothing = VarArray::new();
        let made = counted::made(|| {
            done &= execute(hero, CueParams::new(staged));
            match playing(&cued_body) {
                Some(mut cue) => {
                    cue.callv(&finish, &nothing);
                }
                None => done = false,
            }
        });
        held &= said("staged_execute", made, 0);
        held &= check("every_cue_was_played", done);
        let told = [&counter.executed, &counter.added, &counter.removed].map(Cell::get);
        held &= check("the_handler_was_told", told.iter().all(|count| *count > 0));
        held &= self.kept_cue_values(hero, [handled, unheard], &counter);
        held &= self.signalled(&cued, hero, unheard);
        held &= self.told_of(&cued, &counter);
        unbind_cue(STAGED);
        held &= self.bused();
        held &= self.toned();
        // Left to its delay, which the frames that follow let pass.
        held &= check(
            "a_brief_cue_is_played",
            stage(0.0) && execute(hero, CueParams::new(staged)) && playing(&cued_body).is_some(),
        );
        self.frames_of_a_cue.handler = Some(counter);
        held
    }

    /// A cue played with what it is told of: where, which way, by whom and how much.
    fn told_of(&self, component: &Gd<AbilitySystemComponent>, counter: &Counter) -> bool {
        let named = StringName::from(HANDLED);
        let (at, facing) = (Vector3::new(1.0, 2.0, 3.0), Vector3::UP);
        let by: Gd<Node> = self.base().get_node_as("Heeding");
        let play = |place: Variant, way: Variant, by: Option<Gd<Node>>, much: f64| {
            let cue = named.clone();
            component
                .bind()
                .execute_gameplay_cue_with(cue, place, way, by, much)
        };
        let heard = || counter.kept.borrow_mut().take();
        counter.keeping.set(true);
        let (place, way) = (at.to_variant(), facing.to_variant());
        let played = play(place, way, Some(by.clone()), 0.5);
        let told = heard().is_some_and(|args| {
            let args = args.bind();
            args.has_location
                && args.location == at
                && args.has_normal
                && args.normal == facing
                && args.instigator.as_ref() == Some(&by)
                && args.magnitude == 0.5
        });
        let bare = play(Variant::nil(), Variant::nil(), None, 0.0)
            && heard().is_some_and(|args| {
                let args = args.bind();
                !args.has_location && !args.has_normal && args.instigator.is_none()
            });
        counter.keeping.set(false);
        let refused = !play(5.to_variant(), Variant::nil(), None, 0.0);
        check(
            "a_cue_is_told_where_which_way_by_whom_and_how_much",
            played && told,
        ) & check("a_cue_played_with_nothing_more_names_no_place", bare)
            & check("a_place_that_is_none_plays_no_cue", refused)
    }

    /// The sounds of a set play on the bus it names, flat or in space.
    fn bused(&mut self) -> bool {
        let mut server = AudioServer::singleton();
        server.add_bus();
        let added = server.get_bus_count() - 1;
        server.set_bus_name(added, CUE_BUS);
        // Fires a set that names `bus` and `reach` on a new actor and tells how it sounded.
        let mut sounded = |bus: Option<&str>, reach: Option<f64>, mut body: Gd<Node>| {
            let component = AbilitySystemComponent::new_alloc();
            body.add_child(&component);
            self.base_mut().add_child(&body);
            let fired = voiced(bus, reach) && fire_cue(&body, STAGED);
            let heard = voices(&body);
            unbind_cue(STAGED);
            body.queue_free();
            if fired { heard } else { Vec::new() }
        };
        let spatial = || Node3D::new_alloc().upcast::<Node>();
        let flat = sounded(Some(CUE_BUS), Some(30.0), Node::new_alloc());
        let placed = sounded(Some(CUE_BUS), None, spatial());
        let plain = sounded(None, None, Node::new_alloc());
        let unknown = sounded(Some("Nobody"), None, Node::new_alloc());
        let limited = sounded(None, Some(30.0), spatial());
        let negative = sounded(None, Some(-1.0), spatial());
        let on = |bus: &str, reach: Option<f32>| [(bus.to_owned(), reach)];
        check(
            "a_cue_sound_plays_on_the_bus_its_set_names",
            flat == on(CUE_BUS, None),
        ) & check(
            "a_cue_sound_in_space_plays_on_its_bus",
            placed == on(CUE_BUS, Some(0.0)),
        ) & check(
            "a_set_that_names_no_bus_plays_on_master",
            plain == on("Master", None),
        ) & check(
            "a_bus_no_layout_holds_plays_on_master",
            unknown == on("Master", None),
        ) & check(
            "a_cue_sound_in_space_carries_as_far_as_its_set_says",
            limited == on("Master", Some(30.0)),
        ) & check(
            "a_reach_that_is_no_distance_sets_no_limit",
            negative == on("Master", Some(0.0)),
        )
    }

    /// The sounds of a set carry its gain and pitch, and in space its attenuation
    /// model.
    fn toned(&mut self) -> bool {
        let mut sounded = |held: &[(&str, Variant)], mut body: Gd<Node>| {
            let component = AbilitySystemComponent::new_alloc();
            body.add_child(&component);
            self.base_mut().add_child(&body);
            let fired = tuned(held) && fire_cue(&body, STAGED);
            let heard = tones(&body);
            unbind_cue(STAGED);
            body.queue_free();
            if fired { heard } else { Vec::new() }
        };
        let spatial = || Node3D::new_alloc().upcast::<Node>();
        let set = [
            ("volume_db", (-6.0).to_variant()),
            ("pitch_scale", 1.5.to_variant()),
            ("attenuation_model", 2.to_variant()),
        ];
        let flat = sounded(&set, Node::new_alloc());
        let placed = sounded(&set, spatial());
        let plain = sounded(&[], spatial());
        let wrong = [
            ("volume_db", f64::NAN.to_variant()),
            ("pitch_scale", 0.0.to_variant()),
        ];
        let refused = sounded(&wrong, spatial());
        check(
            "a_cue_sound_takes_the_gain_and_pitch_of_its_set",
            flat == [(-6.0, 1.5, None)],
        ) & check(
            "a_cue_sound_in_space_takes_the_attenuation_model_of_its_set",
            placed == [(-6.0, 1.5, Some(2))],
        ) & check(
            "a_set_that_says_nothing_keeps_the_tone_of_the_engine",
            plain == [(0.0, 1.0, Some(0))],
        ) & check(
            "a_gain_or_a_pitch_that_is_none_is_not_given",
            refused == [(0.0, 1.0, Some(0))],
        )
    }

    /// What a receiver keeps is not written again; what nobody keeps is, and
    /// lets go of the object it named.
    fn kept_cue_values(
        &self,
        hero: EntityId,
        [handled, unheard_tag]: [TagId; 2],
        counter: &Rc<Counter>,
    ) -> bool {
        let played = |magnitude: f64| {
            let mut params = CueParams::new(handled);
            params.set_magnitude(magnitude, 0.0, 1.0);
            execute(hero, params)
        };
        counter.keeping.set(true);
        let mut held = played(2.0);
        counter.keeping.set(false);
        let kept = counter.kept.borrow_mut().take();
        let Some(kept) = kept else {
            return check("a_kept_cue_value_is_not_written_again", false);
        };
        held &= played(3.0);
        let other = counter.last.get();
        held &= kept.bind().magnitude == 2.0 && other != kept.instance_id().to_i64();
        let mut held = check("a_kept_cue_value_is_not_written_again", held);
        // A list copied out of a value stays as it was when the value is written again.
        let tagged = |tag: TagId| {
            let mut params = CueParams::new(handled);
            params.source_tags.push(tag);
            execute(hero, params)
        };
        drop(kept);
        counter.keeping.set(true);
        let listed = tagged(handled);
        counter.keeping.set(false);
        let first = counter.kept.borrow_mut().take();
        let copied = first.map(|args| args.bind().source_tags.clone());
        let written = listed && tagged(unheard_tag);
        let stayed = copied.is_some_and(|tags| {
            let tags = tags.as_slice();
            let wanted = GString::from(HANDLED);
            tags.len() == 1 && tags.iter().all(|tag| *tag == wanted)
        });
        held &= check("a_copied_tag_list_is_not_written_again", written && stayed);
        let again = played(4.0) && {
            let first = counter.last.get();
            played(5.0) && counter.last.get() == first
        };
        held &= check("a_released_cue_value_is_written_again", again);

        let named = PackedScene::new_gd();
        let owned = named.get_reference_count();
        let mut params = CueParams::new(handled);
        let id = named.instance_id().to_i64().cast_unsigned();
        params.source_object = Some(gas_core::signals::Actor::Object(id));
        let free = execute(hero, params) && named.get_reference_count() == owned;
        held & check("a_cue_value_keeps_no_object_alive", free)
    }

    /// A connected signal costs the one block the engine binding asks for.
    fn signalled(&self, cued: &Gd<AbilitySystemComponent>, hero: EntityId, unheard: TagId) -> bool {
        let mut cued = cued.clone();
        let heard = Callable::from_fn("heard", |_| {});
        cued.connect("cue_executed", &heard);
        let mut done = true;
        let made = counted::made(|| done &= execute(hero, CueParams::new(unheard)));
        cued.disconnect("cue_executed", &heard);
        said("signalled_execute", made, counted::MEASURED as u64) && done
    }

    /// Count over frames of the running game, first with no cue and then with
    /// one whose handler is told every frame. True once both were counted.
    pub(crate) fn cue_frames(&mut self) -> Option<bool> {
        const WARMUP: u32 = 8;
        const QUIET: u32 = WARMUP + 64;
        const CUE_WARMUP: u32 = QUIET + WARMUP;
        const CUE_END: u32 = CUE_WARMUP + 64;
        let Some(counter) = self.frames_of_a_cue.handler.clone() else {
            return Some(false);
        };
        self.frames_of_a_cue.seen += 1;
        let seen = self.frames_of_a_cue.seen;
        match seen {
            WARMUP | CUE_WARMUP => {
                self.frames_of_a_cue.before = counted::asked();
                self.frames_of_a_cue.ticks = counter.ticked.get();
                None
            }
            QUIET => {
                let made = counted::asked() - self.frames_of_a_cue.before;
                let body = self.base().get_node_as::<Node>("Cued");
                let gone = playing(&body).is_none() && pooled_count(STAGED) == 1;
                let held =
                    said("quiet_frames", made, 0) & check("a_cue_goes_back_after_its_delay", gone);
                let hero = entity(&self.component("Cued/AbilitySystemComponent"));
                let added = hero.zip(tag(HANDLED)).and_then(|(hero, tag)| {
                    let added = with_world(|world| world.add_cue(hero, CueParams::new(tag)));
                    added.ok().flatten()
                });
                self.held &= check("a_lasting_cue_is_added", added.is_some() && held);
                None
            }
            CUE_END => {
                let made = counted::asked() - self.frames_of_a_cue.before;
                let ticked = counter.ticked.get() - self.frames_of_a_cue.ticks;
                let held = said("ticked_frames", made, 0);
                Some(check("the_handler_is_told_every_frame", ticked >= 64) && held)
            }
            _ => None,
        }
    }
}
