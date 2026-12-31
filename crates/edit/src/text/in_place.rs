//! Editing a paragraph where it stands. Every glyph the edit keeps stays in the operator that drew
//! it, with its font, colour, spacing, marks and clip; typed letters join the operator of the text
//! they continue. Rows the edit doesn't reach keep their bytes.
//!
//! [`read`] finds the glyphs of the paragraph, [`diff`] what a draft keeps of them, [`setting`] how
//! the paragraph is set, [`flow`] where every glyph goes, [`room`] what has to make way, and
//! [`write`] changes the operators. What can't be edited this way is left to the older rewrites
//! ([`super::rewrite`]): changes of formatting, hidden text, text right to left.

use super::blocks::{BlockStyle, RangeStyle, TextBlock, row_break};
use super::interp::{Carry, TextState, interpret, to_frame};
use super::letters::{FontLetters, Letter, Place, RunFont};
use super::lines::{ContentStream, content_streams, joined, page_dict, rewritten_contents};
use super::regions::{draft_sources, paragraph_marker, splice_with_marker};
use super::rewrite::{LineEdit, coincident_ops};
use super::{Dict, Document, EditError, HashMap, Object, Op, Pieces, TextLine};
use crate::font_check::FontMatch;
use flow::{Align, Item, Layout, NewGlyph, Setting, Spaces, Typed};
use read::Paragraph;
use std::ops::Range;
use write::{Changes, Move, Piece, Stand};

mod diff;
mod draft;
mod flow;
mod marks;
mod read;
mod room;
mod scene;
mod setting;
mod write;

#[cfg(test)]
pub(crate) use draft::drawn;
pub use draft::{DraftFace, DraftFont, DraftLetters, DraftPiece, DraftRow};

/// The text after an edit, in pieces, and what drawing it takes.
struct Draft {
    items: Vec<Item>,
    /// The characters of the draft each piece is.
    chars: Vec<Range<usize>>,
    matches: FontMatch,
    /// The font typed letters are drawn in, when it is not the text's own.
    face: Option<String>,
    /// The letters another font draws, each with the text's own.
    missing: Vec<(RunFont, char)>,
    /// All letters that are drawn anew, each with the font it is wanted in.
    typed: Vec<(RunFont, char)>,
}

impl Draft {
    fn push(&mut self, item: Item, chars: Range<usize>) {
        self.items.push(item);
        self.chars.push(chars);
    }
}

/// The lines and paragraphs of a page, and one of the paragraphs.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub(super) lines: &'a [TextLine],
    pub(super) blocks: &'a [TextBlock],
    /// The paragraph's number among `blocks`.
    pub(super) block: usize,
}

/// A paragraph and all that setting it takes, read once for any number of drafts.
pub(super) struct Reading {
    page: pdfcraft_model::Page,
    streams: Vec<ContentStream>,
    pieces: Pieces,
    ops: Vec<Op>,
    resources: Dict,
    par: Paragraph,
    scene: scene::Scene,
    rows: Vec<setting::TextRow>,
    /// The page's visible area in the paragraph's frame.
    visible: scene::Box4,
    setting: Setting,
    letters: FontLetters,
    /// Where each operator of the page that shows text stands.
    stands: HashMap<usize, Stand>,
    notes: Vec<marks::Note>,
    /// The underlines and highlights of its text, each with its row.
    own: Vec<(usize, usize)>,
    /// Something painted between its rows lies over one of them.
    covered: bool,
    /// The fonts of the letters people type were looked for ([`Reading::draft`]).
    prepared: std::cell::OnceCell<()>,
}

/// Writes `draft` as the text of the paragraph. `None`: nothing was changed, and the paragraph has to be edited the
/// other way.
pub(super) fn edit(doc: &mut Document, page: usize, of: Source<'_>, draft: &str, style: &BlockStyle) -> Result<Option<LineEdit>, EditError> {
    let Some(weights) = weights(draft, style) else { return Ok(None) };
    match Reading::open(doc, page, of)? {
        Some(reading) => reading.write(doc, of, draft, (style, &weights)),
        None => Ok(None),
    }
}

/// The weight and slant a character is wanted in; `None` leaves what it has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Weight {
    bold: Option<bool>,
    italic: Option<bool>,
}

impl Weight {
    /// `font` if it looks so, else the face of its family that does.
    fn of(self, font: RunFont) -> RunFont {
        let (bold, italic) = (self.bold.unwrap_or(font.bold), self.italic.unwrap_or(font.italic));
        if (bold, italic) == (font.bold, font.italic) { font } else { font.styled(bold, italic) }
    }
}

/// The weight and slant each character of `draft` is wanted in; none when they all stay as they are. `None` when `style`
/// asks for more than that.
fn weights(draft: &str, style: &BlockStyle) -> Option<Vec<Weight>> {
    let of = |family: bool, bold: Option<bool>, italic: Option<bool>| match (family, bold.is_some() || italic.is_some()) {
        (true, true) => Some(Some(Weight { bold, italic })),
        (false, false) => Some(None),
        _ => None,
    };
    let whole = of(style.family.is_some(), style.bold, style.italic)?;
    let rest = BlockStyle { sources: Vec::new(), ranges: Vec::new(), family: None, bold: None, italic: None, ..style.clone() };
    let only_weight = |r: &RangeStyle| {
        r.resource.is_none()
            && r.size.is_none()
            && r.color.is_none()
            && r.underline.is_none()
            && r.char_spacing.is_none()
            && r.scale.is_none()
            && r.rise.is_none()
    };
    let parts: Vec<(Range<usize>, Weight)> = style
        .ranges
        .iter()
        .map(|r| Some((r.range.clone(), of(r.family.is_some(), r.bold, r.italic)??)).filter(|_| only_weight(r)))
        .collect::<Option<_>>()?;
    // The ranges count bytes of the draft as it was given.
    if !rest.is_plain() || (!parts.is_empty() && draft.contains('\r')) {
        return None;
    }
    if whole.is_none() && parts.is_empty() {
        return Some(Vec::new());
    }
    let at = |i: usize| parts.iter().find(|(range, _)| range.contains(&i)).map(|(_, weight)| *weight).or(whole).unwrap_or_default();
    Some(characters(draft).iter().zip(draft.char_indices()).map(|(_, (i, _))| at(i)).collect())
}

