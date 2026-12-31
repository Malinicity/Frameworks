//! One request at work: its points and how far it got. All its room is taken
//! when the service is made.

use super::{
    Asked, Candidate, Context, Costs, Failure, Generator, MAX_POINTS, MAX_TARGETS, Outcome, Pick,
    Point, Probe, QueryCode, Unavailable, Verdict, mixed,
};

#[derive(Clone, Copy, Debug)]
enum Phase {
    /// Ask where the entities are.
    Find,
    Make(u16),
    Test(u8, usize),
    /// Place the survivors by score, one at a time.
    Rank(usize),
    Choose,
    Done(Outcome),
}

#[derive(Clone, Copy, Default)]
struct Marks {
    /// The test that dropped the point.
    dropped: Option<u8>,
    sum: f64,
    weight: f64,
}

pub(super) struct Job {
    code: Option<&'static dyn QueryCode>,
    asked: Asked,
    phase: Phase,
    points: Vec<Point>,
    marks: Vec<Marks>,
    /// The survivors, best first.
    order: Vec<u16>,
    targets: Vec<[f64; 3]>,
    found: usize,
    /// The entity of each of the first `named` targets.
    ids: Vec<i64>,
    named: usize,
}

const NOBODY: Asked = Asked {
    owner: 0,
    origin: [0.0; 3],
    yaw: 0.0,
    target: [0.0; 3],
    seed: 0,
};

impl Job {
    pub(super) fn new() -> Self {
        Self {
            code: None,
            asked: NOBODY,
            phase: Phase::Find,
            points: Vec::with_capacity(MAX_POINTS),
            marks: Vec::with_capacity(MAX_POINTS),
            order: Vec::with_capacity(MAX_POINTS),
            targets: vec![[0.0; 3]; MAX_TARGETS],
            found: 0,
            ids: vec![0; MAX_TARGETS],
            named: 0,
        }
    }

    /// The entity the best point of the answer was made around.
    pub(super) fn chosen(&self) -> Option<i64> {
        let Generator::Around { per_target, .. } = self.code?.generator() else {
            return None;
        };
        let of = self.ranked(0)?.index.checked_div(per_target)?;
        self.ids.get(..self.named)?.get(usize::from(of)).copied()
    }

    pub(super) fn start(&mut self, code: &'static dyn QueryCode, asked: Asked) {
        self.code = Some(code);
        self.asked = asked;
        self.points.clear();
        self.marks.clear();
        self.order.clear();
        self.found = 0;
        self.named = 0;
        let around = code.generator().count(0) == Some(0);
        self.phase = if around { Phase::Find } else { Phase::Make(0) };
    }

    pub(super) const fn owner(&self) -> u64 {
        self.asked.owner
    }

