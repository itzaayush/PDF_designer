//! A paragraph as the page draws it: every glyph, where it stands, and the characters of the
//! paragraph's text it shows.

use std::ops::Range;

use super::super::interp::{Carry, Pen, Shown, Ts, direction, interpret, to_frame};
use super::super::letters::RunFont;
use super::super::{Dict, Document, EditError, HashMap, Matrix, Object, Op, TextBlock, TextLine};

/// A glyph as it is drawn.
pub(super) struct Glyph {
    /// Its operator, an index into [`Paragraph::shows`].
    pub(super) show: usize,
    pub(super) code: Vec<u8>,
    /// Where it starts in its operator and how far it moves the pen, in text space.
    pub(super) at: f64,
    pub(super) advance: f64,
    /// Where it starts and ends along the baseline, in points.
    pub(super) start: f64,
    pub(super) end: f64,
}

/// An operator that shows text of the paragraph.
pub(super) struct Show {
    /// Its index among the page's operators.
    pub(super) op: usize,
    /// The [`TextLine`] it belongs to.
    pub(super) line: usize,
    pub(super) state: Ts,
    pub(super) tm: Matrix,
    /// Points along the baseline per unit of text space.
    pub(super) unit: f64,
    pub(super) glyphs: Range<usize>,
    /// The `BDC` whose `/ActualText` says what it reads as.
    pub(super) span: Option<usize>,
}

impl Show {
    pub(super) fn font(&self) -> Option<RunFont> {
        let (name, m) = self.state.font.as_ref()?;
        let base_font = m.stands_in_for.clone().unwrap_or_else(|| m.base_font.clone());
        Some(RunFont { resource: String::from_utf8_lossy(name).into_owned(), base_font, bold: m.bold, italic: m.italic })
    }
}

/// The least of the text that can stay or go on its own: a character and its glyph, a ligature,
/// a gap read as a space, or a whole word of a script whose letters change with their neighbours.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cluster {
    /// The characters it is in [`Paragraph::text`].
    pub(super) text: Range<usize>,
    /// Its glyphs; none for a gap.
    pub(super) glyphs: Range<usize>,
    pub(super) row: usize,
    /// Where it starts and ends along the baseline, in points.
    pub(super) start: f64,
    pub(super) end: f64,
    pub(super) blank: bool,
}

/// A row of the paragraph as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub(super) clusters: Range<usize>,
    /// The offset of its baseline across the direction of the text, in points.
    pub(super) across: f64,
    /// Its text from the first to the last glyph that isn't a space.
    pub(super) start: f64,
    pub(super) end: f64,
    /// The size of its largest text, in points.
    pub(super) size: f64,
}

pub(super) struct Paragraph {
    /// The block's `editor_text`.
    pub(super) text: Vec<char>,
    pub(super) glyphs: Vec<Glyph>,
    pub(super) shows: Vec<Show>,
    pub(super) clusters: Vec<Cluster>,
    pub(super) rows: Vec<Row>,
    /// The unit direction of its baselines, in user space.
    pub(super) dir: (f64, f64),
}

/// A character of a line as drawn, and the glyphs that show it (none for a gap).
struct Drawn {
    ch: char,
    glyphs: Range<usize>,
}

/// Letters whose shape depends on their neighbours: a word of them stays or goes whole.
pub(super) fn joins(c: char) -> bool {
    matches!(u32::from(c), 0x0900..=0x0D7F)
}

/// What rows here are not set in: text right to left, without spaces between words, or with marks of its own.
fn unsupported(c: char) -> bool {
    let code = u32::from(c);
    crate::bidi::is_rtl(c)
        || matches!(code, 0x0300..=0x036F | 0x0590..=0x08FF | 0x0E00..=0x0FFF | 0x1780..=0x17FF | 0x200B | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069)
}

