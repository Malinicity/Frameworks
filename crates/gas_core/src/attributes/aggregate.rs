//! How the modifiers standing on one attribute become its value. The two
//! profiles and their order of operations are the original's.

use crate::identity::AttributeId;
use crate::values::is_zero_approx;

/// The evaluation channels of the channel-folded profile.
pub const CHANNELS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModifierOp {
    Add,
    /// A product natively; a bias of the additive multiplier when folded.
    Multiply,
    /// A product natively; a bias of the additive divisor when folded.
    Divide,
    Override,
    MultiplyAdditive,
    DivideAdditive,
    MultiplyCompound,
    AddFinal,
}

/// The arithmetic a component follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Native,
    ChannelFolded,
}

/// Which modifiers of one kind count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AggregatorPolicy {
    #[default]
    All,
    MostNegative,
    MostPositive,
}

/// What one modifier of one application adds to an attribute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contribution {
    pub attribute: AttributeId,
    pub op: ModifierOp,
    pub magnitude: f64,
    pub channel: u8,
    pub modifier_index: u32,
    /// The order in which the application arrived.
    pub application: u64,
}

/// The override that decided a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Winner {
    pub application: u64,
    pub modifier_index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aggregate {
    pub value: f64,
    pub winner: Option<Winner>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AggregateError {
    DivisionByZero,
    NonFinite,
    /// The native profile has no channel operations.
    InvalidOperation,
}

/// A magnitude held `stacks` times.
pub fn stack_scaled(magnitude: f64, stacks: f64, op: ModifierOp, profile: Profile) -> f64 {
    let arm = match (profile, op) {
        (Profile::ChannelFolded, ModifierOp::Multiply) => ModifierOp::MultiplyAdditive,
        (Profile::ChannelFolded, ModifierOp::Divide) => ModifierOp::DivideAdditive,
        _ => op,
    };
    match arm {
        ModifierOp::Override => magnitude,
        ModifierOp::MultiplyAdditive | ModifierOp::DivideAdditive => {
            1.0 + (magnitude - 1.0) * stacks
        }
        ModifierOp::MultiplyCompound => magnitude.powf(stacks),
        ModifierOp::Add | ModifierOp::Multiply | ModifierOp::Divide | ModifierOp::AddFinal => {
            magnitude * stacks
        }
    }
}

/// Compose the contributions of one attribute over its base. Channels up to
/// `through_channel` count, and only the folded profile has them.
pub fn aggregate<'a, I>(
    base: f64,
    contributions: I,
    policy: AggregatorPolicy,
    profile: Profile,
    through_channel: u8,
) -> Result<Aggregate, AggregateError>
where
    I: IntoIterator<Item = &'a Contribution>,
    I::IntoIter: Clone,
{
    let terms = contributions.into_iter();
    let made = match profile {
        Profile::Native => native(base, terms, policy)?,
        Profile::ChannelFolded => {
            let mut made = Aggregate {
                value: base,
                winner: None,
            };
            for channel in 0..CHANNELS.min(usize::from(through_channel) + 1) {
                let inside = terms
                    .clone()
                    .filter(move |term| usize::from(term.channel) == channel);
                let folded = one_channel(made.value, inside, policy)?;
                made.value = folded.value;
                made.winner = folded.winner.or(made.winner);
            }
            made
        }
    };
    if made.value.is_finite() {
        Ok(made)
    } else {
        Err(AggregateError::NonFinite)
    }
}

/// How far a single contribution would move `value`.
fn alone(value: f64, term: &Contribution) -> f64 {
    match term.op {
        ModifierOp::Add | ModifierOp::AddFinal => value + term.magnitude,
        ModifierOp::Divide | ModifierOp::DivideAdditive => {
            if is_zero_approx(term.magnitude) {
                value
            } else {
                value / term.magnitude
            }
        }
        _ => value * term.magnitude,
    }
}

