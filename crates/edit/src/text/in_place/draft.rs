//! A draft as it will look once it is written. It is set by the code that writes it ([`super::edit`]), so the rows,
//! places and fonts shown while a paragraph is typed in are the ones the page gets.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use super::super::blocks::BlockStyle;
use super::super::interp::to_frame;
use super::super::{Document, EditError, HashMap, Object};
use super::flow::{Item, Layout, Typed};
use super::scene::{Box4, NOTHING, join};
use super::{Draft, Reading, Source, characters, marks, read, write};
use crate::text::letters::{FaceProgram, Place};

/// The font a piece of a draft is drawn in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftFont {
    /// A font of the page whose program an editor can read, by its resource name.
    Page(String),
    /// One of [`DraftLetters::faces`].
    Face(usize),
}

/// A complete font, or one of another page, that letters of a draft are drawn in.
#[derive(Clone)]
pub struct DraftFace {
    /// Tells it from every other font, also those of other documents.
    pub key: String,
    pub(crate) program: FaceProgram,
}

impl DraftFace {
    /// Its font file.
    pub fn bytes(&self) -> &[u8] {
        self.program.get()
    }
}

impl std::fmt::Debug for DraftFace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.key)
    }
}

impl PartialEq for DraftFace {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

/// Characters of a draft that are drawn together: a letter, a ligature, a space, or a word whose letters join.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftPiece {
    /// Which characters of the draft it is.
    pub chars: Range<usize>,
    /// The run of the page whose size, colour and weight it has: an index into [`crate::text_lines`].
    pub line: usize,
    /// Where it starts along the baseline and how far it goes, in points.
    pub start: f64,
    pub width: f64,
    /// How far it stands above the baseline of its row, in points.
    pub raised: f64,
    /// How wide its letters are drawn, over what their font says: 1 as they are.
    pub scale: f64,
    pub font: DraftFont,
    /// The code it has in that font, when that is one of the document's and draws it as one glyph. Only the code tells which
    /// glyph the page has there: the font can mean something else by it, and nothing by a ligature.
    pub code: Option<u32>,
    /// It shows nothing: spaces.
    pub blank: bool,
}

/// A row of a draft.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftRow {
    /// The characters in it, the break it ends in included. The rows' together are the draft.
    pub chars: Range<usize>,
    /// Its pieces, in order.
    pub pieces: Range<usize>,
    /// Where its baseline is across the text.
    pub baseline: f64,
    /// Where its text starts and ends along the baseline, without the spaces around it.
    pub start: f64,
    pub end: f64,
    /// It ends in a line break of the draft; the others only wrap.
    pub broken: bool,
}

/// Every character of a draft where the saved page will have it. Places are along and across the baselines: for upright
/// text x and y of user space.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftLetters {
    /// The direction of the baselines, a unit vector in user space.
    pub direction: [f64; 2],
    pub rows: Vec<DraftRow>,
    pub pieces: Vec<DraftPiece>,
    /// The fonts letters of this paragraph are drawn in besides the page's own. A later draft adds to them.
    pub faces: Vec<DraftFace>,
    /// How far what is below the paragraph moves down for it, in points, and which paragraphs of the page that is.
    pub pushed: f64,
    pub moved: Vec<usize>,
    /// The page has no room for it: writing it is refused.
    pub no_room: bool,
    /// What the page looks like beneath the text: another number means something else of it changed, a paragraph below
    /// that moves or an underline that follows its word. 0 when only the text did.
    pub beneath: u64,
}

impl DraftLetters {
    /// A box along and across the baselines, in user space.
    fn user_box(&self, [a0, b0, a1, b1]: Box4) -> [f64; 4] {
        let [dx, dy] = self.direction;
        let corners = [(a0, b0), (a1, b0), (a1, b1), (a0, b1)].map(|(a, b)| (a * dx - b * dy, a * dy + b * dx));
        corners.into_iter().fold(NOTHING, |all, (x, y)| join(all, [x, y, x, y]))
    }
}

