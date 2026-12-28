//! A comma separated table as Godot reads it: fields between quotes may hold commas, line
//! ends and doubled quotes.

const MARK: char = '\u{feff}';

pub(super) struct Table {
    /// The first is the header.
    rows: Vec<Vec<String>>,
    /// Whether the file began with a byte order mark, and the line end it uses.
    marked: bool,
    end: &'static str,
}

impl Table {
    pub(super) fn new<const N: usize>(header: [&str; N]) -> Self {
        Self {
            rows: vec![header.map(String::from).into()],
            marked: false,
            end: "\n",
        }
    }

    /// `None` when a quoted field never ends.
    pub(super) fn read(text: &str) -> Option<Self> {
        let marked = text.starts_with(MARK);
        let text = text.strip_prefix(MARK).map_or(text, |held| held);
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
        let mut quoted = false;
        let mut letters = text.chars().peekable();
        while let Some(letter) = letters.next() {
            match letter {
                '"' if quoted => {
                    if letters.next_if_eq(&'"').is_some() {
                        field.push('"');
                    } else {
                        quoted = false;
                    }
                }
                _ if quoted => field.push(letter),
                '"' if field.is_empty() => quoted = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\r' if letters.peek() == Some(&'\n') => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(letter),
            }
        }
        if !field.is_empty() || !row.is_empty() {
            row.push(field);
            rows.push(row);
        }
        (!quoted).then_some(Self { rows, marked, end })
    }

    /// The columns that hold a language, each with its place: not the keys, nor a comment
    /// (`_`) or a column Godot gives a meaning of its own (`?`).
    pub(super) fn locales(&self) -> Vec<(usize, String)> {
        let header = self.rows.first().into_iter().flatten();
        header
            .enumerate()
            .skip(1)
            .map(|(at, name)| (at, name.trim().to_string()))
            .filter(|(_, name)| !name.is_empty() && !name.starts_with(['_', '?']))
            .collect()
    }

    /// Gives `column` of the row of `key` these words, adding the row when there is none.
    /// Whether anything changed.
    pub(super) fn put(&mut self, key: &str, column: usize, words: &str) -> bool {
        let width = self.rows.first().map_or(0, Vec::len);
        let mut held = self.rows.iter_mut().skip(1);
        if let Some(row) = held.find(|row| row.first().is_some_and(|first| first == key)) {
            if row.get(column).is_some_and(|now| now == words) {
                return false;
            }
            row.resize(row.len().max(width), String::new());
            if let Some(cell) = row.get_mut(column) {
                *cell = words.to_string();
            }
            return true;
        }
        let row = (0..width).map(|at| match at {
            0 => key.to_string(),
            at if at == column => words.to_string(),
            _ => String::new(),
        });
        self.rows.push(row.collect());
        true
    }

    pub(super) fn written(&self) -> String {
        let mut out = String::new();
        if self.marked {
            out.push(MARK);
        }
        for row in &self.rows {
            for (at, field) in row.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                let bare = !field.contains([',', '"', '\n', '\r']) && field.trim() == field;
                if bare {
                    out.push_str(field);
                } else {
                    out.push('"');
                    out.push_str(&field.replace('"', "\"\""));
                    out.push('"');
                }
            }
            out.push_str(self.end);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Table;

    #[test]
    fn a_table_of_a_translator_is_changed_without_losing_anything() -> Result<(), &'static str> {
        let held = "\u{feff}keys,_note,en,es\r\na,\"x, y\",\"Say \"\"a\"\".\",\"Di\r\n\"\"a\"\".\"\r\nb,,Old\r\n";
        let mut table = Table::read(held).ok_or("the table was not read")?;
        assert_eq!(table.locales(), [(2, "en".into()), (3, "es".into())]);
        assert!(!table.put("a", 2, "Say \"a\"."));
        assert_eq!(table.written(), held);
        assert!(table.put("b", 2, "New"));
        assert!(table.put("c", 2, " C "));
        let kept = held.replace("b,,Old", "b,,New,") + "c,,\" C \",\r\n";
        assert_eq!(table.written(), kept);
        Ok(())
    }

    #[test]
    fn a_broken_table_is_not_read_and_one_with_no_language_names_none() {
        assert!(Table::read("keys,en\na,\"open").is_none());
        let semicolons = Table::read("keys;en\na;b\n").map(|table| table.locales());
        assert_eq!(semicolons, Some(Vec::new()));
    }
}
