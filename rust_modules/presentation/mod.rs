//! What the player sees and hears and the input housekeeping around it: the
//! camera shake, the sounds of menus and the release of held input. The camera
//! itself hangs on a `SpringArm3D`. Every number is a property of a node in a
//! scene.

pub mod cast_clip;
pub mod fade;
pub mod feedback;
pub mod focus;
pub mod motion;
pub mod ragdoll;
pub mod shake;
pub mod ui_sound;
pub mod world_sound;
