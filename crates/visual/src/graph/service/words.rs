//! What each of the frequent jobs is called and what it does, as an author
//! reads it.

use super::{Link, Moved, Service, Severity, Space, Until};

impl Service {
    pub const fn category(self) -> &'static str {
        match self {
            Self::Find | Self::Spawn => "Scene",
            Self::Load => "Resource",
            Self::Create => "Object",
            Self::Slide(_) | Self::Ray(_) | Self::Overlap(_) => "Physics",
            Self::Line(_) | Self::Measure | Self::Warn | Self::Complain => "Debug",
            Self::Animate(_) | Self::Change(..) => "Animation",
            Self::Sound(_) => "Audio",
            Self::Walk(..) | Self::Head(_) => "Navigation",
            Self::ShowValue | Self::ShowText => "UI",
            Self::Save | Self::Restore | Self::Delete => "Saving",
            Self::Host(_) | Self::Join(_) | Self::Leave => "Network",
            Self::Sender | Self::Peer | Self::Rules | Self::Entrust => "Network",
            Self::Selected | Self::Rename | Self::Report(_) => "Editor",
            Self::Ability(_) => "Ability",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Find => "Get Node",
            Self::Spawn => "Spawn Scene",
            Self::Load => "Load Resource",
            Self::Create => "Create Object",
            Self::Slide(Space::Plane) => "Move and Slide 2D",
            Self::Slide(Space::Solid) => "Move and Slide 3D",
            Self::Ray(Space::Plane) => "Raycast 2D",
            Self::Ray(Space::Solid) => "Raycast 3D",
            Self::Overlap(Space::Plane) => "Overlap Circle 2D",
            Self::Overlap(Space::Solid) => "Overlap Sphere 3D",
            Self::Line(Space::Plane) => "Draw Line 2D",
            Self::Line(Space::Solid) => "Draw Line 3D",
            Self::Measure => "Measure",
            Self::Warn => "Print Warning",
            Self::Complain => "Print Error",
            Self::Animate(Until::Started) => "Play Animation",
            Self::Animate(Until::Ended) => "Play Animation and Wait",
            Self::Sound(Until::Started) => "Play Sound",
            Self::Sound(Until::Ended) => "Play Sound and Wait",
            Self::Change(Moved::Number, Until::Started) => "Tween Number",
            Self::Change(Moved::Number, Until::Ended) => "Tween Number and Wait",
            Self::Change(Moved::Plane, Until::Started) => "Tween Vector2",
            Self::Change(Moved::Plane, Until::Ended) => "Tween Vector2 and Wait",
            Self::Change(Moved::Solid, Until::Started) => "Tween Vector3",
            Self::Change(Moved::Solid, Until::Ended) => "Tween Vector3 and Wait",
            Self::Change(Moved::Color, Until::Started) => "Tween Color",
            Self::Change(Moved::Color, Until::Ended) => "Tween Color and Wait",
            Self::Walk(Space::Plane, Until::Started) => "Navigate To 2D",
            Self::Walk(Space::Plane, Until::Ended) => "Navigate To 2D and Wait",
            Self::Walk(Space::Solid, Until::Started) => "Navigate To 3D",
            Self::Walk(Space::Solid, Until::Ended) => "Navigate To 3D and Wait",
            Self::Head(Space::Plane) => "Navigation Velocity 2D",
            Self::Head(Space::Solid) => "Navigation Velocity 3D",
            Self::ShowValue => "Set UI Value",
            Self::ShowText => "Set UI Text",
            Self::Save => "Save",
            Self::Restore => "Load",
            Self::Delete => "Delete Save",
            Self::Host(Link::Direct) => "Host Game",
            Self::Host(Link::Web) => "Host Game over WebSocket",
            Self::Join(Link::Direct) => "Join Game",
            Self::Join(Link::Web) => "Join Game over WebSocket",
            Self::Leave => "Leave Game",
            Self::Sender => "Remote Sender",
            Self::Peer => "Own Peer",
            Self::Rules => "Has Authority",
            Self::Entrust => "Set Authority",
            Self::Selected => "Selected Nodes",
            Self::Rename => "Rename File",
            Self::Report(Severity::Info) => "Report Info",
            Self::Report(Severity::Warning) => "Report Warning",
            Self::Report(Severity::Error) => "Report Error",
            Self::Ability(node) => node.title(),
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Find => {
                "Finds a node by its path from this one. Failed runs when there is none there, or when it is of another class."
            }
            Self::Spawn => {
                "Creates the scene, runs Before entering so that its properties can be set, and adds it to the parent: this node, or the one at the path. Failed runs when the scene, its class or the parent is not right, and nothing is left behind. Deferred adds it at the end of the frame, which the engine asks for in a physics callback."
            }
            Self::Load => {
                "Loads the resource. Failed runs when it is missing or of another class. The same resource is shared by everything that loads it."
            }
            Self::Slide(Space::Plane) => {
                "Moves this body by a velocity in units per second, sliding along what it touches. Do not multiply it by the step. Gives the velocity that is left and how many things it touched."
            }
            Self::Slide(Space::Solid) => {
                "Moves this body by a velocity in units per second, sliding along what it touches. Do not multiply it by the step. Max Step Height above 0 walks it up a step no higher than that; set the body's floor_snap_length to the same to walk down it. Gives the velocity that is left and how many things it touched."
            }
            Self::Ray(_) => {
                "Finds the first thing between two points of the world. Collider is empty when what was hit is of another class. Only in the physics step."
            }
            Self::Overlap(_) => {
                "Finds what touches a circle or sphere of the world, up to 32 things. Only in the physics step."
            }
            Self::Line(_) => {
                "Shows a line in the world for some seconds. A release build does not."
            }
            Self::Measure => {
                "Shows how many microseconds Body takes, in the monitors of the debugger of Godot. A release build does not."
            }
            Self::Create => {
                "Makes a new object of the class. A node is part of the game once it is added to one that is, and stays in memory until then unless it is freed."
            }
            Self::Warn => "Writes a warning in the debugger of Godot and continues.",
            Self::Complain => "Writes an error in the debugger of Godot and continues.",
            Self::Animate(Until::Started) => {
                "Plays an animation of the player. Failed runs when it has none by that name."
            }
            Self::Animate(Until::Ended) => {
                "Plays an animation of the player and continues when it ends. Failed runs when it has none by that name, when it is paused, stopped or replaced, and when the player is gone."
            }
            Self::Sound(Until::Started) => {
                "Plays the stream of the player from a moment in seconds. Failed runs when it has none."
            }
            Self::Sound(Until::Ended) => {
                "Plays the stream of the player and continues when it ends. Failed runs when it has none, when it is paused or stopped, and when the player is gone."
            }
            Self::Change(_, Until::Started) => {
                "Takes a property of the node to a value in some seconds. One part of it is written after a colon, as in position:x. Failed runs when the node has no such property, or is not in the game."
            }
            Self::Change(_, Until::Ended) => {
                "Takes a property of the node to a value in some seconds and continues when it arrives. Failed runs when the node has no such property, is not in the game or goes away."
            }
            Self::Walk(_, Until::Started) => {
                "Sends the agent to a place of the world. Navigation Velocity gives the velocity that follows the way. Failed runs when the map is not ready."
            }
            Self::Walk(_, Until::Ended) => {
                "Sends the agent to a place of the world and continues when it arrives. Something must move it, with Navigation Velocity in each physics step. Failed runs when the map is not ready, when the place cannot be reached, when it is sent elsewhere and when it is gone."
            }
            Self::Head(_) => {
                "Gives the velocity, in units per second, that takes the body of the agent along its way, and whether it arrived. Use it in each physics step, with Move and Slide."
            }
            Self::ShowValue => {
                "Shows a number in a bar, a slider or a box. It writes only when the number is another."
            }
            Self::ShowText => "Shows a text in a control. It writes only when the text is another.",
            Self::Save => {
                "Writes the value in a file of user://. The file it replaces is kept beside it, in the .frameworks-save folder. Failed runs when it could not be written, and then the previous one is intact."
            }
            Self::Restore => {
                "Reads a value that Save wrote. Nothing changes when the file is missing, is damaged or is of a later version. Fields added since it was written have their defaults, and Version tells which version wrote it. With Previous on, it reads the copy the last Save replaced instead, for a file found damaged."
            }
            Self::Delete => {
                "Deletes the save of a file of user://, with every copy kept of it, whatever it holds. Existed says whether there was one. Failed runs when it could not be deleted."
            }
            Self::Host(_) => {
                "Opens a game others can join, after leaving the one there was. This one is peer 1 in it. Failed runs when the port cannot be opened."
            }
            Self::Join(Link::Direct) => {
                "Goes to the game at an address and a port, after leaving the one there was. Failed runs when it cannot begin. The signals connected_to_server and connection_failed of the multiplayer object of a node say how it ended."
            }
            Self::Join(Link::Web) => {
                "Goes to the game at an address that starts with ws:// or wss://, after leaving the one there was. Failed runs when it cannot begin. The signals connected_to_server and connection_failed of the multiplayer object of a node say how it ended."
            }
            Self::Leave => "Goes out of the game. This one is alone again, and peer 1.",
            Self::Sender => {
                "The peer that asked for the remote function that is running, as the engine knows it. It is 0 when nobody did."
            }
            Self::Peer => {
                "The number of this one in the game: 1 for the host, and 0 without a game."
            }
            Self::Rules => {
                "Whether this one has authority over the node. The host has it over every node until it is given to another."
            }
            Self::Entrust => {
                "Gives authority over the node to a peer, and over what is below it when Children is on. It is not sent to the others: do the same in each game."
            }
            Self::Selected => {
                "The nodes of the class that the tool is run on (Tools > Run Tool). If the selection is another one when the change is applied, nothing changes."
            }
            Self::Rename => {
                "Plans another name or folder for a file of the project, with what Godot keeps beside it. It happens when the change is applied, and undoing it brings the file back."
            }
            Self::Report(_) => {
                "Adds a row to the report that Tools > Run Tool shows, about a file of the project written as res://. Left empty, the row is about the scene the tool looks at. A report changes nothing."
            }
            Self::Ability(node) => node.description(),
        }
    }
}
