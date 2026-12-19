//! The values the engine writes as text, for the closed set of forms it uses.
//! Nothing is evaluated: a form that is not known has no value, and is shown
//! as the engine wrote it.

use visual::graph::{Builtin, DataType, Float, Form, Literal, Parts};

/// The text between quotes, without its escapes.
fn quoted(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut rest = inner.chars();
    while let Some(next) = rest.next() {
        out.push(match next {
            '\\' => match rest.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                same @ ('"' | '\\' | '\'') => same,
                _ => return None,
            },
            '"' => return None,
            other => other,
        });
    }
    Some(out)
}

fn number(text: &str) -> Option<Float> {
    Float::new(text.trim().parse().ok()?)
}

/// What is between the parentheses of `name(...)`.
fn inside<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    text.strip_prefix(name)?
        .strip_prefix('(')?
        .strip_suffix(')')
}

/// The numbers of a matrix go by rows in the text of the engine and by columns
/// in a document.
fn by_columns(mut held: Vec<Float>) -> Vec<Float> {
    for (a, b) in [(1, 3), (2, 6), (5, 7)] {
        if a < held.len() && b < held.len() {
            held.swap(a, b);
        }
    }
    held
}

fn value(of: Builtin, text: &str) -> Option<Parts> {
    let parts = match of.form() {
        Form::Text => {
            let held = match inside(text, of.label()) {
                Some(held) => held,
                None => text.strip_prefix('&').map_or(text, |rest| rest),
            };
            Parts::Text(quoted(held)?.into())
        }
        Form::Handle => {
            inside(text, of.label()).filter(|held| held.is_empty())?;
            Parts::Nothing
        }
        Form::Reals(_) => {
            let held = inside(text, of.label())?.split(',').map(number);
            let held = held.collect::<Option<Vec<Float>>>()?;
            let rows = matches!(of, Builtin::Transform3D | Builtin::Basis);
            let held = if rows { by_columns(held) } else { held };
            Parts::Reals(held.into())
        }
        Form::Wholes(_) => {
            let held = inside(text, of.label())?.split(',');
            let held = held.map(|part| part.trim().parse().ok());
            Parts::Wholes(held.collect::<Option<Vec<i32>>>()?.into())
        }
    };
    of.admits(&parts).then_some(parts)
}

/// `text` as a value of type `ty`.
pub(super) fn literal(ty: DataType, text: &str) -> Option<Literal> {
    Some(match ty {
        DataType::Integer => Literal::Integer(text.parse().ok()?),
        DataType::Float => Literal::Float(number(text)?),
        DataType::Boolean => Literal::Boolean(text.parse().ok()?),
        DataType::Text => Literal::Text(quoted(text)?.into()),
        DataType::Builtin(of) => Literal::Builtin(of, value(of, text)?),
        DataType::List(_) | DataType::Map(..) => {
            let empty =
                text == "[]" || text == "{}" || text.ends_with("()") || text.ends_with("([])");
            return empty.then(|| Literal::default_of(ty));
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Builtin, DataType, Float, Literal, Parts, literal};

    fn reals(of: Builtin, text: &str) -> Vec<f64> {
        match literal(DataType::Builtin(of), text) {
            Some(Literal::Builtin(_, Parts::Reals(held))) => {
                held.iter().map(|part| part.get()).collect()
            }
            _ => Vec::new(),
        }
    }

    #[test]
    fn the_forms_the_engine_writes_are_read() {
        let text = |held: &str| Some(Literal::Text(held.into()));
        assert_eq!(literal(DataType::Text, "\"a\\\"b\\n\""), text("a\"b\n"));
        assert_eq!(literal(DataType::Text, "open"), None);
        assert_eq!(
            literal(DataType::Integer, "-9223372036854775808"),
            Some(Literal::Integer(i64::MIN))
        );
        assert_eq!(
            literal(DataType::Float, "0"),
            Float::new(0.0).map(Literal::Float)
        );
        assert_eq!(literal(DataType::Float, "inf"), None);
        assert_eq!(reals(Builtin::Vector2, "Vector2(0, -1.5)"), [0.0, -1.5]);
        assert!(reals(Builtin::Vector2, "Vector2(0)").is_empty());
        let name = Literal::Builtin(Builtin::StringName, Parts::Text("Master".into()));
        assert_eq!(
            literal(DataType::Builtin(Builtin::StringName), "&\"Master\""),
            Some(name)
        );
        let path = Literal::Builtin(Builtin::NodePath, Parts::Text("".into()));
        assert_eq!(
            literal(DataType::Builtin(Builtin::NodePath), "NodePath(\"\")"),
            Some(path)
        );
    }

    #[test]
    fn a_matrix_written_by_rows_is_kept_by_columns() {
        let read = reals(
            Builtin::Transform3D,
            "Transform3D(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)",
        );
        let columns = [
            1.0, 4.0, 7.0, 2.0, 5.0, 8.0, 3.0, 6.0, 9.0, 10.0, 11.0, 12.0,
        ];
        assert_eq!(read, columns);
    }
}