impl Paragraph {
    /// Reads paragraph `block` of the page whose joined operators are `ops`. `None` when it is drawn in a way that
    /// can't be edited in place: hidden or clipping text, a script or direction this does not set.
    pub(super) fn read(doc: &Document, ops: &[Op], resources: &Dict, lines: &[TextLine], block: &TextBlock) -> Result<Option<Self>, EditError> {
        let text: Vec<char> = block.editor_text.chars().collect();
        if text.iter().any(|c| unsupported(*c)) || block.rows.is_empty() {
            return Ok(None);
        }
        let properties = resources.get(b"Properties").and_then(|o| doc.dict(o)).unwrap_or_default();
        let read = |names: Option<&Dict>| interpret(doc, ops, resources, &mut HashMap::new(), &mut Carry::new(), None, names);
        let runs = read(Some(&properties))?;
        // Text that `/ActualText` replaces is one run there: its operators are read apart.
        let apart = if runs.iter().any(|s| s.actual_text) { read(None)? } else { Vec::new() };
        let by_op = |runs: Vec<Shown>| runs.into_iter().map(|s| (s.op, s)).collect::<HashMap<usize, Shown>>();
        let par = Paragraph { text, glyphs: Vec::new(), shows: Vec::new(), clusters: Vec::new(), rows: Vec::new(), dir: (1.0, 0.0) };
        let mut reader = Reader { ops, runs: by_op(runs), apart: by_op(apart), par };
        let mut starts = block.spans.iter().map(|(range, line)| (block.editor_text.get(..range.start).map_or(0, |t| t.chars().count()), *line));
        for (index, row) in block.rows.iter().enumerate() {
            let from = reader.par.clusters.len();
            for line in row {
                let Some((start, source)) = starts.next().filter(|(_, source)| source == line) else { return Ok(None) };
                let Some(text) = lines.get(source) else { return Ok(None) };
                if reader.line(index, start, source, text).is_none() {
                    return Ok(None);
                }
            }
            if reader.row(from).is_none() {
                return Ok(None);
            }
        }
        Ok(Some(reader.par))
    }

    /// The operator `cluster` is drawn by; none for a gap.
    pub(super) fn show_of(&self, cluster: &Cluster) -> Option<usize> {
        self.glyphs.get(cluster.glyphs.start).filter(|_| !cluster.glyphs.is_empty()).map(|g| g.show)
    }
}

struct Reader<'a> {
    ops: &'a [Op],
    /// The page's runs by operator: with `/ActualText` read, and as drawn.
    runs: HashMap<usize, Shown>,
    apart: HashMap<usize, Shown>,
    par: Paragraph,
}