    pub(super) fn name(&self) -> &'static str {
        self.code.map_or("", |code| code.name())
    }

    pub(super) const fn outcome(&self) -> Option<Outcome> {
        match self.phase {
            Phase::Done(outcome) => Some(outcome),
            _ => None,
        }
    }

    /// The work of the next operation.
    pub(super) fn cost(&self, costs: &Costs) -> u32 {
        match (self.phase, self.code) {
            (Phase::Test(stage, _), Some(code)) => code.cost(stage, costs).max(1),
            (Phase::Find, _) => costs.targets,
            _ => costs.point,
        }
    }

    /// Every point made, in that order, with what dropped it.
    pub(super) fn candidates(&self) -> impl Iterator<Item = Candidate> {
        let held = self.points.iter().zip(&self.marks);
        held.map(|(point, marks)| Candidate {
            point: *point,
            dropped: marks.dropped,
        })
    }

    /// The point `rank` of the answer.
    pub(super) fn ranked(&self, rank: usize) -> Option<Point> {
        let at = usize::from(*self.order.get(rank)?);
        self.points.get(at).copied()
    }

    fn fail(&mut self, why: Failure) {
        self.phase = Phase::Done(Outcome::Failed(why));
    }

    /// Do the next operation. False when the world was not ready for it and it
    /// is still to be done.
    pub(super) fn advance(&mut self, probe: &mut dyn Probe) -> bool {
        let Some(code) = self.code else {
            return true;
        };
        match self.phase {
            Phase::Find => match probe.targets(&mut self.targets) {
                Ok(found) if found > MAX_TARGETS => self.fail(Failure::TooMany),
                Ok(found) => {
                    self.found = found;
                    self.named = probe.target_ids(&mut self.ids);
                    match code.generator().count(self.found) {
                        Some(0) => self.phase = Phase::Done(Outcome::Empty),
                        Some(count) if count <= MAX_POINTS => self.phase = Phase::Make(0),
                        _ => self.fail(Failure::TooMany),
                    }
                }
                Err(Unavailable::NotYet) => return false,
                Err(why) => self.fail(Failure::Unavailable(why)),
            },
            Phase::Make(index) => self.make(code, index),
            Phase::Test(stage, at) => return self.test(code, probe, stage, at),
            Phase::Rank(at) => self.rank(at),
            Phase::Choose => self.choose(code),
            Phase::Done(_) => {}
        }
        true
    }

    fn make(&mut self, code: &'static dyn QueryCode, index: u16) {
        let targets = self.targets.get(..self.found);
        let at = targets.and_then(|targets| {
            let generator = code.generator();
            let (space, asked) = (code.space(), &self.asked);
            generator.point(index, space, asked.origin, asked.yaw, targets)
        });
        let Some(at) = at.filter(|at| at.iter().all(|part| part.is_finite())) else {
            self.fail(Failure::NotFinite);
            return;
        };
        self.points.push(Point {
            at,
            yaw: self.asked.yaw,
            score: 0.0,
            index,
        });
        self.marks.push(Marks::default());
        let count = code.generator().count(self.found);
        let next = usize::from(index) + 1;
        self.phase = match count {
            Some(count) if next < count => Phase::Make(index + 1),
            _ if code.stages() > 0 => Phase::Test(0, 0),
            _ => Phase::Rank(0),
        };
    }

    /// The next point from `from` on that still stands.
    fn standing(&self, from: usize) -> Option<usize> {
        let rest = self.marks.iter().enumerate().skip(from);
        rest.into_iter()
            .find(|(_, held)| held.dropped.is_none())
            .map(|(at, _)| at)
    }

    fn test(
        &mut self,
        code: &dyn QueryCode,
        probe: &mut dyn Probe,
        stage: u8,
        from: usize,
    ) -> bool {
        if let Some(at) = self.standing(from) {
            let (Some(point), Some(marks)) = (self.points.get_mut(at), self.marks.get_mut(at))
            else {
                return true;
            };
            let mut context = Context {
                asked: &self.asked,
                mask: code.mask(),
                probe,
            };
            let verdict = code.step(stage, point, &mut context);
            match verdict {
                Verdict::Keep => {}
                Verdict::Drop => marks.dropped = Some(stage),
                Verdict::Score(weight, value) => {
                    marks.sum += weight * value;
                    marks.weight += weight;
                    if !(weight >= 0.0 && marks.sum.is_finite() && marks.weight.is_finite()) {
                        self.fail(Failure::NotFinite);
                        return true;
                    }
                }
                Verdict::Failed(Unavailable::NotYet) => return false,
                Verdict::Failed(why) => {
                    self.fail(Failure::Unavailable(why));
                    return true;
                }
            }
            if self.standing(at + 1).is_some() {
                self.phase = Phase::Test(stage, at + 1);
                return true;
            }
        }
        let next = stage.saturating_add(1);
        self.phase = if next < code.stages() {
            Phase::Test(next, 0)
        } else {
            Phase::Rank(0)
        };
        true
    }

    /// Higher scores first; equals keep the order they were made in.
    fn rank(&mut self, from: usize) {
        let Some(at) = self.standing(from) else {
            self.phase = Phase::Choose;
            return;
        };
        let (Some(marks), Some(point)) = (self.marks.get(at), self.points.get_mut(at)) else {
            return;
        };
        point.score = if marks.weight > 0.0 {
            marks.sum / marks.weight
        } else {
            0.0
        };
        let score = point.score;
        let points = &self.points;
        let place = self.order.partition_point(|held| {
            let held = points.get(usize::from(*held));
            held.is_some_and(|held| held.score >= score)
        });
        if let Ok(at) = u16::try_from(at) {
            self.order.insert(place, at);
        }
        self.phase = Phase::Rank(at + 1);
    }

    fn choose(&mut self, code: &dyn QueryCode) {
        let survivors = self.order.len();
        let keep = match code.pick() {
            Pick::Best => survivors.min(1),
            Pick::TopK(k) => survivors.min(usize::from(k)),
            Pick::RandomTop(percent) => {
                let among = (survivors * usize::from(percent)).div_ceil(100);
                if let Ok(among) = u64::try_from(among)
                    && among > 0
                {
                    let drawn = u128::from(mixed(self.asked.seed, 0)) * u128::from(among);
                    let drawn = usize::try_from(drawn >> 64);
                    if let Ok(drawn) = drawn
                        && drawn < survivors
                    {
                        self.order.swap(0, drawn);
                    }
                }
                survivors.min(1)
            }
        };
        self.order.truncate(keep);
        self.phase = Phase::Done(match u16::try_from(keep) {
            Ok(0) => Outcome::Empty,
            Ok(keep) => Outcome::Ranked(keep),
            Err(_) => Outcome::Failed(Failure::TooMany),
        });
    }
}
