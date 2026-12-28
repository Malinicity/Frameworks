//! What the probe calls of the query service cost in this engine, and what they
//! ask of the Rust allocator. Each sample is one charged operation as a step
//! pays it: the asker is served, then the call. Only the blocks of this library
//! are counted: what the engine allocates natively is not seen.

mod arena;
mod points;

use super::check;
use godot::classes::{Engine, Node, Node3D, Os, ProjectSettings, SubViewport, World2D};
use godot::obj::Singleton;
use godot::prelude::*;
use states_core::query::{MAX_TARGETS, Probe};
use states_godot::measure::Probing;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static MADE: AtomicU64 = AtomicU64::new(0);

struct Counting;

// SAFETY: every request is handed to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

/// The blocks asked for since the library was loaded.
pub(crate) fn asked() -> u64 {
    MADE.load(Ordering::Relaxed)
}

/// Calls made before counting, so that what is kept between calls exists.
const WARMUP: usize = 100;
const SAMPLES: usize = 1000;
/// The frame that measures, once bodies and navigation maps are in.
const READY: u32 = 30;
/// The frame it gives up waiting for the maps at.
const LATE: u32 = 3000;

const VOLUME: u64 = 1;
const FLAT: u64 = 2;
/// Askers that cannot be probed for: nobody, one outside the tree, and two whose
/// world has no navigation map yet.
const NOBODY: u64 = 9;
const OUTSIDE: u64 = 3;
const UNMAPPED: u64 = 4;
const UNMAPPED_FLAT: u64 = 5;
const NAME: &str = "Cost";

/// Time one operation and add what it asked of the Rust allocator.
fn timed<R>(allocations: &mut u64, work: impl FnOnce() -> R) -> (R, u64) {
    let before = MADE.load(Ordering::Relaxed);
    let start = Instant::now();
    let result = work();
    let took = start.elapsed();
    *allocations += MADE.load(Ordering::Relaxed) - before;
    (result, took.as_nanos() as u64)
}

struct Case {
    name: String,
    samples: Vec<u64>,
    allocations: u64,
    /// Every call came to what its case is about.
    held: bool,
}

impl Case {
    /// Warm, then keep the samples of `run`, which says whether the call did what
    /// was meant and how long it took.
    fn of(name: &str, mut run: impl FnMut(&mut u64) -> (bool, u64)) -> Self {
        let mut ignored = 0;
        let mut held = true;
        for _ in 0..WARMUP {
            held &= run(&mut ignored).0;
        }
        let mut samples = Vec::with_capacity(SAMPLES);
        let mut allocations = 0;
        for _ in 0..SAMPLES {
            let (did, ns) = run(&mut allocations);
            held &= did;
            samples.push(ns);
        }
        Self {
            name: name.into(),
            samples,
            allocations,
            held,
        }
    }

    fn summary(&self) -> String {
        let mut sorted = self.samples.clone();
        sorted.sort_unstable();
        let at = |percent: usize| {
            let rank = (sorted.len() * percent).div_ceil(100).saturating_sub(1);
            sorted.get(rank).into_iter().sum::<u64>()
        };
        [
            self.name.clone(),
            at(50).to_string(),
            at(95).to_string(),
            at(100).to_string(),
            self.allocations.to_string(),
        ]
        .join(";")
    }
}

/// One probe call of `owner`, as a step makes it.
fn call(
    probing: &mut Probing,
    name: &str,
    owner: u64,
    mut run: impl FnMut(&mut dyn Probe) -> bool,
) -> Case {
    probing.probe(|probe| {
        Case::of(name, |allocations| {
            timed(allocations, || {
                probe.serve(owner, NAME);
                run(probe)
            })
        })
    })
}

