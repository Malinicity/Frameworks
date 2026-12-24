//! The bounded text of a reading: a line for each row, its cells apart at
//! tabs, and for each list how many rows did not fit.

/// Room kept in each share for the line that says what was left out.
const LEFT: usize = 32;
/// The most bytes of one cell.
const CELL: usize = 96;
/// What stands for what was cut from a cell.
const CUT: &str = "…";

pub(super) struct Page {
    text: String,
    capacity: usize,
}

impl Page {
    pub fn new(capacity: usize) -> Self {
        Self {
            text: String::new(),
            capacity,
        }
    }

    pub fn into_text(self) -> String {
        self.text
    }

    /// Write the rows of the list `code`, at most `most` of them and as many as
    /// fit an even share of the room left among `lists` lists. `total` is how
    /// many there are, those that were never offered included.
    pub fn list(
        &mut self,
        code: &str,
        lists: usize,
        most: usize,
        total: u64,
        rows: impl IntoIterator<Item = Vec<String>>,
    ) {
        let free = self.capacity.saturating_sub(self.text.len());
        let share = free / lists.max(1);
        let end = self.text.len().saturating_add(share.saturating_sub(LEFT));
        let mut written = 0u64;
        for row in rows.into_iter().take(most) {
            let line = line(code, &row);
            if self.text.len().saturating_add(line.len()) > end {
                break;
            }
            self.text.push_str(&line);
            written += 1;
        }
        let left = total.saturating_sub(written);
        if left > 0 {
            let said = line("+", &[String::from(code), left.to_string()]);
            if self.text.len().saturating_add(said.len()) <= self.capacity {
                self.text.push_str(&said);
            }
        }
    }
}

fn line(code: &str, cells: &[String]) -> String {
    let mut line = String::from(code);
    for cell in cells {
        line.push('\t');
        let mut used = 0;
        for held in cell.chars() {
            used += held.len_utf8();
            if used > CELL {
                line.push_str(CUT);
                break;
            }
            // A tab or a line break would be another cell or another row.
            line.push(if held.is_control() { ' ' } else { held });
        }
    }
    line.push('\n');
    line
}
