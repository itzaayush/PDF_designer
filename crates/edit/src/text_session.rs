//! A text editing session for one paragraph (#2512). Opening it reads the page once; each draft
//! is laid out from that reading, on a copy of the document as it was opened, so no draft sees
//! another one's output; the commit writes into the document it was opened on, and refuses if
//! that document has changed since.

use super::in_place::{Reading, Source};
use super::{
    BlockStyle, Document, EditError, LineEdit, MAX_TYPE3_GLYPHS, TextBlock, TextEditLayout, TextLine, group_blocks, layout_draft, rewrite_block_from,
    text_lines,
};

/// One paragraph being edited: the document as it was opened, and the page's lines then.
pub struct TextSession {
    base: Document,
    base_state: pdfcraft_cos::ReadState,
    page: usize,
    block: usize,
    lines: Vec<TextLine>,
    blocks: Vec<TextBlock>,
    source: TextBlock,
    /// The paragraph read for editing in place, once a draft asks; `None` when it can't be.
    reading: std::cell::OnceCell<Option<Reading>>,
}

impl TextSession {
    /// Opens paragraph `block` on `page` (both 0-based) of `doc`.
    pub fn open(doc: &Document, page: usize, block: usize) -> Result<Self, EditError> {
        let lines = text_lines(doc, page)?;
        let blocks = group_blocks(&lines);
        let source = blocks.get(block).cloned().ok_or_else(|| EditError::Invalid(format!("page {} has no paragraph {}", page + 1, block + 1)))?;
        Ok(Self { base: doc.clone(), base_state: doc.read_state(), page, block, lines, blocks, source, reading: std::cell::OnceCell::new() })
    }

    fn of(&self) -> Source<'_> {
        Source { lines: &self.lines, blocks: &self.blocks, block: self.block }
    }

    fn reading(&self) -> Option<&Reading> {
        self.reading.get_or_init(|| Reading::open(&self.base, self.page, self.of()).unwrap_or_default()).as_ref()
    }

    /// The page's lines when it opened.
    pub(crate) fn lines(&self) -> &[TextLine] {
        &self.lines
    }

    /// The paragraph as it was when the session opened.
    pub fn source(&self) -> &TextBlock {
        &self.source
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn block(&self) -> usize {
        self.block
    }

    /// Whether `doc` is still the document the session was opened on (nothing applied since).
    pub fn is_current(&self, doc: &Document) -> bool {
        self.base_state.matches(doc)
    }

    /// Lays a draft out without writing it, as Apply writes it: in place, or else by the rewrite, on a copy of the opened
    /// document.
    pub fn layout(&self, text: &str, style: &BlockStyle) -> Result<TextEditLayout, EditError> {
        if style.is_plain()
            && let Some(reading) = self.reading()
            && let Some((letters, rect)) = reading.draft(&self.base, self.of(), text)?
        {
            let rect = if text == self.source.editor_text { Some(self.source.rect) } else { rect };
            return Ok(TextEditLayout::of(self.source.rect, rect, Some(letters)));
        }
        layout_draft(&self.base, self.page, &self.lines, &self.source, self.block, text, style)
    }

    /// The letters the draft `text` has drawn anew, each with the font it is wanted in; `None` when it isn't written in place.
    pub(crate) fn typed(&self, text: &str) -> Option<Vec<(super::RunFont, char)>> {
        self.reading()?.typed(self.of(), text)
    }

    /// Changes `doc`, the document it was opened on or a copy, into the page beneath the draft `text`
    /// ([`super::editor::show_beneath`]). `false`, and nothing changed, when the draft isn't written in place.
    pub(super) fn write_beneath(&self, doc: &mut Document, text: &str) -> Result<bool, EditError> {
        self.reading().map_or(Ok(false), |reading| reading.write_beneath(doc, self.of(), text))
    }

    /// Writes the draft into `doc`, which must still be the document the session was opened on.
    pub fn commit(&self, doc: &mut Document, text: Option<&str>, style: &BlockStyle) -> Result<LineEdit, EditError> {
        self.commit_with_limit(doc, text, style, MAX_TYPE3_GLYPHS)
    }

    pub(crate) fn commit_with_limit(
        &self,
        doc: &mut Document,
        text: Option<&str>,
        style: &BlockStyle,
        max_glyphs: usize,
    ) -> Result<LineEdit, EditError> {
        if !self.is_current(doc) {
            return Err(EditError::Invalid("the paragraph changed while it was being edited".into()));
        }
        // A rewrite can be refused after it has embedded a font for an earlier span: it runs on a
        // copy (which shares unchanged objects), and only a complete one reaches the document.
        let mut staged = doc.clone();
        let edit = rewrite_block_from(&mut staged, self.page, self.lines.clone(), self.block, text, style, max_glyphs)?;
        *doc = staged;
        Ok(edit)
    }
}