/// Hits, misses and refusals of every call of one dimension. `scale` turns the
/// cells of the reference world into its units.
fn engine(probing: &mut Probing, owner: u64, dim: &str, cases: &mut Vec<Case>) {
    let flat = owner == FLAT;
    let scale = f64::from(if flat { arena::CELL_FLAT } else { arena::CELL });
    // Places are told in cells: across, along; `up` only matters in a volume.
    let at = |across: f64, along: f64, up: f64| {
        if flat {
            [across * scale, along * scale, 0.0]
        } else {
            [across * scale, up, along * scale]
        }
    };
    let radius = if flat { 50.0 } else { 0.5 };
    let name = |case: &str| [dim, " ", case].concat();
    let mut add = |case: &str, run: &mut dyn FnMut(&mut dyn Probe) -> bool| {
        cases.push(call(probing, &name(case), owner, run));
    };

    add("serve", &mut |_| true);
    let mut ray = |case: &str, from: [f64; 3], to: [f64; 3], clear: bool| {
        add(case, &mut |probe| {
            probe.visible(u32::MAX, from, to) == Ok(clear)
        });
    };
    ray(
        "ray clear short",
        at(0.5, 0.5, 1.0),
        at(4.5, 0.5, 1.0),
        true,
    );
    ray(
        "ray clear long",
        at(0.5, 0.5, 1.0),
        at(30.5, 0.5, 1.0),
        true,
    );
    ray("ray blocked", at(0.5, 2.5, 1.0), at(30.5, 2.5, 1.0), false);
    let mut room = |case: &str, place: [f64; 3], taken: bool| {
        add(case, &mut |probe| {
            probe.overlaps(u32::MAX, place, radius) == Ok(taken)
        });
    };
    room("overlap free", at(4.5, 4.5, 0.0), false);
    room("overlap taken", at(2.5, 2.5, 0.0), true);
    let mut project = |case: &str, place: [f64; 3], stands: bool| {
        add(case, &mut |probe| {
            probe
                .project(place)
                .is_ok_and(|near| near.is_some() == stands)
        });
    };
    project("project hit", at(4.6, 4.6, 0.0), true);
    project("project miss in a hole", at(2.5, 2.5, 0.0), false);
    project("project miss off the map", at(100.0, 100.0, 0.0), false);
    let from = at(0.5, 0.5, 0.0);
    let mut path = |case: &str, to: [f64; 3], there: bool| {
        add(case, &mut |probe| {
            probe
                .path_cost(from, to)
                .is_ok_and(|way| way.is_some() == there)
        });
    };
    path("path short", at(4.5, 4.5, 0.0), true);
    path("path across", at(31.5, 31.5, 0.0), true);
    path("path none", at(41.0, 16.0, 0.0), false);
    let mut found = [[0.0; 3]; MAX_TARGETS];
    add("targets of sixteen", &mut |probe| {
        probe.targets(&mut found) == Ok(16)
    });
}

/// The askers the engine cannot answer.
fn refused(probing: &mut Probing, cases: &mut Vec<Case>) {
    let mut found = [[0.0; 3]; MAX_TARGETS];
    let origin = [1.0, 1.0, 1.0];
    for (who, owner) in [("unknown", NOBODY), ("outside the tree", OUTSIDE)] {
        let name = ["refused ray ", who].concat();
        cases.push(call(probing, &name, owner, |probe| {
            probe.visible(u32::MAX, origin, origin).is_err()
        }));
        let name = ["refused overlap ", who].concat();
        cases.push(call(probing, &name, owner, |probe| {
            probe.overlaps(u32::MAX, origin, 0.5).is_err()
        }));
        let name = ["refused targets ", who].concat();
        cases.push(call(probing, &name, owner, |probe| {
            probe.targets(&mut found).is_err()
        }));
    }
    for (dim, owner) in [("3d", UNMAPPED), ("2d", UNMAPPED_FLAT)] {
        let name = ["refused project unmapped ", dim].concat();
        cases.push(call(probing, &name, owner, |probe| {
            probe.project(origin).is_err()
        }));
        let name = ["refused path unmapped ", dim].concat();
        cases.push(call(probing, &name, owner, |probe| {
            probe.path_cost(origin, origin).is_err()
        }));
    }
}

#[derive(Default)]
pub(super) struct Cost {
    done: bool,
    frame: u32,
    askers: Vec<(u64, Gd<Node>, bool)>,
}

