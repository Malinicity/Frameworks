//! What the function of a tool is given, as the application wrote it: a value for each of its
//! parameters, and a file of the project loaded where a resource is asked for.

use super::load;
use godot::classes::ResourceLoader;
use godot::prelude::*;

const MALFORMED: &str = "tool: an argument is not well formed";

fn parsed<T: std::str::FromStr + ToGodot>(held: &str) -> Result<Variant, String> {
    let held = held.parse::<T>().map_err(|_| String::from(MALFORMED))?;
    Ok(held.to_variant())
}

fn argument(item: &Variant) -> Result<Variant, String> {
    let parts = item
        .try_to::<VarArray>()
        .map_err(|_| String::from(MALFORMED))?;
    let part = |index: usize| parts.get(index).map(|value| value.stringify().to_string());
    let (Some(what), Some(held)) = (part(0), part(1)) else {
        return Err(String::from(MALFORMED));
    };
    match what.as_str() {
        "bool" => parsed::<bool>(&held),
        "int" => parsed::<i64>(&held),
        "float" => parsed::<f64>(&held),
        "text" => Ok(GString::from(held.as_str()).to_variant()),
        "named" | "loaded" => {
            let class = part(2).ok_or_else(|| String::from(MALFORMED))?;
            // Its class is known by loading it, whether the function takes it or its name.
            let resource = if what == "loaded" {
                ResourceLoader::singleton()
                    .load(held.as_str())
                    .ok_or_else(|| ["tool: ", &held, " cannot be loaded"].concat())?
            } else {
                load(&held)?
            };
            if !resource.is_class(&class) {
                return Err([&held, " is not a ", &class].concat());
            }
            Ok(if what == "loaded" {
                resource.to_variant()
            } else {
                GString::from(held.as_str()).to_variant()
            })
        }
        _ => Err(String::from(MALFORMED)),
    }
}

/// Every argument, in the order of the parameters.
pub(super) fn made(said: &VarArray) -> Result<Vec<Variant>, String> {
    said.iter_shared().map(|item| argument(&item)).collect()
}
