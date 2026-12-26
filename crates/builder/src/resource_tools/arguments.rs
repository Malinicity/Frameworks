//! What a run gives a function that asks for it: read from what was written in a form, checked,
//! and said to the process that runs it.

use super::{quote, scratch};
use compiler::ParamKind;

/// The longest text a function is given.
const TEXT: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub enum Argument {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    /// A file of the project, as `res://…`, holding a resource of `class`: loaded, or only
    /// named when `stored`.
    Asset {
        path: String,
        class: String,
        stored: bool,
    },
}

/// Why what was written is not what a parameter takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BadArgument {
    Bool,
    Int,
    Float,
    Text,
    Asset,
}

impl std::fmt::Display for BadArgument {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Bool => "takes true or false",
            Self::Int => "takes a whole number",
            Self::Float => "takes a number",
            Self::Text => "has a text too long",
            Self::Asset => "takes a file of the project, written as res://",
        })
    }
}

impl std::error::Error for BadArgument {}

impl Argument {
    /// What `written` says, for a parameter of `kind`.
    pub fn read(kind: &ParamKind, written: &str) -> Result<Self, BadArgument> {
        let held = written.trim();
        match kind {
            ParamKind::Bool => held.parse().map(Self::Bool).map_err(|_| BadArgument::Bool),
            ParamKind::Int => held.parse().map(Self::Int).map_err(|_| BadArgument::Int),
            ParamKind::Float => {
                let number = held.parse::<f64>().ok().filter(|held| held.is_finite());
                number.map(Self::Float).ok_or(BadArgument::Float)
            }
            ParamKind::Text => (written.len() <= TEXT)
                .then(|| Self::Text(written.to_owned()))
                .ok_or(BadArgument::Text),
            ParamKind::Asset { class, stored } => {
                let named = held.len() <= TEXT && scratch::relative(held).is_ok();
                named
                    .then(|| Self::Asset {
                        path: held.to_owned(),
                        class: class.clone(),
                        stored: *stored,
                    })
                    .ok_or(BadArgument::Asset)
            }
        }
    }

    /// As a list of texts: what it is, and what it holds. A number goes as text, for the engine
    /// would read it as a real one.
    pub(super) fn said(&self) -> String {
        let parts = match self {
            Self::Bool(held) => vec![String::from("bool"), held.to_string()],
            Self::Int(held) => vec![String::from("int"), held.to_string()],
            Self::Float(held) => vec![String::from("float"), held.to_string()],
            Self::Text(held) => vec![String::from("text"), held.clone()],
            Self::Asset {
                path,
                class,
                stored,
            } => {
                let what = if *stored { "named" } else { "loaded" };
                vec![String::from(what), path.clone(), class.clone()]
            }
        };
        let parts: Vec<String> = parts.iter().map(|part| quote(part)).collect();
        ["[", &parts.join(","), "]"].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::{Argument, BadArgument};
    use compiler::ParamKind;

    #[test]
    fn what_is_written_is_read_as_the_type_of_its_parameter_or_refused() {
        let asset = ParamKind::Asset {
            class: "Mesh".into(),
            stored: false,
        };
        for (kind, written, wanted) in [
            (ParamKind::Bool, "true", Ok(Argument::Bool(true))),
            (ParamKind::Bool, "yes", Err(BadArgument::Bool)),
            (ParamKind::Int, " -7 ", Ok(Argument::Int(-7))),
            (ParamKind::Int, "1.5", Err(BadArgument::Int)),
            (ParamKind::Float, "1.5", Ok(Argument::Float(1.5))),
            (ParamKind::Float, "inf", Err(BadArgument::Float)),
            (ParamKind::Float, "", Err(BadArgument::Float)),
            (ParamKind::Text, " a ", Ok(Argument::Text(" a ".into()))),
            (
                asset.clone(),
                "res://a/b.tres",
                Ok(Argument::Asset {
                    path: "res://a/b.tres".into(),
                    class: "Mesh".into(),
                    stored: false,
                }),
            ),
            (asset.clone(), "res://../b.tres", Err(BadArgument::Asset)),
            (
                asset.clone(),
                "/home/someone/b.tres",
                Err(BadArgument::Asset),
            ),
            (asset, "", Err(BadArgument::Asset)),
        ] {
            assert_eq!(Argument::read(&kind, written), wanted, "{written}");
        }
    }
}
