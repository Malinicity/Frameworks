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
    Widget,
    /// The states and transitions of a state machine of animations.
    Animation,
    /// The hierarchy of a scene of the project.
    Scene,
}
