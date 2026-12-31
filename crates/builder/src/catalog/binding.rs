//! Where the pinned Rust binding differs from what the engine says of itself.
//!
//! Everything here is a fact about `godot` 0.5.6 with the features the
//! generated crate asks for. The conformance test builds a use of every
//! member that is left, so a fact that stops being true is noticed there.

use visual::catalog::Unavailable;
use visual::semantic::is_scripting_class;

/// Classes the binding leaves out on Windows, whose use belongs to threads, or
/// that run or load code of a scripting language.
pub(super) fn class(name: &str) -> Option<Unavailable> {
    match name {
        "JavaClass" | "JavaClassWrapper" | "JavaObject" | "JavaScriptBridge"
        | "JavaScriptObject" | "JNISingleton" => Some(Unavailable::Absent),
        "Thread" | "Mutex" | "Semaphore" => Some(Unavailable::Threads),
        _ if is_scripting_class(name) => Some(Unavailable::Scripting),
        _ => None,
    }
}

/// Members of other classes that assign an expression the engine then runs.
pub(super) fn scripting(class: &str, name: &str) -> bool {
    matches!(
        (class, name),
        (
            "AnimationNodeStateMachineTransition",
            "advance_expression" | "set_advance_expression"
        )
    )
}

/// Methods that cannot be called, and why.
pub(super) fn method(class: &str, name: &str) -> Option<Unavailable> {
    match (class, name) {
        ("GDExtension", "open_library" | "initialize_library" | "close_library")
        | ("OpenXRHand", "set_hand_skeleton" | "get_hand_skeleton")
        | ("SkeletonIK3D", "set_interpolation" | "get_interpolation")
        | (
            "VisualShaderNodeComment",
            "set_title" | "get_title" | "set_description" | "get_description",
        )
        | ("SceneTree", "call_group_flags" | "notify_group")
        | ("SceneTree", "notify_group_flags" | "set_group_flags")
        | ("VisualShader", "set_graph_offset" | "get_graph_offset")
        | ("GDScriptTextDocument", "codeLens" | "colorPresentation" | "foldingRange")
        | ("RefCounted", "init_ref" | "reference" | "unreference")
        | ("Object", "to_string" | "notification" | "get_script" | "set_script") => {
            Some(Unavailable::Absent)
        }
        ("ResourceLoader", "load_threaded_get" | "load_threaded_get_status")
        | ("ResourceLoader", "load_threaded_request") => Some(Unavailable::Threads),
        // The language reads scenes, copies objects, connects signals and
        // destroys objects with nodes that check what these do not.
        ("Object", "free" | "get_instance_id" | "connect")
        | ("Node", "get_node" | "duplicate")
        | ("Resource", "duplicate" | "duplicate_deep") => Some(Unavailable::Replaced),
        _ => None,
    }
}

/// Free functions that cannot be called, and why.
pub(super) fn utility(name: &str) -> Option<Unavailable> {
    match name {
        "instance_from_id" | "is_instance_valid" | "is_instance_id_valid" => {
            Some(Unavailable::Replaced)
        }
        _ => None,
    }
}

/// The type the binding gives a value that the engine states as a number. An
/// empty `name` is the result.
pub(super) fn retyped(class: &str, method: &str, name: &str) -> Option<&'static str> {
    Some(match (class, method, name) {
        ("CharFXTransform", "get_glyph_flags", "")
        | ("CharFXTransform", "set_glyph_flags", "glyph_flags") => {
            "bitfield::TextServer.GraphemeFlag"
        }
        ("CodeEdit", "add_code_completion_option", "location") => {
            "enum::CodeEdit.CodeCompletionLocation"
        }
        ("GPUParticles2D", "emit_particle", "flags") => "bitfield::GPUParticles2D.EmitFlags",
        ("GPUParticles3D", "emit_particle", "flags") => "bitfield::GPUParticles3D.EmitFlags",
        ("ProgressBar", "get_fill_mode", "") | ("ProgressBar", "set_fill_mode", "mode") => {
            "enum::ProgressBar.FillMode"
        }
        ("TextEdit", "search" | "set_search_flags", "flags") => "bitfield::TextEdit.SearchFlags",
        ("TextureProgressBar", "get_fill_mode", "")
        | ("TextureProgressBar", "set_fill_mode", "mode") => "enum::TextureProgressBar.FillMode",
        ("Tree", "get_drop_mode_flags", "") | ("Tree", "set_drop_mode_flags", "flags") => {
            "enum::Tree.DropModeFlags"
        }
        _ => return None,
    })
}

/// The class of the objects a method of the Frameworks runtime takes in a plain
/// list, which the engine then says nothing of.
pub(super) fn listed(class: &str, method: &str, name: &str) -> Option<&'static str> {
    match (class, method, name) {
        ("ItemBag", "trade", "others") => Some("ItemBag"),
        _ => None,
    }
}

