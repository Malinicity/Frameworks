use godot::prelude::*;

#[cfg(feature = "development")]
mod bridge;
#[cfg(feature = "development")]
mod development;

struct Frameworks;

// SAFETY: registration uses gdext's generated ABI entry point; no custom
// pointer operations, unsafe engine access or manual lifetime extension.
#[gdextension]
unsafe impl ExtensionLibrary for Frameworks {}