impl Reader<'_> {
    /// Adds the glyphs of operator `op`, and says what each reads as.
    fn show(&mut self, op: usize, line: usize, span: Option<usize>) -> Option<Vec<Option<String>>> {
        let s = if span.is_some() { self.apart.get(&op) } else { self.runs.get(&op) }?;
        let ts = &s.state;
        let trm = s.tm.then(&ts.ctm);
        let dir = direction(&trm);
        let unit = trm.0[0].hypot(trm.0[1]);
        // Mirrored text, and text that runs against its own direction, is left to the other way of editing.
        let upright = to_frame(dir, (trm.0[2], trm.0[3])).1 > 1e-9;
        let sized = ts.size > 1e-9 && ts.scale > 1e-9 && unit > 1e-9 && unit.is_finite();
        if ts.vertical.is_some() || !(0..=2).contains(&ts.render_mode) || !sized || !upright {
            return None;
        }
        if self.par.shows.is_empty() {
            self.par.dir = dir;
        } else if (dir.0 - self.par.dir.0).abs() > 1e-3 || (dir.1 - self.par.dir.1).abs() > 1e-3 {
            return None;
        }
        let (origin, _) = to_frame(self.par.dir, trm.apply(0.0, 0.0));
        let (show, first) = (self.par.shows.len(), self.par.glyphs.len());
        let (_, m) = ts.font.as_ref()?;
        let operator = self.ops.get(op)?;
        let one;
        let pieces: &[Object] = if operator.is("TJ") {
            operator.operands.last()?.as_array()?
        } else {
            one = [operator.operands.last()?.clone()];
            &one
        };
        let mut texts = Vec::new();
        let mut x = 0.0;
        for piece in pieces {
            if let Object::String(string) = piece {
                let mut at = 0;
                for (code, len) in m.codes(&string.bytes) {
                    let width = m.width(code) * ts.size * ts.scale;
                    let spacing = ts.char_spacing + if m.is_space(code, len) { ts.word_spacing } else { 0.0 };
                    let advance = width + spacing * ts.scale;
                    let bytes = string.bytes.get(at..at + len)?.to_vec();
                    let start = origin + x * unit;
                    self.par.glyphs.push(Glyph { show, code: bytes, at: x, advance, start, end: start + width * unit });
                    texts.push(m.text_of(code).map(std::borrow::Cow::into_owned));
                    (at, x) = (at + len, x + advance);
                }
            } else if let Some(n) = piece.as_f64() {
                x -= n / 1000.0 * ts.size * ts.scale;
            }
        }
        let glyphs = first..self.par.glyphs.len();
        self.par.shows.push(Show { op, line, state: ts.clone(), tm: s.tm, unit, glyphs, span });
        Some(texts)
    }

    /// Reads line `source` of row `row`, whose text starts at character `start` of the paragraph.
    fn line(&mut self, row: usize, start: usize, source: usize, line: &TextLine) -> Option<()> {
        let mut drawn: Vec<Drawn> = Vec::new();
        let mut pen: Option<Pen> = None;
        for op in &line.ops {
            let Some(run) = self.runs.get(op) else { continue };
            // As the lines of a page are read: a wide enough step between two runs is a space.
            let gap = pen.map(|pen| pen.continues(run, 0.0).1 - run.tracking);
            let spaced = gap.is_some_and(|gap| gap > line.size * run.state.scale.abs() * 0.2);
            if spaced && drawn.last().is_none_or(|d| d.ch != ' ') && !run.text.starts_with(' ') {
                let at = self.par.glyphs.len();
                drawn.push(Drawn { ch: ' ', glyphs: at..at });
            }
            pen = Some(Pen::after(run));
            let text: Vec<char> = run.text.chars().collect();
            let from = self.par.glyphs.len();
            if run.actual_text {
                let shown: Vec<usize> = std::iter::once(*op).chain(run.extra_ops.iter().copied()).filter(|op| self.apart.contains_key(op)).collect();
                let open = run.extra_ops.len().checked_sub(2).and_then(|i| run.extra_ops.get(i)).copied()?;
                let mut texts = Vec::new();
                for op in shown {
                    texts.extend(self.show(op, source, Some(open))?);
                }
                let glyphs = from..self.par.glyphs.len();
                match characters(&text, &texts, from) {
                    Some(each) => drawn.extend(each),
                    None => drawn.extend(text.into_iter().map(|ch| Drawn { ch, glyphs: glyphs.clone() })),
                }
            } else {
                let texts = self.show(*op, source, None)?;
                drawn.extend(characters(&text, &texts, from)?);
            }
        }
        let logical: Vec<char> = line.text.chars().collect();
        let found = clusters(&drawn, &logical)?;
        self.par.clusters.extend(found.into_iter().map(|(text, glyphs)| Cluster {
            text: start + text.start..start + text.end,
            glyphs,
            row,
            start: 0.0,
            end: 0.0,
            blank: false,
        }));
        Some(())
    }

    /// Completes a row, whose clusters start at `from`.
    fn row(&mut self, from: usize) -> Option<()> {
        let par = &mut self.par;
        // A space between two runs that no operator draws.
        let mut found: Vec<Cluster> = Vec::new();
        for cluster in par.clusters.split_off(from) {
            if let Some(last) = found.last()
                && last.text.end < cluster.text.start
            {
                let at = cluster.glyphs.start;
                found.push(Cluster { text: last.text.end..cluster.text.start, glyphs: at..at, ..cluster.clone() });
            }
            found.push(cluster);
        }
        // A glyph without text goes with the one before it, or behind a gap with the one after it.
        let ends: Vec<usize> = found.iter().skip(1).map(|c| c.glyphs.start).chain([par.glyphs.len()]).collect();
        for (cluster, end) in found.iter_mut().zip(ends) {
            if !cluster.glyphs.is_empty() {
                cluster.glyphs.end = cluster.glyphs.end.max(end);
            }
        }
        let mut next = found.first().map_or(par.glyphs.len(), |c| c.glyphs.start);
        for cluster in found.iter_mut().filter(|c| !c.glyphs.is_empty()) {
            cluster.glyphs.start = cluster.glyphs.start.min(next);
            next = cluster.glyphs.end;
        }
        if let Some(last) = found.iter_mut().rfind(|c| !c.glyphs.is_empty()) {
            last.glyphs.end = par.glyphs.len();
        }
        for cluster in &mut found {
            cluster.blank = par.text.get(cluster.text.clone())?.iter().all(|c| c.is_whitespace());
            if let Some(glyphs) = par.glyphs.get(cluster.glyphs.clone()).filter(|g| !g.is_empty()) {
                cluster.start = glyphs.iter().map(|g| g.start).fold(f64::INFINITY, f64::min);
                cluster.end = glyphs.iter().map(|g| g.end).fold(f64::NEG_INFINITY, f64::max);
            }
        }
        for i in 0..found.len() {
            if found.get(i)?.glyphs.is_empty() {
                let before = i.checked_sub(1).and_then(|i| found.get(i)).map(|c| c.end);
                let after = found.iter().skip(i + 1).find(|c| !c.glyphs.is_empty()).map(|c| c.start);
                let cluster = found.get_mut(i)?;
                cluster.start = before.or(after)?;
                cluster.end = after.or(before)?.max(cluster.start);
            }
        }
        let ink = || found.iter().filter(|c| !c.blank);
        let (start, end) = (ink().next()?.start, ink().map(|c| c.end).fold(f64::NEG_INFINITY, f64::max));
        let mut largest: Option<(f64, f64)> = None;
        for show in ink().filter_map(|c| par.show_of(c)).filter_map(|s| par.shows.get(s)) {
            let trm = show.tm.then(&show.state.ctm);
            let size = trm.0[2].hypot(trm.0[3]) * show.state.size;
            if largest.is_none_or(|(known, _)| size > known + 0.01) {
                largest = Some((size, to_frame(par.dir, trm.apply(0.0, 0.0)).1));
            }
        }
        let (size, across) = largest?;
        if ![start, end, size, across].iter().all(|v| v.is_finite()) {
            return None;
        }
        par.clusters.extend(found);
        par.rows.push(Row { clusters: from..par.clusters.len(), across, start, end, size });
        Some(())
    }
}