impl Reading {
    /// Reads a paragraph of `page`. `None` when it has to be edited the other way, whatever the draft.
    pub(super) fn open(doc: &Document, page: usize, of: Source<'_>) -> Result<Option<Self>, EditError> {
        let Source { lines, blocks, block } = of;
        let Some(b) = blocks.get(block).filter(|b| !b.invisible && !b.clips) else { return Ok(None) };
        let members: Vec<&TextLine> = b.lines.iter().filter_map(|i| lines.get(*i)).collect();
        members.iter().try_for_each(|line| line.ensure_editable())?;
        // Text drawn twice, one copy over the other, has to change in both. A font that draws Indic text in visual order
        // takes it in that order.
        let own: std::collections::HashSet<usize> = members.iter().flat_map(|l| l.ops.iter().copied()).collect();
        if members.iter().any(|l| l.hides || l.visual_order) || !coincident_ops(lines, &members).is_subset(&own) {
            return Ok(None);
        }
        let p = page_dict(doc, page)?;
        let resources = p.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
        let streams = content_streams(doc, &p.dict)?;
        let pieces = joined(&streams);
        let ops = pieces.parse().ops;
        let Some(par) = Paragraph::read(doc, &ops, &resources, lines, b)? else { return Ok(None) };
        let scene = scene::Scene::read(doc, &ops, &resources, par.dir);
        let rows = setting::text_rows(blocks, lines, par.dir);
        let [x0, y0, x1, y1] = p.crop(doc);
        let visible = scene::bounds(par.dir, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
        let around = setting::Around { par: &par, lines, blocks, block, rows: &rows, scene: &scene, page: visible };
        let (covered, setting, own) = (around.covered(), around.setting(), marks::own_shapes(&around));
        let shown = interpret(doc, &ops, &resources, &mut HashMap::new(), &mut Carry::new(), None, None)?;
        let stands = shown.iter().map(|s| (s.op, Stand::of(s))).collect();
        let notes = marks::notes(doc, &p.dict, par.dir);
        let letters = FontLetters::open(doc, page)?;
        let prepared = std::cell::OnceCell::new();
        Ok(Some(Self {
            page: p,
            streams,
            pieces,
            ops,
            resources,
            par,
            scene,
            rows,
            visible,
            setting,
            letters,
            stands,
            notes,
            own,
            covered,
            prepared,
        }))
    }

    fn around<'a>(&'a self, of: Source<'a>) -> setting::Around<'a> {
        let Source { lines, blocks, block } = of;
        setting::Around { par: &self.par, lines, blocks, block, rows: &self.rows, scene: &self.scene, page: self.visible }
    }

    /// `draft` in pieces, and where each goes.
    fn set(&self, lines: &[TextLine], draft: &[char], (style, weights): (&BlockStyle, &[Weight])) -> Result<Option<(Draft, Layout)>, EditError> {
        let builder = Builder { par: &self.par, lines, letters: &self.letters, setting: &self.setting, draft, style, weights };
        let Some(text) = builder.build()? else { return Ok(None) };
        let layout = flow::set(&self.par, &text.items, &self.setting);
        Ok(Some((text, layout)))
    }

    fn write(
        &self,
        doc: &mut Document,
        of: Source<'_>,
        draft: &str,
        (style, weights): (&BlockStyle, &[Weight]),
    ) -> Result<Option<LineEdit>, EditError> {
        let Some(b) = of.blocks.get(of.block) else { return Ok(None) };
        if !style.sources.is_empty() {
            draft_sources(b, draft, style)?;
        }
        let draft = characters(draft);
        if draft == self.par.text && weights.is_empty() {
            return Ok(Some(LineEdit::default()));
        }
        if self.covered {
            return Ok(None);
        }
        let Some((text, layout)) = self.set(of.lines, &draft, (style, weights))? else { return Ok(None) };
        if !style.allow_substitute {
            text.missing.iter().try_for_each(|(font, ch)| self.letters.check_reduced(font, *ch))?;
        }
        let mut fonts = self.resources.get(b"Font").and_then(|f| doc.dict(f)).unwrap_or_default();
        let drawing = Drawing { par: &self.par, ops: &self.ops, resources: &self.resources };
        let Some(mut changes) = drawing.changes(doc, &self.letters, &mut fonts, &text.items, &layout)? else { return Ok(None) };
        let Some(notes) = self.make_way(doc, of, (&text.items, &layout), &mut changes)? else { return Ok(None) };
        let typed = text.items.iter().any(|item| matches!(item, Item::Typed(_) | Item::Soft { space: Some(_), .. }));
        let marker = paragraph_marker(b, of.lines, &self.ops);
        if self.save(doc, changes, typed.then_some(fonts), notes, marker)?.is_none() {
            return Ok(None);
        }
        Ok(Some(LineEdit { substituted: text.face, matches: text.matches }))
    }

    /// The letters `draft` has drawn anew, each with the font it is wanted in. `None`: it would be written the other way.
    pub(super) fn typed(&self, of: Source<'_>, draft: &str) -> Option<Vec<(RunFont, char)>> {
        let draft = characters(draft);
        if draft == self.par.text {
            return Some(Vec::new());
        }
        let (text, _) = self.set(of.lines, &draft, (&BlockStyle::default(), &[])).ok().flatten().filter(|_| !self.covered)?;
        Some(text.typed)
    }

    /// Writes the page as it is beneath `draft`: without the paragraph's text, and with all that follows the text, or
    /// makes way for it, where it goes. `false`: the draft would be written the other way.
    pub(super) fn write_beneath(&self, doc: &mut Document, of: Source<'_>, draft: &str) -> Result<bool, EditError> {
        let Some((text, layout)) = self.set(of.lines, &characters(draft), (&BlockStyle::default(), &[]))? else { return Ok(false) };
        let mut changes = Changes::default();
        changes.redrawn.extend(self.par.shows.iter().map(|show| (show.op, Vec::new())));
        let Some(notes) = self.make_way(doc, of, (&text.items, &layout), &mut changes)? else { return Ok(false) };
        Ok(self.save(doc, changes, None, notes, None)?.is_some())
    }

    /// What has to move with the text set as `layout`: its underlines, highlights and links, and what is below a paragraph
    /// that grows. Returns the changed annotations; `None` when the page draws something in a way that can't be moved.
    fn make_way(
        &self,
        doc: &Document,
        of: Source<'_>,
        (items, layout): (&[Item], &Layout),
        changes: &mut Changes,
    ) -> Result<Option<HashMap<usize, Dict>>, EditError> {
        let around = self.around(of);
        let follow = marks::Follow { around: &around, items, layout };
        if follow.shapes(&self.own, &self.ops, changes).is_none() {
            return Ok(None);
        }
        let mut notes = follow.notes(doc, &self.notes);
        if let Some(shift) = self.shift(&around, layout).ok_or_else(no_room)? {
            let by = (shift.down * self.par.dir.1, -shift.down * self.par.dir.0);
            if room::apply(&shift, by, &around, &self.ops, changes).is_none() {
                return Ok(None);
            }
            for n in &shift.notes {
                if let Some(note) = self.notes.get(*n) {
                    notes.entry(*n).or_insert_with(|| marks::shifted(doc, &note.dict, by));
                }
            }
        }
        Ok(Some(notes))
    }

    /// What moves down for the text set as `layout`, when it needs more height than it had; `None` when the page has no
    /// room.
    fn shift(&self, around: &setting::Around<'_>, layout: &Layout) -> Option<Option<room::Shift>> {
        let grown = layout.rows.last().zip(self.par.rows.last()).map_or(0.0, |(new, old)| old.across - new.across);
        if grown <= 0.3 {
            return Some(None);
        }
        let own = self.own.iter().map(|(s, _)| *s).collect();
        let room =
            room::Room { around, stands: &self.stands, layout, notes: &self.notes, own: &own, lead: self.setting.lead, right: self.setting.right };
        room.find(grown).map(Some)
    }

    /// Writes `changes` into the page, with `fonts` as its fonts when they changed. `None`: the page draws its text in a
    /// way this can't change.
    fn save(
        &self,
        doc: &mut Document,
        changes: Changes,
        fonts: Option<Dict>,
        notes: HashMap<usize, Dict>,
        marker: Option<Range<usize>>,
    ) -> Result<Option<()>, EditError> {
        let Some(patches) = write::patches(&self.ops, &self.stands, changes) else { return Ok(None) };
        let patched = patches.keys().copied().collect();
        let spliced = |marker| {
            splice_with_marker(&self.pieces, &self.ops, marker, usize::MAX, Vec::new(), &patched, |i, _| patches.get(&i).cloned().unwrap_or_default())
        };
        // The marker keeps the paragraph one for later edits. It may end in a stream that can't be changed.
        let marked = marker.is_some().then(|| rewritten_contents(doc, &self.streams, spliced(marker)));
        let contents = match marked {
            Some(Ok(contents)) => contents,
            _ => rewritten_contents(doc, &self.streams, spliced(None))?,
        };
        let resources = fonts.map(|fonts| {
            let mut resources = self.resources.clone();
            resources.set(b"Font".to_vec(), Object::Dict(fonts));
            resources
        });
        doc.update_dict(self.page.obj, |d| {
            d.set(b"Contents".to_vec(), contents);
            if let Some(resources) = resources {
                d.set(b"Resources".to_vec(), Object::Dict(resources));
            }
        })?;
        marks::write_notes(doc, self.page.obj, &self.notes, notes)?;
        Ok(Some(()))
    }
}

/// The page is full: what the person can do about it.
fn no_room() -> EditError {
    EditError::Invalid("there is no room on the page for text this long: shorten it, make it smaller or give it a wider box".into())
}

/// The characters of a draft: one line break for each kind there is.
fn characters(draft: &str) -> Vec<char> {
    draft.replace("\r\n", "\n").chars().map(|c| if row_break(c) { '\n' } else { c }).collect()
}

struct Builder<'a> {
    par: &'a Paragraph,
    lines: &'a [TextLine],
    letters: &'a FontLetters,
    setting: &'a Setting,
    draft: &'a [char],
    style: &'a BlockStyle,
    /// The weight and slant of each character of the draft, when some are to change.
    weights: &'a [Weight],
}

