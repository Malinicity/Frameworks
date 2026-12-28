//! The words a UI reads for a refused activation. A project may rename each in
//! its settings, under `gas_core/failure_tags/<number>`. A setting is read when its error is
//! first said and kept until the world is dropped.

use crate::facade::failure_name;
use gas_core::world::ActivationError;
use godot::classes::ProjectSettings;
use godot::prelude::*;

const UNKNOWN: &str = "Ability.Failed.Unknown";

/// The original's number and default tag of an error.
fn listed(error: ActivationError) -> Option<(&'static str, &'static str)> {
    use ActivationError as Error;
    Some(match error {
        Error::AlreadyActive => ("gas_core/failure_tags/1", "Ability.Failed.AlreadyActive"),
        Error::OnCooldown => ("gas_core/failure_tags/2", "Ability.Failed.Cooldown"),
        Error::BlockedTag => ("gas_core/failure_tags/3", "Ability.Failed.BlockedTags"),
        Error::MissingTag => ("gas_core/failure_tags/4", "Ability.Failed.MissingTags"),
        Error::InsufficientResources => ("gas_core/failure_tags/5", "Ability.Failed.Cost"),
        Error::InternalError => ("gas_core/failure_tags/6", "Ability.Failed.Internal"),
        Error::PendingRemoval => ("gas_core/failure_tags/7", "Ability.Failed.PendingRemoval"),
        Error::BlockedByActiveAbility => {
            ("gas_core/failure_tags/8", "Ability.Failed.BlockedByAbility")
        }
        Error::BlockedExternally => (
            "gas_core/failure_tags/9",
            "Ability.Failed.BlockedExternally",
        ),
        Error::MissingTarget => (
            "gas_core/failure_tags/missing_target",
            "Ability.Failed.MissingTarget",
        ),
        Error::CapacityExceeded | Error::NotFound => return None,
    })
}

pub fn failure_tag(error: ActivationError) -> StringName {
    failure_name(error, || read(error))
}

/// The setting of the error, as the project has it now.
fn read(error: ActivationError) -> StringName {
    let Some((setting, default)) = listed(error) else {
        return StringName::from(UNKNOWN);
    };
    let settings = ProjectSettings::singleton();
    if settings.has_setting(setting) {
        let said = settings.get_setting(setting);
        if let Ok(renamed) = said.try_to::<GString>() {
            return StringName::from(&renamed);
        }
    }
    StringName::from(default)
}