/// Which glyphs, numbered from `first`, show each character of `text`, given what each glyph reads
/// as. A space none of them shows is a gap. `None` when they don't add up to the text.
fn characters(text: &[char], glyphs: &[Option<String>], first: usize) -> Option<Vec<Drawn>> {
    let mut drawn: Vec<Drawn> = Vec::with_capacity(text.len());
    let mut rest = text;
    for (i, shown) in glyphs.iter().enumerate() {
        let shown: Vec<char> = shown.as_deref().unwrap_or_default().chars().collect();
        if shown.is_empty() {
            continue;
        }
        let own = first + i..first + i + 1;
        let mut letters = shown.as_slice();
        if !rest.starts_with(letters) {
            if let Some(after) = rest.strip_prefix(&[' ']).filter(|after| after.starts_with(letters)) {
                drawn.push(Drawn { ch: ' ', glyphs: own.start..own.start });
                rest = after;
            } else {
                // The gap before it was read as this space already.
                letters = letters.strip_prefix(&[' ']).filter(|after| rest.starts_with(after))?;
                drawn.last_mut().filter(|d| d.ch == ' ' && d.glyphs.is_empty())?.glyphs = own.clone();
            }
        }
        drawn.extend(letters.iter().map(|ch| Drawn { ch: *ch, glyphs: own.clone() }));
        rest = rest.get(letters.len()..)?;
    }
    if let Some(after) = rest.strip_prefix(&[' ']) {
        let at = first + glyphs.len();
        drawn.push(Drawn { ch: ' ', glyphs: at..at });
        rest = after;
    }
    rest.is_empty().then_some(drawn)
}

