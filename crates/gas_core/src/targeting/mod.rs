//! Choosing targets: who is accepted, when an aim is confirmed and what
//! became of applying to it. Finding the bodies is the host's work.

mod filter;
mod provider;
mod report;

pub use filter::TargetFilter;
pub use provider::{Confirmation, ProviderState, TargetProvider};
pub use report::TargetReport;