/// How the letters of an operator stand: how far above the baseline of their row, and how far below and above it their
/// font reaches.
#[derive(Clone, Copy, Default)]
struct Stands {
    raised: f64,
    /// Points per em across the baseline.
    em: f64,
    /// The heights of its font, in ems: how far up, and down (negative).
    ascent: f64,
    descent: f64,
}

impl Reading {
    /// Where `draft` goes as the text of the paragraph, and the box around it in user space. `None`: it would be written
    /// the other way.
    pub(crate) fn draft(&self, doc: &Document, of: Source<'_>, draft: &str) -> Result<Option<(DraftLetters, Option<[f64; 4]>)>, EditError> {
        let chars = characters(draft);
        let changed = chars != self.par.text;
        let changeable = || self.par.shows.iter().all(|show| write::changeable(&self.ops, &self.stands, show.op));
        if chars.len() != draft.chars().count() || (changed && (self.covered || !changeable())) {
            return Ok(None);
        }
        self.prepared.get_or_init(|| self.prepare());
        let Some((text, layout)) = self.set(of.lines, &chars, (&BlockStyle::default(), &[]))? else { return Ok(None) };
        let (dx, dy) = self.par.dir;
        let mut out = DraftLetters {
            direction: [dx, dy],
            rows: Vec::new(),
            pieces: Vec::new(),
            faces: Vec::new(),
            pushed: 0.0,
            moved: Vec::new(),
            no_room: false,
            beneath: 0,
        };
        let area = self.place(&text, &layout, &chars, &mut out);
        self.surroundings(doc, of, (&text.items, &layout), &mut out);
        out.faces = self.letters.faces();
        let around = (area[0] <= area[2]).then(|| out.user_box(area));
        Ok(Some((out, around)))
    }

    /// Looks for the letters people type in each font of the paragraph. The first one typed then doesn't wait for an
    /// installed font to be read, and an editor can have the font ready to draw.
    fn prepare(&self) {
        let mut fonts: Vec<crate::text::RunFont> = Vec::new();
        for font in self.par.shows.iter().filter_map(read::Show::font) {
            if !fonts.contains(&font) {
                fonts.push(font);
            }
        }
        let joins = self.par.text.iter().find(|c| read::joins(**c));
        for font in &fonts {
            ('a'..='z').chain('A'..='Z').chain('0'..='9').for_each(|c| drop(self.letters.letter(font, c)));
            if let Some(letter) = joins {
                self.letters.shaper(font, &letter.to_string());
            }
        }
    }

    /// Puts the pieces of `text` into `out`, and returns the box around them.
    fn place(&self, text: &Draft, layout: &Layout, chars: &[char], out: &mut DraftLetters) -> Box4 {
        let stands = self.stands_of_shows();
        let mut area = NOTHING;
        let mut from = 0;
        for (n, row) in layout.rows.iter().enumerate() {
            let to = layout.rows.get(n + 1).and_then(|next| text.chars.get(next.items.start)).map_or(chars.len(), |c| c.start);
            let first = out.pieces.len();
            let mut inked = (first, area);
            for i in row.items.clone() {
                let (Some(item), Some(chars), Some(place)) = (text.items.get(i), text.chars.get(i), layout.places.get(i).copied().flatten()) else {
                    continue;
                };
                let Some((mut piece, stand)) = self.piece(item, &stands).filter(|_| !chars.is_empty()) else { continue };
                piece.chars = chars.clone();
                piece.start = place.start;
                let across = row.across + stand.raised;
                area = join(area, [place.start, across + stand.descent * stand.em, place.start + piece.width, across + stand.ascent * stand.em]);
                if !piece.blank {
                    inked = (out.pieces.len() + 1, area);
                }
                out.pieces.push(piece);
            }
            // The spaces a row ends in show nothing.
            area = inked.1;
            // A gap reaches to what follows it.
            for i in first + 1..out.pieces.len() {
                let start = out.pieces.get(i).map_or(0.0, |p| p.start);
                if let Some(before) = out.pieces.get_mut(i - 1).filter(|p| p.blank) {
                    before.width = (start - before.start).max(0.0);
                }
            }
            let broken = from < to && chars.get(to - 1) == Some(&'\n');
            out.rows.push(DraftRow {
                chars: from..to,
                pieces: first..out.pieces.len(),
                baseline: row.across,
                start: row.start,
                end: row.end,
                broken,
            });
            from = to;
        }
        // The empty row after a break at the end, or of an empty draft: nothing of it is written.
        if out.rows.last().is_none_or(|row| row.broken) {
            let source = self.par.rows.first();
            let start = source.map_or(self.setting.left, |r| r.start);
            let baseline = out.rows.last().map_or(source.map_or(0.0, |r| r.across), |row| row.baseline - self.setting.lead - self.setting.apart);
            let end = out.pieces.len();
            out.rows.push(DraftRow { chars: chars.len()..chars.len(), pieces: end..end, baseline, start, end: start, broken: false });
        }
        area
    }