/// Enumerations that are sets of bits, though the engine does not say so.
pub(super) fn is_flags(qualified: &str) -> bool {
    matches!(
        qualified,
        "FileAccess.ModeFlags"
            | "GPUParticles2D.EmitFlags"
            | "GPUParticles3D.EmitFlags"
            | "Node.DuplicateFlags"
            | "Object.ConnectFlags"
            | "SceneTree.GroupCallFlags"
            | "TextEdit.SearchFlags"
    )
}

/// Parameters of methods the engine calls that are never null, though the
/// engine does not say so.
pub(super) fn is_required(class: &str, method: &str, name: &str) -> bool {
    matches!(
        (class, method, name),
        (
            "Node",
            "_input" | "_shortcut_input" | "_unhandled_input" | "_unhandled_key_input",
            "event"
        ) | ("Control", "_gui_input", "event")
            | ("CollisionObject2D", "_input_event", "viewport" | "event")
            | (
                "ScriptExtension",
                "_instance_create" | "_placeholder_instance_create",
                "for_object"
            )
            | ("ScriptExtension", "_inherits_script", "script")
            | ("ScriptExtension", "_instance_has", "object")
            | ("EditorExportPlugin", "_customize_resource", "resource")
            | ("EditorExportPlugin", "_customize_scene", "scene")
            | ("EditorPlugin", "_handles", "object")
    )
}

/// The methods of the Frameworks runtime that only read, so that a graph asks
/// them without an execution wire.
pub(super) fn asks(class: &str, method: &str) -> bool {
    let asked: &[&str] = match class {
        "AbilitySystemComponent" => &[
            "can_activate_ability",
            "cooldown_duration",
            "cooldown_remaining",
            "cooldown_turns",
            "effect_time_remaining",
            "get_ability_level",
            "get_attribute",
            "get_base_attribute",
            "has_ability",
            "has_effect",
            "has_tag",
            "tag_count",
            "tag_time_remaining",
        ],
        "DialogueRunner" => &[
            "choice_count",
            "choice_enabled",
            "choice_text",
            "cue_at",
            "cue_count",
            "cue_kind",
            "cue_value",
            "current_line",
            "current_speaker",
            "get_dialogue_seed",
            "get_saved_int",
            "get_session_int",
            "has_visited",
            "history_count",
            "is_running",
            "line_cues",
        ],
        "GasGrant" => &["level", "number"],
        "GasNotice" => &[
            "ability_name",
            "activation_number",
            "application_succeeded",
            "commit_succeeded",
            "effect_name",
            "event_tag",
            "notice_kind",
            "was_cancelled",
        ],
        "ItemBag" => &[
            "carried_mass",
            "count_of",
            "find_item",
            "get_definition",
            "grid_size",
            "has_item",
            "item_cell",
            "item_icon",
            "item_index_at",
            "item_name",
            "item_size",
            "item_total",
            "item_turned",
            "item_units",
            "occupied_cells",
            "revision",
            "worn_item_name",
        ],
        "ItemGrid" => &["focused_item", "get_bag", "get_cell_size", "item_rect"],
        "QuestJournal" => &[
            "count_in_state",
            "get_level",
            "is_quest_ready",
            "objective_count",
            "objective_done",
            "objective_hidden",
            "objective_target",
            "objective_text",
            "quest_description",
            "quest_names",
            "quest_progress",
            "quest_state",
            "quest_title",
        ],
        "QueryRunner" => &["answer", "is_running", "points"],
        "StateTreeRunner" => &[
            "active_path",
            "active_state",
            "announced_task",
            "is_running",
            "number_variable",
            "numbers_of_task",
            "pending_tasks",
            "place_variable",
            "query_answer",
            "query_points",
            "state_time",
            "task_numbers",
            "waiting_tasks",
        ],
        _ => &[],
    };
    asked.contains(&method)
}

/// Methods that look like questions and change something: they read on, or
/// build what they give.
pub(super) fn advances(class: &str, method: &str) -> bool {
    match class {
        "StreamPeer" | "PacketPeer" | "FileAccess" => {
            method.starts_with("get_")
                && !matches!(
                    method,
                    "get_available_bytes"
                        | "get_available_packet_count"
                        | "get_packet_error"
                        | "get_encode_buffer_max_size"
                        | "get_as_text"
                        | "get_error"
                        | "get_length"
                        | "get_path"
                        | "get_path_absolute"
                        | "get_position"
                )
        }
        "DirAccess" => method == "get_next",
        "NavigationAgent2D" | "NavigationAgent3D" => method == "get_next_path_position",
        "GridMap" => method == "get_bake_meshes",
        "Node3D" => method == "get_global_transform_interpolated",
        "EditorImportPlugin" => method == "_import",
        _ => false,
    }
}

