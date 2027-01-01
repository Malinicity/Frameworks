//! The verbs of the interface: their names and what a session needs for each.

use super::access::Permission;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Verb {
    DescribeProject,
    ListGraphs,
    ListSymbols,
    ListNodes,
    /// What can be added to a graph, as the editor's Palette holds it.
    ListNodeKinds,
    /// The stored catalog of the engine and of the project's extensions.
    ListCatalog,
    DescribeCatalog,
    ListPins,
    ListEdges,
    DescribeNode,
    DescribeSymbol,
    FindReferences,
    /// What in the documents of the project is called something.
    SearchProject,
    /// What depends on one thing of the project.
    TraceImpact,
    /// How one thing of the project depends on another.
    FindPath,
    ReadDiagnostics,
    Validate,
    /// What differs between two versions of one document.
    Diff,
    CreateDocument,
    EditDocument,
    /// Edits of several documents, saved as one set.
    EditDocuments,
    /// Settle saves that were cut off.
    Recover,
    DeleteDocument,
    MoveDocument,
    /// What the compiler makes of the project. Nothing runs.
    Compile,
    /// The same, built into a library with Cargo and the engine.
    Build,
    /// The same, put in the project: the artifact is only written by this.
    Publish,
    /// The game of the project, packaged as the editor's Export does it.
    Export,
    /// The tools of the editor the project holds, with what each asks for.
    ListTools,
    /// What a tool would change, and only when asked, the change.
    RunTool,
    /// The game, built and run for a time.
    RunGame,
    /// The same, stopped at breakpoints and stepped.
    DebugGame,
    /// The engine asked for its interface again.
    SyncCatalog,
    /// Generated Rust of a document, or a handwritten module.
    ReadSource,
    /// A handwritten module.
    WriteSource,
    ReadSettings,
    ChangeSettings,
    /// A new project beside that of the session.
    CreateProject,
    ListAssets,
    /// What an editor has not saved.
    ReadDrafts,
    /// The nodes of a scene and what their properties hold.
    InspectScene,
    /// What edits would change of a scene, and only when asked, the change.
    ComposeScene,
    /// A new scene of one node.
    CreateScene,
    /// The last scene edits of the session, taken back or made again.
    UndoScene,
    /// How the engine imports one file.
    ReadImportOptions,
    /// The same, changed, and the file imported again.
    ChangeImportOptions,
    /// The unit tests of the handwritten modules, built and run.
    RunTests,
    /// The asset files no file of the project names.
    ListUnusedAssets,
    /// Asset files taken away, each with its sidecars.
    DeleteAssets,
    /// A media file from anywhere on the disk, put in the project and imported.
    ImportFile,
}