    fn stands_of_shows(&self) -> Vec<Stands> {
        let par = &self.par;
        let mut rows = vec![None; par.shows.len()];
        for cluster in &par.clusters {
            if let Some(slot @ None) = par.show_of(cluster).and_then(|s| rows.get_mut(s)) {
                *slot = par.rows.get(cluster.row).map(|r| r.across);
            }
        }
        let stand = |(show, row): (&read::Show, Option<f64>)| {
            let trm = show.tm.then(&show.state.ctm);
            let across = to_frame(par.dir, trm.apply(0.0, show.state.rise)).1;
            let (ascent, descent) = show.state.font.as_ref().map_or((0.0, 0.0), |(_, m)| (m.ascent, m.descent));
            let em = to_frame(par.dir, (trm.0[2], trm.0[3])).1 * show.state.size;
            Stands { raised: row.map_or(0.0, |row| across - row), em, ascent, descent }
        };
        par.shows.iter().zip(rows).map(stand).collect()
    }

    /// The piece `item` is, but for its place, and how its letters stand.
    fn piece(&self, item: &Item, stands: &[Stands]) -> Option<(DraftPiece, Stands)> {
        let par = &self.par;
        let number = |code: &[u8]| code.iter().fold(0, |number, byte| (number << 8) | u32::from(*byte));
        let typed = |t: &Typed| {
            let show = par.shows.get(t.show)?;
            let font = par.shows.get(t.face)?.font()?;
            let mut stand = stands.get(t.show).copied()?;
            let place = t.glyphs.first().map(|g| &g.place);
            if let Some((ascent, descent)) = place.and_then(|place| self.letters.heights(place)) {
                (stand.ascent, stand.descent) = (ascent, descent);
            }
            let font = place.map_or_else(|| self.letters.shown_in(&font.resource, &font), |place| self.letters.shown_at(place, &font));
            let code = match (&t.glyphs[..], &font) {
                ([glyph], DraftFont::Page(shown)) => match &glyph.place {
                    Place::Page(name, code) if name == shown => Some(number(code)),
                    _ => None,
                },
                _ => None,
            };
            let width = if t.blank { t.advance } else { t.width };
            Some((
                DraftPiece {
                    chars: 0..0,
                    line: show.line,
                    start: 0.0,
                    width,
                    raised: stand.raised,
                    scale: show.state.scale,
                    font,
                    code,
                    blank: t.blank,
                },
                stand,
            ))
        };
        match item {
            Item::Typed(t) => typed(t),
            Item::Soft { space: Some(t), .. } => typed(t).map(|(piece, stand)| (DraftPiece { width: 0.0, ..piece }, stand)),
            Item::Soft { row, space: None } => {
                let first = par.rows.get(*row)?.clusters.start;
                let show =
                    par.clusters.iter().skip(first).find_map(|c| par.show_of(c)).or_else(|| par.clusters.iter().find_map(|c| par.show_of(c)))?;
                self.piece(
                    &Item::Typed(Typed { text: String::new(), show, face: show, glyphs: Vec::new(), advance: 0.0, width: 0.0, blank: true }),
                    stands,
                )
            }
            Item::Hard { .. } => None,
            Item::Kept(c) => {
                let cluster = par.clusters.get(*c)?;
                // A gap has no letters: it is like the text before it.
                let near =
                    || par.clusters.get(..*c).unwrap_or_default().iter().rev().chain(par.clusters.iter().skip(*c)).find_map(|c| par.show_of(c));
                let s = par.show_of(cluster).or_else(near)?;
                let (show, stand) = (par.shows.get(s)?, stands.get(s).copied()?);
                let font = show.font()?;
                let text = par.text.get(cluster.text.clone())?;
                // Letters that join are shaped by the complete font, as the ones typed are.
                let whole = || self.letters.shaper(&font, &text.iter().collect::<String>()).map(|shaper| DraftFont::Face(shaper.program));
                let shown =
                    text.iter().any(|c| read::joins(*c)).then(whole).flatten().unwrap_or_else(|| self.letters.shown_in(&font.resource, &font));
                let width = cluster.end - cluster.start;
                let code = match par.glyphs.get(cluster.glyphs.clone()) {
                    Some([glyph]) if matches!(shown, DraftFont::Page(_)) => Some(number(&glyph.code)),
                    _ => None,
                };
                Some((
                    DraftPiece {
                        chars: 0..0,
                        line: show.line,
                        start: 0.0,
                        width,
                        raised: stand.raised,
                        scale: show.state.scale,
                        font: shown,
                        code,
                        blank: cluster.blank,
                    },
                    stand,
                ))
            }
        }
    }

