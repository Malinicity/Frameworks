//! Showing a member of a class in Godot, as the inspector of the editor does.

use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::super::scene_edits::decimal;
use super::batch::{Batch, Made};
use super::declare::text_or_null;
use builder::Json;
use visual::authoring::Refactor;
use visual::graph::Float;
use visual::semantic::{Exported, Hint, Layers, Range};

const LAYERS: [(&str, Layers); 6] = [
    ("render_2d", Layers::Render2d),
    ("physics_2d", Layers::Physics2d),
    ("navigation_2d", Layers::Navigation2d),
    ("render_3d", Layers::Render3d),
    ("physics_3d", Layers::Physics3d),
    ("navigation_3d", Layers::Navigation3d),
];

fn float(params: &mut Params, name: &str) -> Result<Float, Refusal> {
    let held = decimal(name, &params.given(name)?)?;
    Float::new(held).ok_or_else(|| wrong(name, "a number"))
}

/// The text a parameter gives, or none of it.
fn or_empty(params: &mut Params, name: &str) -> Result<Box<str>, Refusal> {
    let held = params.optional_text(name)?;
    Ok(held.map_or_else(Box::default, String::into_boxed_str))
}

fn range(params: &mut Params) -> Result<Range, Refusal> {
    Ok(Range {
        min: float(params, "min")?,
        max: float(params, "max")?,
        step: float(params, "step")?,
        suffix: or_empty(params, "suffix")?,
        below: params.flag("below")? == Some(true),
        above: params.flag("above")? == Some(true),
    })
}

fn flags(params: &mut Params) -> Result<Vec<Box<str>>, Refusal> {
    let names = params.list("names")?.into_iter();
    let names = names.map(|held| match held {
        Json::Text(held) => Ok(held.into_boxed_str()),
        _ => Err(wrong("names", "a list of texts")),
    });
    names.collect()
}

/// How the Inspector of Godot edits the member.
fn hint(held: Json) -> Result<Hint, Refusal> {
    let mut params = Params::within("hint", held)?;
    let made = match params.text("kind")?.as_str() {
        "none" => Hint::None,
        "range" => Hint::Range(range(&mut params)?),
        "multiline" => Hint::Multiline,
        "file" => Hint::File(or_empty(&mut params, "filter")?),
        "folder" => Hint::Folder,
        "layers" => {
            let named = params.text("layers")?;
            let found = LAYERS.iter().find(|(word, _)| *word == named);
            let found = found.ok_or_else(|| wrong("layers", "one of the words of its schema"))?;
            Hint::Layers(found.1)
        }
        "flags" => Hint::Flags(flags(&mut params)?),
        "easing" => Hint::Easing,
        _ => return Err(wrong("kind", "one of the words of its schema")),
    };
    params.end()?;
    Ok(made)
}

impl Batch<'_> {
    /// `export` null stops showing the member. An object shows it, and keeps
    /// what it does not name of how it was shown.
    pub(super) fn set_export(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let held = params.given("export")?;
        params.end()?;
        let Some(variable) = self.held.symbols().variable(id) else {
            let why = "Only a variable of a class is shown in Godot";
            return Err(Refusal::new(Code::EditRefused, why));
        };
        let export = match held {
            Json::Null => None,
            held => {
                let start = match variable.export.as_deref() {
                    Some(shown) => shown.clone(),
                    None => Exported::named(&variable.name),
                };
                let params = Params::within("export", held)?;
                Some(Box::new(self.exported(start, params)?))
            }
        };
        self.settle(&Refactor::SetExport { id, export })?;
        Ok(Made::default())
    }

    fn exported(&self, mut export: Exported, mut params: Params) -> Result<Exported, Refusal> {
        if let Some(name) = params.optional_text("name")? {
            export.name = name.into();
        }
        if let Some(held) = params.take("hint") {
            export.hint = hint(held)?;
        }
        if let Some(group) = text_or_null(&mut params, "group")? {
            export.group = group.map(String::into_boxed_str);
        }
        if let Some(subgroup) = text_or_null(&mut params, "subgroup")? {
            export.subgroup = subgroup.map(String::into_boxed_str);
        }
        if let Some(help) = params.optional_text("help")? {
            export.help = help.into();
        }
        if let Some(get) = self.optional_reference(&mut params, "get")? {
            export.accessors.get = get;
        }
        if let Some(set) = self.optional_reference(&mut params, "set")? {
            export.accessors.set = set;
        }
        params.end()?;
        Ok(export)
    }
}