impl Verb {
    pub(crate) const ALL: [Self; 50] = [
        Self::DescribeProject,
        Self::ListGraphs,
        Self::ListSymbols,
        Self::ListNodes,
        Self::ListNodeKinds,
        Self::ListCatalog,
        Self::DescribeCatalog,
        Self::ListPins,
        Self::ListEdges,
        Self::DescribeNode,
        Self::DescribeSymbol,
        Self::FindReferences,
        Self::SearchProject,
        Self::TraceImpact,
        Self::FindPath,
        Self::ReadDiagnostics,
        Self::Validate,
        Self::Diff,
        Self::CreateDocument,
        Self::EditDocument,
        Self::EditDocuments,
        Self::Recover,
        Self::DeleteDocument,
        Self::MoveDocument,
        Self::Compile,
        Self::Build,
        Self::Publish,
        Self::Export,
        Self::ListTools,
        Self::RunTool,
        Self::RunGame,
        Self::DebugGame,
        Self::SyncCatalog,
        Self::ReadSource,
        Self::WriteSource,
        Self::ReadSettings,
        Self::ChangeSettings,
        Self::CreateProject,
        Self::ListAssets,
        Self::ReadDrafts,
        Self::InspectScene,
        Self::ComposeScene,
        Self::CreateScene,
        Self::UndoScene,
        Self::ReadImportOptions,
        Self::ChangeImportOptions,
        Self::RunTests,
        Self::ListUnusedAssets,
        Self::DeleteAssets,
        Self::ImportFile,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::DescribeProject => "describe_project",
            Self::ListGraphs => "list_graphs",
            Self::ListSymbols => "list_symbols",
            Self::ListNodes => "list_nodes",
            Self::ListNodeKinds => "list_node_kinds",
            Self::ListCatalog => "list_catalog",
            Self::DescribeCatalog => "describe_catalog",
            Self::Diff => "diff",
            Self::ListPins => "list_pins",
            Self::ListEdges => "list_edges",
            Self::DescribeNode => "describe_node",
            Self::DescribeSymbol => "describe_symbol",
            Self::FindReferences => "find_references",
            Self::SearchProject => "search_project",
            Self::TraceImpact => "trace_impact",
            Self::FindPath => "find_path",
            Self::ReadDiagnostics => "read_diagnostics",
            Self::Validate => "validate",
            Self::CreateDocument => "create_document",
            Self::EditDocument => "edit_document",
            Self::EditDocuments => "edit_documents",
            Self::Recover => "recover",
            Self::DeleteDocument => "delete_document",
            Self::MoveDocument => "move_document",
            Self::Compile => "compile",
            Self::Build => "build",
            Self::Publish => "publish",
            Self::Export => "export",
            Self::ListTools => "list_tools",
            Self::RunTool => "run_tool",
            Self::RunGame => "run_game",
            Self::DebugGame => "debug_game",
            Self::SyncCatalog => "sync_catalog",
            Self::ReadSource => "read_source",
            Self::WriteSource => "write_source",
            Self::ReadSettings => "read_settings",
            Self::ChangeSettings => "change_settings",
            Self::CreateProject => "create_project",
            Self::ListAssets => "list_assets",
            Self::ReadDrafts => "read_drafts",
            Self::InspectScene => "inspect_scene",
            Self::ComposeScene => "compose_scene",
            Self::CreateScene => "create_scene",
            Self::UndoScene => "undo_scene",
            Self::ReadImportOptions => "read_import_options",
            Self::ChangeImportOptions => "change_import_options",
            Self::RunTests => "run_tests",
            Self::ListUnusedAssets => "list_unused_assets",
            Self::DeleteAssets => "delete_assets",
            Self::ImportFile => "import_file",
        }
    }

    /// What a session needs for it, every one asked before anything is done.
    pub(crate) const fn permissions(self) -> &'static [Permission] {
        match self {
            Self::DescribeProject
            | Self::ListGraphs
            | Self::ListSymbols
            | Self::ListNodes
            | Self::ListNodeKinds
            | Self::ListCatalog
            | Self::DescribeCatalog
            | Self::Diff
            | Self::ListPins
            | Self::ListEdges
            | Self::DescribeNode
            | Self::DescribeSymbol
            | Self::FindReferences
            | Self::SearchProject
            | Self::TraceImpact
            | Self::FindPath
            | Self::ReadDiagnostics
            | Self::Validate
            // The generated source of a document also takes Compile, asked then.
            | Self::ReadSource
            | Self::ReadSettings
            | Self::ListAssets
            | Self::ListUnusedAssets
            | Self::ReadDrafts
            | Self::ReadImportOptions
            // The properties of a node also take Execute, asked then.
            | Self::InspectScene => &[Permission::Read],
            // Applying also takes Edit, asked then.
            Self::ComposeScene => &[Permission::Execute],
            // It reads a file from anywhere and has the engine import it.
            Self::ImportFile => &[Permission::Edit, Permission::Execute],
            Self::CreateDocument
            | Self::CreateScene
            | Self::EditDocument
            | Self::EditDocuments
            | Self::Recover
            | Self::WriteSource
            | Self::ChangeSettings
            | Self::UndoScene
            // Importing again also takes Execute, asked then.
            | Self::ChangeImportOptions => &[Permission::Edit],
            Self::CreateProject => &[Permission::Create],
            // The classes of the project also take its trust, asked then.
            Self::SyncCatalog => &[Permission::Compile, Permission::Execute],
            Self::DeleteDocument | Self::MoveDocument | Self::DeleteAssets => &[Permission::Delete],
            Self::Compile | Self::ListTools => &[Permission::Compile],
            // Applying what a tool proposes also takes Edit, asked then.
            Self::Build | Self::RunTool | Self::RunTests => &[Permission::Compile, Permission::Execute],
            // Running also puts the library in the project, as publishing does.
            Self::Publish | Self::RunGame | Self::DebugGame => &[
                Permission::Compile,
                Permission::Execute,
                Permission::WriteArtifact,
            ],
            Self::Export => &[
                Permission::Compile,
                Permission::Execute,
                Permission::WriteArtifact,
                Permission::Export,
            ],
        }
    }
}