    /// What of the page around the text changes with it.
    fn surroundings(&self, doc: &Document, of: Source<'_>, (items, layout): (&[Item], &Layout), out: &mut DraftLetters) {
        let around = self.around(of);
        let mut changes = Vec::new();
        let hundredths = |v: f64| (v * 100.0).round() as i64;
        match self.shift(&around, layout) {
            None => out.no_room = true,
            Some(Some(shift)) if shift.moves() => {
                changes.extend([1, hundredths(shift.down)]);
                (out.pushed, out.moved) = (shift.down, shift.blocks.into_iter().collect());
            }
            Some(_) => {}
        }
        let follow = marks::Follow { around: &around, items, layout };
        for (k, stretches) in follow.moved(&self.own) {
            changes.extend([2, k as i64]);
            changes.extend(stretches.iter().flatten().map(|v| hundredths(*v)));
        }
        let notes: HashMap<usize, _> = follow.notes(doc, &self.notes);
        let mut notes: Vec<_> = notes.into_iter().collect();
        notes.sort_by_key(|(n, _)| *n);
        for (n, dict) in notes {
            changes.extend([3, n as i64]);
            for key in [b"Rect".as_slice(), b"QuadPoints"] {
                let list = dict.get(key).and_then(Object::as_array);
                changes.extend(list.into_iter().flatten().filter_map(Object::as_f64).map(hundredths));
            }
        }
        if !changes.is_empty() {
            let mut hasher = DefaultHasher::new();
            changes.hash(&mut hasher);
            out.beneath = hasher.finish().max(1);
        }
    }
}

/// A letter, or a word whose letters join, as a page draws it: its text, where it starts and ends along the baseline and
/// where its baseline is, and its font's resource name.
#[cfg(test)]
pub(crate) type Drawn = (String, [f64; 3], String);

/// What a page shows of paragraph `block`, letter by letter, to hold a draft against.
#[cfg(test)]
pub(crate) fn drawn(doc: &Document, page: usize, block: usize) -> Vec<Drawn> {
    let lines = super::super::text_lines(doc, page).unwrap();
    let blocks = super::super::group_blocks(&lines);
    let reading = Reading::open(doc, page, Source { lines: &lines, blocks: &blocks, block }).unwrap().expect("a paragraph that is edited in place");
    let par = &reading.par;
    let letters = par.clusters.iter().filter(|c| !c.blank);
    letters
        .map(|c| {
            let show = &par.shows[par.show_of(c).unwrap()];
            let across = to_frame(par.dir, show.tm.then(&show.state.ctm).apply(0.0, show.state.rise)).1;
            (par.text[c.text.clone()].iter().collect(), [c.start, c.end, across], show.font().unwrap().resource)
        })
        .collect()
}