/// Whether a class that extends `class` must define `method`, where the binding
/// departs from what the engine says. `None` follows the engine.
pub(super) fn presence(class: &str, method: &str) -> Option<bool> {
    let drawn = method.starts_with("_surface_")
        || method.contains("_blend_shape_")
        || matches!(method, "_get_surface_count" | "_get_aabb");
    match class {
        "AudioStreamPlaybackResampled" if method == "_mix" => Some(false),
        "PrimitiveMesh" if drawn => Some(false),
        "EditorSyntaxHighlighter" if method == "_create" => Some(true),
        _ => None,
    }
}

/// Classes the engine registers as abstract: no instance of them can be made.
/// Those made to be extended by an extension run inside the editor, so a class
/// of the game cannot extend them.
pub(super) fn is_abstract(class: &str) -> bool {
    ABSTRACT.binary_search(&class).is_ok()
        || class == "Tween"
        || class.ends_with("Tweener")
        || (class.ends_with("Extension") && class != "GDExtension")
}

/// Ascending, to be searched.
const ABSTRACT: [&str; 116] = [
    "AnimationMixer",
    "AudioEffectSpectrumAnalyzerInstance",
    "AudioStreamGeneratorPlayback",
    "AudioStreamPlaybackInteractive",
    "AudioStreamPlaybackPlaylist",
    "AudioStreamPlaybackPolyphonic",
    "AudioStreamPlaybackSynchronized",
    "BaseMaterial3D",
    "CSGPrimitive3D",
    "CSGShape3D",
    "CanvasItem",
    "CollisionObject2D",
    "CollisionObject3D",
    "CompressedTextureLayered",
    "DirAccess",
    "DisplayServer",
    "ENetPacketPeer",
    "EditorDebuggerSession",
    "EditorExportPlatform",
    "EditorExportPlatformAppleEmbedded",
    "EditorExportPlatformPC",
    "EditorExportPreset",
    "EditorFileSystem",
    "EditorInterface",
    "EditorResourcePreview",
    "EditorToaster",
    "EditorUndoRedoManager",
    "FileAccess",
    "FileSystemDock",
    "Font",
    "GDExtensionManager",
    "GPUParticlesAttractor3D",
    "GPUParticlesCollision3D",
    "IP",
    "ImageFormatLoader",
    "ImageTextureLayered",
    "Input",
    "InputEvent",
    "InputEventFromWindow",
    "InputEventGesture",
    "InputEventMouse",
    "InputEventWithModifiers",
    "InstancePlaceholder",
    "Joint2D",
    "Joint3D",
    "Light2D",
    "Light3D",
    "Lightmapper",
    "MultiplayerAPI",
    "MultiplayerPeer",
    "NavigationServer2D",
    "NavigationServer3D",
    "Node3DGizmo",
    "Noise",
    "Occluder3D",
    "OpenXRBindingModifier",
    "OpenXRCompositionLayer",
    "OpenXRFutureResult",
    "OpenXRHapticBase",
    "OpenXRInteractionProfileEditorBase",
    "PackedDataContainerRef",
    "PacketPeer",
    "PhysicsBody2D",
    "PhysicsBody3D",
    "PhysicsDirectBodyState2D",
    "PhysicsDirectBodyState3D",
    "PhysicsDirectSpaceState2D",
    "PhysicsDirectSpaceState3D",
    "PhysicsServer2D",
    "PhysicsServer3D",
    "PlaceholderTextureLayered",
    "RenderData",
    "RenderSceneBuffers",
    "RenderSceneData",
    "RenderingDevice",
    "RenderingServer",
    "ResourceImporter",
    "ResourceUID",
    "SceneState",
    "SceneTreeTimer",
    "Script",
    "ScriptEditor",
    "ScriptEditorBase",
    "ScriptLanguage",
    "ScrollBar",
    "Separator",
    "Shader",
    "Shape2D",
    "Shape3D",
    "SkinReference",
    "Slider",
    "SpriteBase3D",
    "StreamPeer",
    "TLSOptions",
    "TextServer",
    "TextureLayeredRD",
    "TileSetSource",
    "TreeItem",
    "Tweener",
    "Viewport",
    "VisualShaderNode",
    "VisualShaderNodeConstant",
    "VisualShaderNodeGroupBase",
    "VisualShaderNodeOutput",
    "VisualShaderNodeParameter",
    "VisualShaderNodeParticleEmitter",
    "VisualShaderNodeResizableBase",
    "VisualShaderNodeSample3D",
    "VisualShaderNodeTextureParameter",
    "VisualShaderNodeVarying",
    "VisualShaderNodeVectorBase",
    "WebRTCDataChannel",
    "WebXRInterface",
    "WorkerThreadPool",
    "XRInterface",
    "XRTracker",
];