impl Builder<'_> {
    /// The draft in pieces: what stays of the source, and what was typed, in the font that has it. `None` when a letter
    /// can only be drawn by the older rewrites.
    fn build(&self) -> Result<Option<Draft>, EditError> {
        let par = self.par;
        let row_at = |i: usize| par.text.get(..=i).map_or(0, |t| t.iter().filter(|c| **c == '\n').count());
        let wraps = |i: usize| par.text.get(i) == Some(&'\n') && !self.setting.hard.get(row_at(i)).copied().unwrap_or(true);
        let from = diff::kept(&par.text, self.draft, wraps);
        // The cluster each character of the source starts.
        let mut starts = vec![None; par.text.len()];
        for (c, cluster) in par.clusters.iter().enumerate() {
            if let Some(slot) = starts.get_mut(cluster.text.start) {
                *slot = Some(c);
            }
        }
        // A break between two rows whose text is gone but for a few letters was typed, like the text around it.
        let stays: std::collections::HashSet<usize> = from.iter().flatten().copied().collect();
        let keeps = |row: usize| {
            let letters = || par.clusters.iter().filter(|c| c.row == row && !c.blank);
            letters().filter(|c| stays.contains(&c.text.start)).count() * 3 >= letters().count()
        };
        let wrapped = |p: usize| wraps(p) && (keeps(row_at(p)) || keeps(row_at(p).saturating_sub(1)));
        let spaces = Spaces::of(par, self.setting.align == Align::Justify);
        let mut out = Draft { items: Vec::new(), chars: Vec::new(), matches: FontMatch::Exact, face: None, missing: Vec::new(), typed: Vec::new() };
        let mut i = 0;
        while let Some(ch) = self.draft.get(i) {
            let source = from.get(i).copied().flatten();
            if let Some(p) = source.filter(|p| par.text.get(*p) == Some(&'\n')) {
                let row = row_at(p);
                out.push(if wrapped(p) { self.wrap(row, &spaces) } else { Item::Hard { row: Some(row) } }, i..i + 1);
                i += 1;
                continue;
            }
            if *ch == '\n' {
                out.push(Item::Hard { row: None }, i..i + 1);
                i += 1;
                continue;
            }
            // A cluster stays when all its characters are there.
            let whole = source.and_then(|p| starts.get(p).copied().flatten()).and_then(|c| Some((c, par.clusters.get(c)?.text.clone())));
            let whole = whole.filter(|(_, text)| (0..text.len()).all(|k| from.get(i + k).copied().flatten() == Some(text.start + k)));
            if let Some((c, _)) = &whole {
                self.join_rows(*c, &spaces, i, &mut out);
            }
            let own = whole.as_ref().and_then(|(c, _)| par.show_of(par.clusters.get(*c)?));
            if let Some((c, text)) = whole
                && own.is_none_or(|show| self.looks_right(show, i..i + text.len()))
            {
                out.push(Item::Kept(c), i..i + text.len());
                i += text.len();
                continue;
            }
            // A letter of the page in another weight is drawn anew, by the operator that drew it.
            let (show, face) = own.map_or_else(|| self.host(i, &from, &out.items), |show| (show, show));
            let weight = self.weight(i);
            if weight != Weight::default() && self.font(face).is_some_and(|font| self.letters.is_standard(&font)) {
                return Ok(None);
            }
            let rest = self.draft.get(i..).unwrap_or_default();
            let len = rest.iter().position(|c| c.is_whitespace()).unwrap_or(rest.len());
            let word = rest.get(..len).unwrap_or_default();
            if word.iter().any(|c| read::joins(*c)) {
                let Some(typed) = self.word(&word.iter().collect::<String>(), (show, face), weight, &mut out) else { return Ok(None) };
                out.push(Item::Typed(typed), i..i + len);
                i += len;
                continue;
            }
            i += 1;
            if ch.is_control() && !ch.is_whitespace() {
                continue;
            }
            let Some(typed) = self.letter(*ch, (show, face), weight, &spaces, &mut out) else { return Ok(None) };
            out.push(Item::Typed(typed), i - 1..i);
        }
        Ok(self.spaces_read(&out.items).then_some(out))
    }

    fn weight(&self, i: usize) -> Weight {
        self.weights.get(i).copied().unwrap_or_default()
    }

    /// Whether text drawn in `show` has the weight and slant wanted for the characters `at` of the draft.
    fn looks_right(&self, show: usize, mut at: Range<usize>) -> bool {
        self.weights.is_empty() || self.font(show).is_none_or(|font| at.all(|i| self.weight(i).of(font.clone()) == font))
    }

    /// Whether the spaces typed read back as they were. Where the font has none, a gap or another font's space reads
    /// as one space between words, but spaces side by side, or at the start or the end of the text, get lost, and so do
    /// gaps between single letters, which read as letters set apart.
    fn spaces_read(&self, items: &[Item]) -> bool {
        let shows_text = |item: Option<&Item>| match item {
            Some(Item::Kept(c)) => self.par.clusters.get(*c).is_some_and(|c| !c.blank),
            Some(Item::Typed(t)) => !t.blank,
            Some(Item::Soft { .. }) => true,
            Some(Item::Hard { .. }) | None => false,
        };
        let gap = |item: &Item| matches!(item, Item::Typed(t) if t.blank && t.glyphs.is_empty());
        let mut words = items.split(gap).map(|word| word.iter().filter(|item| shows_text(Some(item))).count());
        if items.iter().filter(|item| gap(item)).count() > 2 && words.all(|letters| letters < 2) {
            return false;
        }
        items.iter().enumerate().all(|(i, item)| {
            let Item::Typed(t) = item else { return true };
            let alone = || i > 0 && shows_text(items.get(i - 1)) && shows_text(items.get(i + 1));
            !t.blank || self.font(t.show).is_some_and(|font| self.letters.letter(&font, ' ').is_some()) || alone()
        })
    }

    /// The break before `row`, where the text only wrapped, and the space it stands for.
    fn wrap(&self, row: usize, spaces: &Spaces) -> Item {
        let par = self.par;
        let first = par.rows.get(row).map_or(0, |r| r.clusters.start);
        let before = first.checked_sub(1).and_then(|c| par.clusters.get(c));
        let glued = |c: char| {
            matches!(u32::from(c), 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF) || matches!(c, '-' | '\u{2010}' | '\u{2013}' | '\u{2014}')
        };
        let last = before.and_then(|c| par.text.get(c.text.end.checked_sub(1)?)).copied().unwrap_or(' ');
        let apart = self.soft_gap(row).map_or(!glued(last), |gap| gap > 0) && !last.is_whitespace();
        let show = before.and_then(|c| par.show_of(c)).unwrap_or(0);
        Item::Soft { row, space: if apart { Some(self.space(show, Weight::default(), spaces)) } else { None } }
    }

    /// The spaces a wrap an earlier edit made took away.
    fn soft_gap(&self, row: usize) -> Option<usize> {
        let first = self.par.rows.get(row).and_then(|r| self.par.clusters.get(r.clusters.start))?;
        let line = self.par.show_of(first).and_then(|s| self.par.shows.get(s)).and_then(|s| self.lines.get(s.line))?;
        line.soft_break.then_some(line.soft_gap)
    }

    /// A wrap whose line break the draft leaves out, before character `at`: the text goes on after the space before it.
    fn join_rows(&self, cluster: usize, spaces: &Spaces, at: usize, out: &mut Draft) {
        let Some(row) = self.par.clusters.get(cluster).map(|c| c.row) else { return };
        let starts = self.par.rows.get(row).is_some_and(|r| r.clusters.start == cluster) && row > 0;
        let blank = |i: &Item| matches!(i, Item::Kept(c) if self.par.clusters.get(*c).is_some_and(|c| c.blank && c.row + 1 == row));
        if starts && !self.setting.hard.get(row).copied().unwrap_or(true) && out.items.last().is_some_and(blank) {
            out.push(self.wrap(row, spaces), at..at);
        }
    }

    /// The operator that text typed at character `i` of the draft is drawn in, and the one whose font it takes: those of
    /// the text it replaces, else of the text before it, else after it.
    fn host(&self, i: usize, from: &[Option<usize>], items: &[Item]) -> (usize, usize) {
        let par = self.par;
        let show_at = |p: usize| {
            let c = par.clusters.partition_point(|c| c.text.end <= p);
            let near = par.clusters.get(c).into_iter().chain(par.clusters.iter().skip(c + 1)).find_map(|c| par.show_of(c));
            near.or_else(|| par.clusters.iter().take(c).rev().find_map(|c| par.show_of(c)))
        };
        // Find and replace says which run each part takes its style from.
        if !self.style.sources.is_empty() {
            let byte: usize = self.draft.get(..i).unwrap_or_default().iter().map(|c| c.len_utf8()).sum();
            let line = self.style.sources.iter().find(|(range, _)| range.contains(&byte)).map(|(_, line)| *line);
            let before = from.get(..i).unwrap_or_default().iter().rev().find_map(|p| *p).map_or(0, |p| p + 1);
            let in_line = |s: &usize| par.shows.get(*s).is_some_and(|show| Some(show.line) == line);
            if let Some(show) = show_at(before).filter(in_line).or_else(|| (0..par.shows.len()).find(in_line)) {
                return (show, show);
            }
        }
        let before = from.get(..i).unwrap_or_default().iter().rposition(Option::is_some);
        let next = from.get(i..).unwrap_or_default().iter().find_map(|p| *p).unwrap_or(par.text.len());
        let last = before.and_then(|b| from.get(b).copied().flatten());
        // Text was taken away here: what is typed instead looks like it.
        let gone = last.map_or(0, |p| p + 1)..next;
        let replaced = gone.clone().find(|p| par.text.get(*p).is_some_and(|c| !c.is_whitespace()));
        let typed = items.iter().rev().find_map(|item| match item {
            Item::Typed(t) => Some((t.show, t.face)),
            _ => None,
        });
        match (replaced, last) {
            // The letters typed one after the other stay together.
            _ if before.is_none_or(|b| b + 1 < i) && typed.is_some() => typed.unwrap_or_default(),
            (Some(p), _) => show_at(p).map_or((0, 0), |show| (show, show)),
            (None, Some(p)) => {
                let own = show_at(p).unwrap_or(0);
                // A space can be drawn in a font of its own, which is not the one the words around it are in.
                let letter = |p: &usize| par.text.get(*p).is_some_and(|c| !c.is_whitespace());
                let state = |s: usize| par.shows.get(s).map(|s| TextState::of(&s.state));
                let (left, right) = ((0..p).rev().find(letter).and_then(show_at), (p + 1..par.text.len()).find(letter).and_then(show_at));
                let Some(left) =
                    left.filter(|left| !letter(&p) && state(*left) != state(own) && right.is_none_or(|right| state(right) != state(own)))
                else {
                    return (own, own);
                };
                let mut painted = state(own);
                if let Some(painted) = &mut painted {
                    painted.font = state(left).and_then(|s| s.font);
                }
                (if painted == state(left) { own } else { left }, left)
            }
            (None, None) => show_at(0).map_or((0, 0), |show| (show, show)),
        }
    }

    fn font(&self, show: usize) -> Option<RunFont> {
        self.par.shows.get(show)?.font()
    }

    /// Points per em of text drawn in `show`, and what its character spacing adds after a letter.
    fn scale(&self, show: usize) -> (f64, f64) {
        let Some(show) = self.par.shows.get(show) else { return (1.0, 0.0) };
        let state = &show.state;
        (state.size * state.scale * show.unit, state.char_spacing * state.scale * show.unit)
    }

    fn note(&self, letter: &Letter, out: &mut Draft) {
        if letter.matches > out.matches || (letter.matches == out.matches && out.face.is_none()) {
            out.face.clone_from(&letter.face);
        }
        out.matches = out.matches.max(letter.matches);
    }

    fn space(&self, show: usize, weight: Weight, spaces: &Spaces) -> Typed {
        let (em, spacing) = self.scale(show);
        let space_of = |show: usize| self.font(show).and_then(|font| self.letters.letter(&weight.of(font), ' '));
        // Where its font has none, as the paragraph draws its other spaces, if it draws them.
        let drawn = || self.par.clusters.iter().filter(|c| c.blank).find_map(|c| self.par.show_of(c)).and_then(space_of);
        let found = space_of(show).or_else(drawn);
        let (glyphs, advance) = match found {
            Some(Letter { advance, place, .. }) => {
                let glyph = NewGlyph { place, text: " ".into(), x: 0.0, y: 0.0, advance };
                (vec![glyph], (advance * em + spacing) * spaces.drawn)
            }
            None => (Vec::new(), spaces.typical),
        };
        Typed { text: " ".into(), show, face: show, glyphs, advance, width: advance, blank: true }
    }

    fn letter(&self, ch: char, (show, face): (usize, usize), weight: Weight, spaces: &Spaces, out: &mut Draft) -> Option<Typed> {
        if ch.is_whitespace() {
            return Some(Typed { text: ch.to_string(), face, ..self.space(show, weight, spaces) });
        }
        let font = weight.of(self.font(face)?);
        let letter = self.letters.letter(&font, ch).filter(|l| l.place != Place::Outlines)?;
        self.note(&letter, out);
        out.typed.push((font.clone(), ch));
        if letter.matches != FontMatch::Exact {
            out.missing.push((font, ch));
        }
        let (em, spacing) = self.scale(show);
        let glyph = NewGlyph { place: letter.place, text: ch.to_string(), x: 0.0, y: 0.0, advance: letter.advance };
        let width = letter.advance * em;
        Some(Typed {
            text: ch.to_string(),
            show,
            face,
            glyphs: vec![glyph],
            advance: width + spacing + flow::tracking(self.par, face),
            width,
            blank: false,
        })
    }

    /// A word whose letters depend on their neighbours, shaped as a whole.
    fn word(&self, text: &str, (show, face): (usize, usize), weight: Weight, out: &mut Draft) -> Option<Typed> {
        let font = weight.of(self.font(face)?);
        let shaper = self.letters.shaper(&font, text)?;
        let run = pdfcraft_fonts::source_shaping::shape(shaper.bytes, text).ok()?;
        out.typed.extend(text.chars().map(|ch| (font.clone(), ch)));
        let (em, _) = self.scale(show);
        let glyphs = run.glyphs.iter().map(|g| {
            let id = u16::try_from(g.id.to_u32()).ok()?;
            let advance = pdfcraft_fonts::embedding::glyph_advance(shaper.bytes, id)?;
            Some(NewGlyph { place: Place::Program(shaper.program, id), text: g.text.clone(), x: g.position[0], y: g.position[1], advance })
        });
        let glyphs: Vec<NewGlyph> = glyphs.collect::<Option<_>>()?;
        self.note(&Letter { matches: shaper.matches, face: shaper.face, advance: run.advance, place: Place::Outlines }, out);
        let width = run.advance * em;
        Some(Typed { text: text.to_owned(), show, face, glyphs, advance: width, width, blank: false })
    }
}