/// Run `count` over the terms the policy lets through: every override, and of
/// each other kind either all of them or the one that moves furthest.
fn surviving<'a>(
    value: f64,
    terms: impl Iterator<Item = &'a Contribution> + Clone,
    policy: AggregatorPolicy,
    mut count: impl FnMut(&Contribution) -> Result<(), AggregateError>,
) -> Result<(), AggregateError> {
    if policy == AggregatorPolicy::All {
        for term in terms {
            count(term)?;
        }
        return Ok(());
    }
    let mut chosen: [Option<(usize, f64)>; 8] = [None; 8];
    for (index, term) in terms.clone().enumerate() {
        if term.op == ModifierOp::Override {
            continue;
        }
        let moved = alone(value, term);
        let Some(best) = chosen.get_mut(term.op as usize) else {
            continue;
        };
        if best.is_none_or(|(_, standing)| match policy {
            AggregatorPolicy::MostNegative => moved < standing,
            _ => moved > standing,
        }) {
            *best = Some((index, moved));
        }
    }
    for (index, term) in terms.enumerate() {
        let kept = term.op == ModifierOp::Override
            || chosen
                .get(term.op as usize)
                .copied()
                .flatten()
                .is_some_and(|(best, _)| best == index);
        if kept {
            count(term)?;
        }
    }
    Ok(())
}

fn order(term: &Contribution) -> (u64, u32) {
    (term.application, term.modifier_index)
}

fn winner((application, modifier_index): (u64, u32)) -> Winner {
    Winner {
        application,
        modifier_index,
    }
}

fn native<'a>(
    base: f64,
    terms: impl Iterator<Item = &'a Contribution> + Clone,
    policy: AggregatorPolicy,
) -> Result<Aggregate, AggregateError> {
    let (mut add, mut multiply, mut divide) = (0.0, 1.0, 1.0);
    let mut over: Option<((u64, u32), f64)> = None;
    surviving(base, terms, policy, |term| {
        match term.op {
            ModifierOp::Add => add += term.magnitude,
            ModifierOp::Multiply => multiply *= term.magnitude,
            ModifierOp::Divide => {
                if is_zero_approx(term.magnitude) {
                    return Err(AggregateError::DivisionByZero);
                }
                divide *= term.magnitude;
            }
            // The last applied override wins.
            ModifierOp::Override => {
                if over.is_none_or(|(standing, _)| order(term) > standing) {
                    over = Some((order(term), term.magnitude));
                }
            }
            _ => return Err(AggregateError::InvalidOperation),
        }
        Ok(())
    })?;
    Ok(Aggregate {
        value: over.map_or_else(|| ((base + add) * multiply) / divide, |(_, value)| value),
        winner: over.map(|(order, _)| winner(order)),
    })
}

fn one_channel<'a>(
    value: f64,
    terms: impl Iterator<Item = &'a Contribution> + Clone,
    policy: AggregatorPolicy,
) -> Result<Aggregate, AggregateError> {
    let (mut add_base, mut add_final) = (0.0, 0.0);
    let (mut multiply, mut divide, mut compound) = (1.0, 1.0, 1.0);
    let mut over: Option<((u64, u32), f64)> = None;
    surviving(value, terms, policy, |term| {
        let bias = term.magnitude - 1.0;
        match term.op {
            ModifierOp::Add => add_base += term.magnitude,
            ModifierOp::AddFinal => add_final += term.magnitude,
            ModifierOp::MultiplyAdditive | ModifierOp::Multiply => multiply += bias,
            ModifierOp::DivideAdditive => divide += bias,
            ModifierOp::MultiplyCompound => compound *= term.magnitude,
            ModifierOp::Divide => {
                if is_zero_approx(term.magnitude) {
                    return Err(AggregateError::DivisionByZero);
                }
                divide += bias;
            }
            // The first eligible override wins.
            ModifierOp::Override => {
                if over.is_none_or(|(standing, _)| order(term) < standing) {
                    over = Some((order(term), term.magnitude));
                }
            }
        }
        Ok(())
    })?;
    if is_zero_approx(divide) {
        return Err(AggregateError::DivisionByZero);
    }
    Ok(Aggregate {
        value: over.map_or_else(
            || ((value + add_base) * multiply / divide) * compound + add_final,
            |(_, value)| value,
        ),
        winner: over.map(|(order, _)| winner(order)),
    })
}
