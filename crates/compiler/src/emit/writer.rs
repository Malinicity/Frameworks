//! A text writer that knows where it is.
//!
//! Source and its map are produced together: every line written for a site
//! records the byte range it occupies, so the map is exact by construction
//! and never reconstructed from the text afterwards.

use crate::origin::{SiteId, Span};

pub(super) struct Writer {
    file: u32,
    pub text: String,
    depth: usize,
    pub spans: Vec<Span>,
}

impl Writer {
    pub const fn new(file: u32) -> Self {
        Self {
            file,
            text: String::new(),
            depth: 0,
            spans: Vec::new(),
        }
    }

    fn indent(&mut self) {
        for _ in 0..self.depth {
            self.text.push_str("    ");
        }
    }

    pub fn line(&mut self, text: &str) {
        if !text.is_empty() {
            self.indent();
            self.text.push_str(text);
        }
        self.text.push('\n');
    }

    /// A line that stands for `site`.
    pub fn site_line(&mut self, site: SiteId, text: &str) {
        self.indent();
        let start = self.text.len();
        self.text.push_str(text);
        let end = self.text.len();
        self.text.push('\n');
        self.spans.push(Span {
            file: self.file,
            start: crate::origin::number(start),
            end: crate::origin::number(end),
            site,
        });
    }

    /// A line that opens a block, and the indentation of what follows.
    pub fn open(&mut self, text: &str) {
        self.line(text);
        self.depth += 1;
    }

    pub fn open_at(&mut self, site: SiteId, text: &str) {
        self.site_line(site, text);
        self.depth += 1;
    }

    pub fn close(&mut self, text: &str) {
        self.depth = self.depth.saturating_sub(1);
        self.line(text);
    }

    /// Put the module documentation and the imports before everything written,
    /// moving the spans with the text they stand for.
    pub fn head(&mut self, doc: &str, uses: &str) {
        let mut head = [&["//! ", doc, "\n"].concat(), "\n"].concat();
        if !uses.is_empty() {
            head.push_str(uses);
            head.push('\n');
        }
        self.text.insert_str(0, &head);
        let shift = crate::origin::number(head.len());
        for span in &mut self.spans {
            span.start += shift;
            span.end += shift;
        }
    }

    /// Several lines of text written as they are, indented to the block.
    pub fn block(&mut self, text: &str) {
        for line in text.lines() {
            self.line(line);
        }
    }
}
