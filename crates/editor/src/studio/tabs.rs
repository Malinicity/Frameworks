//! The tabs of the dock under the graph.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DockTab {
    #[default]
    Diagnostics,
    References,
    Source,
    Debugger,
    Output,
    Search,
    Timeline,
    Table,
    Dialogue,
    StateTree,
    Query,
}
