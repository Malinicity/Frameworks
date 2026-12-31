//! The tasks of one active level, and what a level comes to.

/// Where a task or a level stands.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Status<F> {
    #[default]
    Running,
    Succeeded,
    Failed(F),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Task<F> {
    pub(crate) status: Status<F>,
    pub(crate) required: bool,
}

impl<F> Default for Task<F> {
    fn default() -> Self {
        Self {
            status: Status::Running,
            required: false,
        }
    }
}

/// What the tasks of one level are run through. A task that ended is not run
/// again, and none is run below or after a required one that failed.
pub struct Level<'a, F> {
    pub(crate) tasks: &'a mut [Task<F>],
    pub(crate) failed: &'a mut bool,
    pub(crate) overrun: &'a mut bool,
    pub(crate) delta: f64,
    pub(crate) elapsed: f64,
}

impl<F: Copy> Level<'_, F> {
    /// Seconds admitted for this pass: zero on the first one of a level.
    pub fn delta(&self) -> f64 {
        self.delta
    }

    /// Seconds this level has been active.
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Whether this pass crossed a multiple of `seconds` of the time the level
    /// has been active: what a task that repeats is due by. Never on the first
    /// pass of a level, and nothing keeps it but the time itself.
    pub fn every(&self, seconds: f64) -> bool {
        let periods = |elapsed: f64| (elapsed / seconds).floor();
        seconds > 0.0 && periods(self.elapsed) > periods(self.elapsed - self.delta)
    }

    /// Run task `index`, without which the level does not succeed.
    pub fn required(&mut self, index: usize, run: impl FnOnce() -> Status<F>) -> Status<F> {
        self.task(index, true, run)
    }

    /// Run task `index`, whose failure the level does not share.
    pub fn optional(&mut self, index: usize, run: impl FnOnce() -> Status<F>) -> Status<F> {
        self.task(index, false, run)
    }

    fn task(&mut self, index: usize, required: bool, run: impl FnOnce() -> Status<F>) -> Status<F> {
        let Some(task) = self.tasks.get_mut(index) else {
            // The tick reports it: a slot the state does not declare.
            *self.overrun = true;
            return Status::Running;
        };
        task.required = required;
        if matches!(task.status, Status::Running) && !*self.failed {
            task.status = run();
        }
        if required && matches!(task.status, Status::Failed(_)) {
            *self.failed = true;
        }
        task.status
    }
}

/// What the required tasks of one level say, or nothing when it has none.
fn own<F: Copy>(tasks: &[Task<F>]) -> Option<Status<F>> {
    let mut said = None;
    for task in tasks.iter().filter(|task| task.required) {
        said = match (said, task.status) {
            (Some(Status::Failed(why)), _) | (_, Status::Failed(why)) => Some(Status::Failed(why)),
            (Some(Status::Running), _) | (_, Status::Running) => Some(Status::Running),
            _ => Some(Status::Succeeded),
        };
    }
    said
}

/// What a level comes to from its own tasks and from the level below it, when
/// there is one. A level with nothing required keeps running unless the level
/// below ends.
pub(crate) fn outcome<F: Copy>(tasks: &[Task<F>], below: Option<Status<F>>) -> Status<F> {
    match (own(tasks), below) {
        (Some(Status::Failed(why)), _) | (_, Some(Status::Failed(why))) => Status::Failed(why),
        (None, Some(below)) => below,
        (Some(Status::Succeeded), None | Some(Status::Succeeded)) => Status::Succeeded,
        _ => Status::Running,
    }
}