/// The clusters of a line, as characters of it and their glyphs: the characters `drawn`, which read
/// as `logical` (the same words, their letters maybe in another order).
fn clusters(drawn: &[Drawn], logical: &[char]) -> Option<Vec<(Range<usize>, Range<usize>)>> {
    if drawn.len() != logical.len() {
        return None;
    }
    let mut out: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    // Characters that share their glyphs are one cluster.
    let mut add = |text: Range<usize>, glyphs: Range<usize>| match out.last_mut() {
        Some((last, shown)) if !glyphs.is_empty() && *shown == glyphs => last.end = text.end,
        _ => out.push((text, glyphs)),
    };
    let mut at = 0;
    while let Some(first) = drawn.get(at) {
        if first.ch.is_whitespace() {
            if logical.get(at) != Some(&first.ch) {
                return None;
            }
            add(at..at + 1, first.glyphs.clone());
            at += 1;
            continue;
        }
        let word = drawn.get(at..)?;
        let len = word.iter().position(|d| d.ch.is_whitespace()).unwrap_or(word.len());
        let (word, reads) = (word.get(..len)?, logical.get(at..at + len)?);
        if reads.iter().any(|c| c.is_whitespace()) {
            return None;
        }
        if word.iter().zip(reads).any(|(d, c)| d.ch != *c) || reads.iter().any(|c| joins(*c)) {
            add(at..at + len, word.iter().map(|d| d.glyphs.start).min()?..word.iter().map(|d| d.glyphs.end).max()?);
        } else {
            word.iter().enumerate().for_each(|(i, d)| add(at + i..at + i + 1, d.glyphs.clone()));
        }
        at += len;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, glyphs: &[&str]) -> Option<Vec<(char, Range<usize>)>> {
        let glyphs: Vec<Option<String>> = glyphs.iter().map(|g| (!g.is_empty()).then(|| (*g).to_owned())).collect();
        characters(&text.chars().collect::<Vec<_>>(), &glyphs, 10).map(|drawn| drawn.into_iter().map(|d| (d.ch, d.glyphs)).collect())
    }

    #[test]
    fn every_character_finds_its_glyph() {
        // A ligature shows two characters, a gap none; a glyph without text is passed over.
        assert_eq!(read("fi a", &["fi", "", "a"]), Some(vec![('f', 10..11), ('i', 10..11), (' ', 12..12), ('a', 12..13)]));
        // The space glyph after a gap that was read as a space is that space.
        assert_eq!(read("a b", &["a", " ", "b"]), Some(vec![('a', 10..11), (' ', 11..12), ('b', 12..13)]));
        assert_eq!(read("a ", &["a"]), Some(vec![('a', 10..11), (' ', 11..11)]));
        assert_eq!(read("ab", &["a"]), None);
        assert_eq!(read("ab", &["a", "c"]), None);
    }

    #[test]
    fn a_word_whose_letters_depend_on_each_other_is_one_cluster() {
        let drawn = |text: &str| text.chars().enumerate().map(|(i, ch)| Drawn { ch, glyphs: i..i + 1 }).collect::<Vec<_>>();
        let of = |drawn: &[Drawn], logical: &str| clusters(drawn, &logical.chars().collect::<Vec<_>>());
        assert_eq!(of(&drawn("ab c"), "ab c"), Some(vec![(0..1, 0..1), (1..2, 1..2), (2..3, 2..3), (3..4, 3..4)]));
        // Drawn before its consonant, read after it.
        assert_eq!(of(&drawn("ab \u{093f}\u{0915}"), "ab \u{0915}\u{093f}"), Some(vec![(0..1, 0..1), (1..2, 1..2), (2..3, 2..3), (3..5, 3..5)]));
        assert_eq!(of(&drawn("ab c"), "ab  c"), None);
        // Text that stands for glyphs as a whole stays whole, its spaces too.
        let whole: Vec<Drawn> = "a b".chars().map(|ch| Drawn { ch, glyphs: 0..2 }).collect();
        assert_eq!(of(&whole, "a b"), Some(vec![(0..3, 0..2)]));
    }
}
