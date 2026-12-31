//! A text writer that knows where it is.
//!
//! Source and its map are produced together: every line written for a site
//! records the byte range it occupies, so the map is exact by construction
//! and never reconstructed from the text afterwards.

use super::imports::{Imports, Need};
use super::late::Late;
use crate::limits::Bound;
use crate::origin::{ReceiverRole, SiteId, Span};
use crate::refusal::{Reason, Refusal};

pub(super) struct Writer {
    file: u32,
    pub text: String,
    depth: usize,
    pub spans: Vec<Span>,
    pub readable: Vec<crate::readable::Readable>,
    /// What the module has to import for what was written so far.
    uses: Imports,
    /// Inside a function body: what its frames keep of the instance.
    body: Option<ReceiverRole>,
    /// The evaluation being written, counted through the file: the lines one
    /// node writes one after the other in one block.
    occurrence: u32,
    /// The node of the last line of the evaluation.
    evaluating: Option<SiteId>,
    /// Statements the next line written starts with.
    pending: String,
    /// The most bytes `text` may hold.
    limit: usize,
    /// Set for good by the first text that did not fit.
    full: bool,
    /// The locals of the body being written that are not declared yet.
    late: Late,
}

impl Writer {
    pub fn new(file: u32, limit: usize) -> Self {
        Self {
            file,
            text: String::new(),
            depth: 0,
            spans: Vec::new(),
            readable: Vec::new(),
            uses: Imports::default(),
            body: None,
            occurrence: 0,
            evaluating: None,
            pending: String::new(),
            limit,
            full: false,
            late: Late::default(),
        }
    }

    pub(super) const fn depth(&self) -> usize {
        self.depth
    }

    pub(super) fn late(&mut self) -> &mut Late {
        &mut self.late
    }

    /// Record that what is being written needs `need` in scope.
    pub fn require(&mut self, need: Need) {
        self.uses.require(need);
    }

    pub fn uses(&mut self) -> &mut Imports {
        &mut self.uses
    }

    /// The lines written from here are the body of a function.
    pub fn enter_body(&mut self, role: ReceiverRole) {
        self.body = Some(role);
    }

    pub fn leave_body(&mut self) {
        self.body = None;
    }

    /// The lines written from here are on another path: even the same node
    /// is evaluated again.
    pub fn next_block(&mut self) {
        self.evaluating = None;
    }

    /// Begin the next line written with `statement`. It adds no line of its
    /// own, so what execution can stop at stays as it is.
    pub fn before_next(&mut self, statement: &str) {
        self.pending.push_str(statement);
        self.pending.push(' ');
    }

    /// The last line written stands for `site` as well.
    pub fn alias_previous(&mut self, site: SiteId) -> Result<(), Refusal> {
        let span = self.spans.last().copied();
        let span = span.ok_or(Refusal::internal("missing instruction for alias"))?;
        self.spans.push(Span { site, ..span });
        Ok(())
    }

    /// Whether everything written so far fitted. Nothing is ever cut short
    /// and handed out: a caller asks this before it uses the text.
    pub fn check(&self) -> Result<(), Refusal> {
        if self.full {
            Err(Refusal::new(Reason::TooLarge(Bound::Source)))
        } else {
            Ok(())
        }
    }

    /// Whether `more` bytes may be written; no once anything did not.
    fn fits(&mut self, more: usize) -> bool {
        let room = self.limit.saturating_sub(self.text.len());
        self.full |= more > room;
        !self.full
    }

    fn put(&mut self, text: &str) {
        if self.fits(text.len()) {
            self.text.push_str(text);
        }
    }

    /// The text of a line, which may declare the local it writes.
    fn put_line(&mut self, text: &str) {
        match self.late.line(text, self.depth) {
            Some(written) => self.put(&written),
            None => self.put(text),
        }
    }

    fn indent(&mut self) {
        for _ in 0..self.depth {
            self.put("    ");
        }
    }

    fn put_pending(&mut self) {
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            self.put(&pending);
        }
    }

    pub fn line(&mut self, text: &str) {
        if !text.is_empty() {
            self.indent();
            self.put_pending();
            self.put_line(text);
        }
        self.put("\n");
    }

    /// A line that stands for `site`.
    pub fn site_line(&mut self, site: SiteId, text: &str) {
        self.indent();
        self.put_pending();
        let start = self.text.len();
        self.put_line(text);
        let end = self.text.len();
        self.put("\n");
        if self.evaluating != Some(site) {
            self.evaluating = Some(site);
            self.occurrence = self.occurrence.saturating_add(1);
        }
        let role = match self.body {
            Some(role) => role,
            None => ReceiverRole::Free,
        };
        self.spans.push(Span {
            file: self.file,
            start: crate::origin::number(start),
            end: crate::origin::number(end),
            site,
            role,
            stop: self.body.is_some(),
            occurrence: self.occurrence,
        });
    }

    pub const fn file(&self) -> u32 {
        self.file
    }

    pub fn readable(&mut self, found: crate::readable::Readable) {
        self.readable.push(found);
    }

    /// A line that opens a block, and the indentation of what follows.
    pub fn open(&mut self, text: &str) {
        self.line(text);
        self.depth += 1;
    }

    /// The same for a line that stands for `site`. Gives where it begins.
    pub fn open_at(&mut self, site: SiteId, text: &str) -> usize {
        self.site_line(site, text);
        self.depth += 1;
        self.spans.last().map_or(0, |span| span.start as usize)
    }

    pub fn close(&mut self, text: &str) {
        self.depth = self.depth.saturating_sub(1);
        self.line(text);
    }

    /// Put the module documentation and the imports before everything written,
    /// moving the spans with the text they stand for.
    pub fn head(&mut self, doc: &str) {
        let mut head = [&["//! ", doc, "\n"].concat(), "\n"].concat();
        let uses = self.uses.prefix();
        if !uses.is_empty() {
            head.push_str(&uses);
            head.push('\n');
        }
        if !self.fits(head.len()) {
            return;
        }
        self.text.insert_str(0, &head);
        let shift = crate::origin::number(head.len());
        for span in &mut self.spans {
            span.start += shift;
            span.end += shift;
        }
        for body in &mut self.readable {
            body.start += shift;
            body.end += shift;
        }
    }

    /// Several lines of text written as they are, indented to the block.
    pub fn block(&mut self, text: &str) {
        for line in text.lines() {
            self.line(line);
        }
    }
}