/// Turns a layout into changes of the page's operators.
struct Drawing<'a> {
    par: &'a Paragraph,
    ops: &'a [Op],
    resources: &'a Dict,
}

impl Drawing<'_> {
    fn changes(
        &self,
        doc: &mut Document,
        letters: &FontLetters,
        fonts: &mut Dict,
        items: &[Item],
        layout: &Layout,
    ) -> Result<Option<Changes>, EditError> {
        let par = self.par;
        // The letters typed, in the order they are drawn, and where the fonts have them.
        let typed = |i: usize| -> Option<&Typed> {
            match items.get(i)? {
                Item::Typed(t) => Some(t),
                // The space of a wrap shows where the text goes on in the row.
                Item::Soft { space: Some(t), .. } => {
                    let (place, next) = (layout.places.get(i).copied()??, layout.places.get(i + 1).copied()??);
                    (place.row == next.row).then_some(t)
                }
                _ => None,
            }
        };
        let wanted: Vec<(String, Place)> =
            (0..items.len()).filter_map(typed).flat_map(|t| t.glyphs.iter().map(|g| (g.text.clone(), g.place.clone()))).collect();
        let mut codes = letters.write(doc, fonts, &wanted)?.into_iter();

        let mut pieces: Vec<Vec<(Option<usize>, Piece)>> = par.shows.iter().map(|_| Vec::new()).collect();
        let stands: Option<Vec<Standing>> = (0..par.shows.len()).map(|s| self.standing(s)).collect();
        let Some(stands) = stands else { return Ok(None) };
        // The operator and piece each row starts with.
        let mut firsts: Vec<Option<(usize, usize)>> = vec![None; layout.rows.len()];
        for (i, item) in items.iter().enumerate() {
            let Some(place) = layout.places.get(i).copied().flatten() else {
                if let Some(t) = typed(i) {
                    codes.by_ref().take(t.glyphs.len()).for_each(drop);
                }
                continue;
            };
            let Some(row) = layout.rows.get(place.row) else { return Ok(None) };
            let mut add = |show: usize, glyph: Option<usize>, piece: Piece, blank: bool| {
                if let Some(list) = pieces.get_mut(show) {
                    if !blank && let Some(first @ None) = firsts.get_mut(place.row) {
                        *first = Some((show, list.len()));
                    }
                    list.push((glyph, piece));
                }
            };
            if let Item::Kept(c) = item {
                let Some(cluster) = par.clusters.get(*c) else { return Ok(None) };
                let down = row.across - par.rows.get(cluster.row).map_or(0.0, |r| r.across);
                for g in cluster.glyphs.clone() {
                    let (Some(glyph), Some(stand)) = (par.glyphs.get(g), par.glyphs.get(g).and_then(|g| stands.get(g.show))) else { return Ok(None) };
                    let Some((x, y)) = stand.inward(place.start - cluster.start, down) else { return Ok(None) };
                    let piece = Piece {
                        x: glyph.at + x,
                        y,
                        rise: 0.0,
                        code: glyph.code.clone(),
                        font: None,
                        advance: glyph.advance,
                        opens: Vec::new(),
                        closes: Vec::new(),
                    };
                    add(glyph.show, Some(g), piece, cluster.blank);
                }
                continue;
            }
            let Some(t) = typed(i) else { continue };
            let Some(stand) = stands.get(t.show) else { return Ok(None) };
            let count = t.glyphs.len();
            for (k, glyph) in t.glyphs.iter().enumerate() {
                let Some((font, code)) = codes.next() else { return Ok(None) };
                let along = place.start + glyph.x * stand.em;
                let Some((x, y)) = stand.inward(along - stand.along, row.across + stand.raised - stand.across) else { return Ok(None) };
                let word_spacing = if code == [32] { stand.word_spacing } else { 0.0 };
                let advance = (glyph.advance * stand.size + stand.char_spacing + word_spacing) * stand.scale;
                let marks = (count > 1 || t.text.chars().any(read::joins)).then(|| write::mark_word(&t.text));
                let (opens, closes) = marks.map_or((None, None), |[open, close]| ((k == 0).then_some(open), (k + 1 == count).then_some(close)));
                let font = (font != stand.font).then_some(font);
                let piece = Piece {
                    x,
                    y,
                    rise: glyph.y * stand.size,
                    code,
                    font,
                    advance,
                    opens: opens.into_iter().collect(),
                    closes: closes.into_iter().collect(),
                };
                add(t.show, None, piece, t.blank);
            }
        }

        let mut changes = Changes::default();
        // Rows that start somewhere else than in the source say why: a later edit has to know.
        for (n, (row, first)) in layout.rows.iter().zip(&firsts).enumerate().skip(1) {
            let Some((show, at)) = first.filter(|_| row.fresh) else { continue };
            let gap = row.wrapped.then(|| self.wrapped_spaces(items, layout, n));
            if let Some((_, piece)) = pieces.get_mut(show).and_then(|p| p.get_mut(at)) {
                let mut marks = write::mark_break(gap).to_vec();
                marks.append(&mut piece.opens);
                piece.opens = marks;
            }
        }
        self.forget_breaks(items, layout, &mut changes);
        self.spans(doc, items, &pieces, &mut changes);
        let across = (-par.dir.1, par.dir.0);
        for (s, (show, list)) in par.shows.iter().zip(pieces).enumerate() {
            let whole = list.len() == show.glyphs.len() && list.iter().zip(show.glyphs.clone()).all(|((glyph, _), g)| *glyph == Some(g));
            let first = list.first().zip(par.glyphs.get(show.glyphs.start)).map(|((_, p), g)| (p.x - g.at, p.y));
            let same = |(x, y): Move| {
                list.iter()
                    .zip(show.glyphs.clone())
                    .all(|((_, p), g)| par.glyphs.get(g).is_some_and(|g| (p.x - g.at - x).abs() < 1e-7 && (p.y - y).abs() < 1e-7))
            };
            let marks: Vec<Op> = list.iter().flat_map(|(_, p)| p.opens.iter().chain(&p.closes).cloned()).collect();
            if let Some(by) = first.filter(|by| whole && same(*by))
                && marks.len() == list.first().map_or(0, |(_, p)| p.opens.len())
            {
                if !marks.is_empty() {
                    changes.before.insert(show.op, marks);
                }
                if by.0.abs() > 1e-6 || by.1.abs() > 1e-6 {
                    let Some(stand) = stands.get(s) else { return Ok(None) };
                    let (along, down) = stand.outward(by);
                    changes.moved.insert(show.op, (along * par.dir.0 + down * across.0, along * par.dir.1 + down * across.1));
                }
            } else if !(show.glyphs.is_empty() && list.is_empty()) {
                changes.redrawn.insert(show.op, list.into_iter().map(|(_, p)| p).collect());
            }
        }
        Ok(Some(changes))
    }

    /// How many spaces the wrap before row `n` took.
    fn wrapped_spaces(&self, items: &[Item], layout: &Layout, n: usize) -> usize {
        let blank = |item: &Item| match item {
            Item::Kept(c) => self.par.clusters.get(*c).is_some_and(|c| c.blank),
            Item::Typed(t) => t.blank,
            Item::Soft { space, .. } => space.is_some(),
            Item::Hard { .. } => false,
        };
        let first = layout.places.iter().zip(items).position(|(p, item)| p.is_some_and(|p| p.row == n) && !blank(item)).unwrap_or(0);
        items
            .get(..first)
            .unwrap_or_default()
            .iter()
            .rev()
            .take_while(|item| blank(item) || matches!(item, Item::Soft { .. }))
            .filter(|item| blank(item))
            .count()
    }

    /// Takes away the marks of breaks that are no longer there.
    fn forget_breaks(&self, items: &[Item], layout: &Layout, changes: &mut Changes) {
        for (r, row) in self.par.rows.iter().enumerate().skip(1) {
            let Some(op) =
                self.par.clusters.get(row.clusters.start).and_then(|c| self.par.show_of(c)).and_then(|s| self.par.shows.get(s)).map(|s| s.op)
            else {
                continue;
            };
            let Some(marker) = write::break_marker(self.ops, op) else { continue };
            let starts = items.iter().zip(&layout.places).any(|(item, place)| {
                matches!(item, Item::Kept(c) if row.clusters.contains(c))
                    && place.is_some_and(|p| layout.rows.get(p.row).is_some_and(|n| n.source == Some(r)))
            });
            if !starts {
                changes.replaced.extend(marker.map(|i| (i, Vec::new())));
            }
        }
    }

    /// Text that `/ActualText` stands for reads as it is after the edit.
    fn spans(&self, doc: &Document, items: &[Item], pieces: &[Vec<(Option<usize>, Piece)>], changes: &mut Changes) {
        let par = self.par;
        let spans: std::collections::BTreeSet<usize> = par.shows.iter().filter_map(|s| s.span).collect();
        for span in spans {
            let shows: Vec<usize> = write::spanned(par, span).collect();
            let as_it_was = |s: &usize| {
                let glyphs = par.shows.get(*s).map_or(0..0, |s| s.glyphs.clone());
                pieces.get(*s).is_some_and(|list| list.len() == glyphs.len() && list.iter().zip(glyphs).all(|((glyph, _), g)| *glyph == Some(g)))
            };
            if shows.iter().all(as_it_was) {
                continue;
            }
            let inside = |item: &Item| match item {
                Item::Kept(c) => par.clusters.get(*c).and_then(|c| par.show_of(c)).is_some_and(|s| shows.contains(&s)),
                Item::Typed(t) => shows.contains(&t.show),
                Item::Soft { .. } | Item::Hard { .. } => false,
            };
            let (first, last) = (items.iter().position(inside), items.iter().rposition(inside));
            let mut text = String::new();
            for item in first.zip(last).and_then(|(a, b)| items.get(a..=b)).unwrap_or_default() {
                match item {
                    Item::Kept(c) => text.extend(par.clusters.get(*c).and_then(|c| par.text.get(c.text.clone())).unwrap_or_default()),
                    Item::Typed(t) => text.push_str(&t.text),
                    Item::Soft { space, .. } => text.push_str(space.as_ref().map_or("", |s| &s.text)),
                    Item::Hard { .. } => text.push(' '),
                }
            }
            let named = |name: &[u8]| self.resources.get(b"Properties").and_then(|p| doc.dict(p)).and_then(|p| doc.dict(p.get(name)?));
            if let Some(op) = self.ops.get(span).and_then(|op| write::reads_as(op, &text, &named)) {
                changes.replaced.insert(span, vec![op]);
            }
        }
    }

    fn standing(&self, s: usize) -> Option<Standing> {
        let par = self.par;
        let show = par.shows.get(s)?;
        let state = &show.state;
        let trm = show.tm.then(&state.ctm);
        let (along, across) = to_frame(par.dir, trm.apply(0.0, 0.0));
        let row = par.clusters.iter().find(|c| par.show_of(c) == Some(s)).and_then(|c| par.rows.get(c.row));
        let back = super::Matrix([trm.0[0], trm.0[1], trm.0[2], trm.0[3], 0.0, 0.0]);
        Some(Standing {
            along,
            across,
            raised: row.map_or(0.0, |r| across - r.across),
            em: state.size * state.scale * show.unit,
            size: state.size,
            scale: state.scale,
            char_spacing: state.char_spacing,
            word_spacing: state.word_spacing,
            font: String::from_utf8_lossy(&state.font.as_ref()?.0).into_owned(),
            dir: par.dir,
            linear: back,
            inverse: back.invert()?,
        })
    }
}

/// Where an operator of the paragraph starts, and the state it shows text in.
struct Standing {
    along: f64,
    across: f64,
    /// Its baseline above the one of its row.
    raised: f64,
    /// Points per em.
    em: f64,
    size: f64,
    scale: f64,
    char_spacing: f64,
    word_spacing: f64,
    font: String,
    dir: (f64, f64),
    linear: super::Matrix,
    inverse: super::Matrix,
}

impl Standing {
    /// A step along and across the baseline, in its text space.
    fn inward(&self, along: f64, across: f64) -> Option<Move> {
        if along == 0.0 && across == 0.0 {
            return Some((0.0, 0.0));
        }
        let (x, y) = self.inverse.apply(along * self.dir.0 - across * self.dir.1, along * self.dir.1 + across * self.dir.0);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }

    /// A step in its text space along and across the baseline.
    fn outward(&self, by: Move) -> Move {
        to_frame(self.dir, self.linear.apply(by.0, by.1))
    }
}