/// An actor in a world of its own that has had no time to make its map.
fn unmapped(root: &mut Gd<Node>, volume: bool) -> Gd<Node> {
    let mut view = SubViewport::new_alloc();
    let actor: Gd<Node> = if volume {
        view.set_use_own_world_3d(true);
        Node3D::new_alloc().upcast()
    } else {
        view.set_world_2d(&World2D::new_gd());
        godot::classes::Node2D::new_alloc().upcast()
    };
    view.add_child(&actor);
    root.add_child(&view);
    actor
}

impl Cost {
    /// One physics frame; what every check said once measured.
    pub(super) fn step(&mut self, root: &Gd<Node>, into: &str) -> Option<bool> {
        self.frame += 1;
        let mut root = root.clone();
        if self.frame == 1 {
            self.askers = vec![
                (VOLUME, arena::volume(&mut root), true),
                (FLAT, arena::flat(&mut root), false),
            ];
        }
        if self.done || self.frame < READY {
            return None;
        }
        let mut probing = Probing::new();
        for (owner, actor, volume) in &self.askers {
            probing.place(*owner, NAME, actor.clone(), "foes", *volume);
        }
        // The maps are made off the main thread: wait for a way across both.
        if self.frame < LATE && !mapped(&mut probing) {
            return None;
        }
        let outside = Node3D::new_alloc();
        probing.place(OUTSIDE, NAME, outside.clone().upcast(), "foes", true);
        for (owner, volume) in [(UNMAPPED, true), (UNMAPPED_FLAT, false)] {
            let actor = unmapped(&mut root, volume);
            probing.place(owner, NAME, actor, "foes", volume);
        }
        self.done = true;
        let mut cases = Vec::new();
        engine(&mut probing, VOLUME, "3d", &mut cases);
        engine(&mut probing, FLAT, "2d", &mut cases);
        refused(&mut probing, &mut cases);
        points::cases(&mut probing, &mut cases);
        outside.free();
        let mut held = true;
        for case in &cases {
            held &= check(&["case ", &case.name].concat(), case.held);
        }
        Some(held & check("the_samples_are_kept", write(into, &cases)))
    }
}

/// Whether both reference worlds have a way from one corner to the other.
fn mapped(probing: &mut Probing) -> bool {
    let worlds = [(VOLUME, arena::CELL), (FLAT, arena::CELL_FLAT)];
    worlds.into_iter().all(|(owner, cell)| {
        let (near, far) = (0.5 * f64::from(cell), 31.5 * f64::from(cell));
        let [from, to] = [near, far].map(|at| {
            if owner == FLAT {
                [at, at, 0.0]
            } else {
                [at, 0.0, at]
            }
        });
        probing.probe(|probe| {
            probe.serve(owner, NAME);
            matches!(probe.path_cost(from, to), Ok(Some(_)))
        })
    })
}

/// What the numbers were taken on.
fn machine() -> String {
    let engine = Engine::singleton().get_version_info();
    let version: String = engine
        .get("string")
        .iter()
        .map(ToString::to_string)
        .collect();
    let physics = ProjectSettings::singleton().get_setting("physics/3d/physics_engine");
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    [
        "processor;",
        &Os::singleton().get_processor_name().to_string(),
        "\nengine;",
        &version,
        " headless\nphysics_3d;",
        &physics.to_string(),
        "\nlibrary;",
        profile,
        "\nsamples;",
        &SAMPLES.to_string(),
        "\nwarmup;",
        &WARMUP.to_string(),
    ]
    .concat()
}

fn write(into: &str, cases: &[Case]) -> bool {
    let mut summary = machine();
    summary.push_str("\ncase;p50_ns;p95_ns;max_ns;rust_allocations\n");
    let mut raw = String::from("case;ns...\n");
    for case in cases {
        summary.push_str(&case.summary());
        summary.push('\n');
        raw.push_str(&case.name);
        for sample in &case.samples {
            raw.push(';');
            raw.push_str(&sample.to_string());
        }
        raw.push('\n');
    }
    let into = std::path::Path::new(into);
    std::fs::create_dir_all(into).is_ok()
        && std::fs::write(into.join("summary.csv"), summary).is_ok()
        && std::fs::write(into.join("samples.csv"), raw).is_ok()
}
