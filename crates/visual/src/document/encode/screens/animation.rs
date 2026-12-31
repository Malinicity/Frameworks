//! The records of an animation state machine. What it does not use is not
//! written, so a machine of the older form stays in its older schema.

use crate::document::encode::Writer;
use crate::semantic::{
    Animation, AnimationCondition, AnimationMotion, BlendAxes, BlendAxis, BlendSync, Clock,
    LayerWeight, ParameterValue, PartId, RootMotion, StateAlias,
};

impl Writer {
    pub(in crate::document::encode) fn animation(&mut self, held: &Animation) {
        self.word(" entry=").number(held.entry.0).line();
        if let Some(class) = held.class {
            self.word("class ").number(class.number()).line();
        }
        if !held.player.is_empty() {
            self.word("player ").text(&held.player).line();
        }
        if held.root != RootMotion::default() {
            self.word("root ").text(&held.root.track).word(" ");
            self.text(&held.root.position).word(" ");
            self.text(&held.root.rotation).line();
        }
        if held.clock == Clock::Physics {
            self.word("clock physics").line();
        }
        if let Some(id) = held.speed_parameter {
            self.word("pace ").number(id.0).line();
        }
        for state in &held.states {
            self.word("state ").number(state.id.0).word(" ");
            self.text(&state.name).word(" ");
            self.text(one_clip(&state.motion)).line();
            self.space(state.id, &state.motion);
            self.alias(state.id, &state.motion);
            if state.optional {
                self.word("optional ").number(state.id.0).line();
            }
            if state.is_paced() {
                let by = state.speed_parameter.map_or(0, |id| id.0);
                self.word("speed ").number(state.id.0);
                self.word(" ").number(state.speed.get());
                self.word(" ").number(by).line();
            }
        }
        for layer in &held.layers {
            self.word("layer ").number(layer.id.0).word(" ");
            self.text(&layer.name);
            self.word(if layer.additive { " add" } else { " replace" });
            match layer.weight {
                LayerWeight::Fixed(weight) => self.word(" fixed=").number(weight.get()),
                LayerWeight::Parameter(id) => self.word(" by=").number(id.0),
            };
            self.word(" ").text(one_clip(&layer.motion)).line();
            self.space(layer.id, &layer.motion);
            for track in &layer.tracks {
                self.word("track ").number(layer.id.0).word(" ");
                self.text(track).line();
            }
            for branch in &layer.branches {
                self.word("branch ").number(layer.id.0).word(" ");
                self.text(branch).line();
            }
            if layer.sync {
                self.word("synced ").number(layer.id.0).line();
            }
        }
        for parameter in &held.parameters {
            match parameter.start {
                ParameterValue::Flag(start) => {
                    self.word("parameter ").number(parameter.id.0);
                    self.word(" ").number(start);
                }
                ParameterValue::Number(start) => {
                    self.word("number ").number(parameter.id.0);
                    self.word(" ").number(start.get());
                }
            }
            self.word(" ").text(&parameter.name).line();
        }
        for transition in &held.transitions {
            self.word("transition ").number(transition.id.0);
            self.word(" ").number(transition.from.0);
            self.word(" ").number(transition.to.0);
            self.word(" fade=").number(transition.fade.get());
            self.word(" priority=").number(transition.priority);
            for term in &transition.when {
                self.term(*term);
            }
            self.line();
        }
        for notify in &held.notifies {
            self.word("notify ").number(notify.id.0);
            self.word(" ").number(notify.part.0);
            self.word(" ").number(notify.time.get());
            self.word(" ").text(&notify.name);
            self.word(" ").text(&notify.clip).line();
        }
        for curve in &held.curves {
            self.word("curve ").number(curve.id.0);
            self.word(" ").number(curve.part.0);
            self.word(" ").text(&curve.name);
            self.word(" ").text(&curve.clip).line();
            for key in &curve.keys {
                self.word("key ").number(curve.id.0);
                self.word(" ").number(key.time.get());
                self.word(" ").number(key.value.get()).line();
            }
        }
        self.word("ids ").number(held.issued).line();
        self.word("end animation").line();
    }

    /// One thing a transition waits for.
    fn term(&mut self, term: AnimationCondition) {
        match term {
            AnimationCondition::AtEnd => self.word(" at-end"),
            AnimationCondition::Parameter(id) => self.word(" when=").number(id.0),
            AnimationCondition::Not(id) => self.word(" unless=").number(id.0),
            AnimationCondition::Compare {
                parameter,
                comparison,
                against,
            } => {
                self.word(" compare=").number(parameter.0);
                self.word(" ").word(comparison.operator());
                self.word(" ").number(against.get())
            }
        };
    }

    /// What the alias `part` stands for, if it is one.
    fn alias(&mut self, part: PartId, motion: &AnimationMotion) {
        let Some(alias) = motion.alias() else {
            return;
        };
        self.word("alias ").number(part.0);
        match alias {
            StateAlias::Every => {
                self.word(" every").line();
            }
            StateAlias::Of(states) => {
                self.word(" of").line();
                for state in states {
                    self.word("member ").number(part.0);
                    self.word(" ").number(state.0).line();
                }
            }
        }
    }

    /// The blend space that `part` plays, if it plays one.
    fn space(&mut self, part: PartId, motion: &AnimationMotion) {
        let Some(space) = motion.space() else {
            return;
        };
        let axis = |id: Option<PartId>| id.map_or(0, |id| id.0);
        self.word("space ").number(part.0);
        match space.axes {
            BlendAxes::One(x) => self.word(" 1 ").number(axis(x)),
            BlendAxes::Two([x, y]) => self.word(" 2 ").number(axis(x)).word(" ").number(axis(y)),
        };
        self.line();
        for point in &space.points {
            self.word("point ").number(part.0);
            self.word(" ").number(point.x.get());
            self.word(" ").number(point.y.get());
            self.word(" ").text(&point.clip).line();
        }
        // Each by its place among the points; zero is an axis it keeps.
        for (at, point) in space.points.iter().enumerate() {
            let [x, y] = point.bound;
            if x.is_none() && y.is_none() {
                continue;
            }
            self.word("bound ").number(part.0);
            self.word(" ").number(at);
            self.word(" ")
                .number(axis(x))
                .word(" ")
                .number(axis(y))
                .line();
        }
        for (at, axis) in space.axis.iter().enumerate() {
            if *axis == BlendAxis::default() {
                continue;
            }
            self.word("axis ").number(part.0);
            self.word(" ").number(at);
            self.word(" ").number(axis.low.get());
            self.word(" ").number(axis.high.get());
            self.word(" ").number(axis.divisions);
            self.word(" ").number(axis.snap);
            self.word(" ").number(axis.smoothing.get()).line();
        }
        let sync = match space.sync {
            BlendSync::Off => return,
            BlendSync::Independent => " independent",
            BlendSync::Cyclic => " cyclic",
        };
        self.word("sync ").number(part.0).word(sync).line();
    }
}

/// The clip of the record of a state or layer: empty for a blend space or an
/// alias, whose records follow.
fn one_clip(motion: &AnimationMotion) -> &str {
    match motion {
        AnimationMotion::Clip(clip) => clip,
        AnimationMotion::Space(_) | AnimationMotion::Alias(_) => "",
    }
}
