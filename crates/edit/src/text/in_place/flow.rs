//! Setting the rows an edit reaches. A row is set again only when its text changed or text moved
//! into or out of it; from the first row that starts and ends as it did, the rest follow as they
//! were drawn, only lower or higher when rows were added or taken away.

use std::ops::Range;

use super::super::letters::Place;
use super::read::Paragraph;

/// How the rows of a paragraph are set between its edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Align {
    Left,
    Center,
    Right,
    /// Rows that wrap reach both edges: their spaces share the room.
    Justify,
}

/// Where the rows of a paragraph go. Places are in points along the baseline.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Setting {
    pub(super) align: Align,
    /// The edges text is set between.
    pub(super) left: f64,
    pub(super) right: f64,
    /// How much wider than that the room can be, for all the breaks of the paragraph say: a row up to there needs no
    /// other break than it had.
    pub(super) loose: f64,
    /// How far past the edges, into the padding of its cell or room nothing uses, a single row or a long word may go
    /// before it breaks.
    pub(super) spare: f64,
    /// Where a row starts that continues the one above.
    pub(super) body: f64,
    /// Nothing may be printed past it: a column beside this one, a rule, the edge of the page.
    pub(super) wall: f64,
    /// The step from one row to the next.
    pub(super) lead: f64,
    /// What a paragraph started by the edit gets above it, besides the step.
    pub(super) apart: f64,
    /// For each row of the source, whether the break before it was typed. The others only wrapped.
    pub(super) hard: Vec<bool>,
    /// Rows stay as they are, however long the changed one gets.
    pub(super) one_line: bool,
}

/// One glyph of typed text, in ems from where the text starts.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NewGlyph {
    pub(super) place: Place,
    /// What it reads as.
    pub(super) text: String,
    pub(super) x: f64,
    pub(super) y: f64,
    /// How far its font moves the pen after it.
    pub(super) advance: f64,
}

/// Text the edit adds, no part of which can be broken off: a letter, a space, a shaped word.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Typed {
    pub(super) text: String,
    /// The operator it is drawn in, whose style it takes: an index into [`Paragraph::shows`].
    pub(super) show: usize,
    /// The operator whose font it takes: another one only after a space that has a font of its own.
    pub(super) face: usize,
    /// None for a gap.
    pub(super) glyphs: Vec<NewGlyph>,
    /// How far it moves the pen and how wide it looks, in points.
    pub(super) advance: f64,
    pub(super) width: f64,
    pub(super) blank: bool,
}

/// The text after the edit, piece by piece.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    /// A cluster of the source.
    Kept(usize),
    Typed(Typed),
    /// The break before this row of the source, which only wrapped there, and the space it stands
    /// for where the text goes on in the same row.
    Soft {
        row: usize,
        space: Option<Typed>,
    },
    /// A break that was typed: before this row of the source, or in the edit.
    Hard {
        row: Option<usize>,
    },
}

/// Where a piece of the text goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placed {
    pub(super) row: usize,
    pub(super) start: f64,
}

/// A row after the edit.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NewRow {
    /// Its pieces of the text, the break it ends in included. The rows' together are all there are.
    pub(super) items: Range<usize>,
    pub(super) across: f64,
    /// Its text from the first to the last glyph that isn't a space.
    pub(super) start: f64,
    pub(super) end: f64,
    /// The source row it is, when none of its text changed.
    pub(super) source: Option<usize>,
    /// It continues the row above.
    pub(super) wrapped: bool,
    /// The break before it is not one the source had.
    pub(super) fresh: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Layout {
    /// The place of each item; none for a break that shows nothing.
    pub(super) places: Vec<Option<Placed>>,
    pub(super) rows: Vec<NewRow>,
}

/// A change of a row's width that is no reason to break it elsewhere, as a part of its width.
const SMALL_CHANGE: f64 = 0.02;
/// How far past its edge such a row may reach, in sizes of its text.
const OVERHANG: f64 = 0.6;
/// Rounding in the places read from a page, in points.
const CLOSE: f64 = 0.05;

enum End {
    Wrap,
    Hard,
    Text,
}

/// Sets `items`, the text of `par` after an edit.
pub(super) fn set(par: &Paragraph, items: &[Item], setting: &Setting) -> Layout {
    let mut at = vec![None; par.clusters.len()];
    for (i, item) in items.iter().enumerate() {
        if let Item::Kept(c) = item
            && let Some(slot) = at.get_mut(*c)
        {
            *slot = Some(i);
        }
    }
    let ink: Vec<Option<Range<usize>>> = par
        .rows
        .iter()
        .map(|row| {
            let mut ink = row.clusters.clone().filter(|c| par.clusters.get(*c).is_some_and(|c| !c.blank));
            let first = ink.next()?;
            Some(first..ink.next_back().unwrap_or(first) + 1)
        })
        .collect();
    let blank = |c: usize| par.clusters.get(c).is_some_and(|c| c.blank);
    let trails =
        par.rows.iter().skip(1).zip(setting.hard.iter().skip(1)).any(|(row, hard)| !hard && row.clusters.start > 0 && blank(row.clusters.start - 1));
    Flow { par, items, setting, at, ink, breaks: breaks(par, items), spaces: Spaces::of(par, setting.align == Align::Justify), trails }.rows()
}

struct Flow<'a> {
    par: &'a Paragraph,
    items: &'a [Item],
    setting: &'a Setting,
    /// The item each cluster is, when it stays.
    at: Vec<Option<usize>>,
    /// The clusters of each source row from the first to the last that isn't a space.
    ink: Vec<Option<Range<usize>>>,
    /// Whether a row may start at each item.
    breaks: Vec<bool>,
    spaces: Spaces,
    /// Rows that wrap end in the space they wrapped at.
    trails: bool,
}

impl Flow<'_> {
    fn rows(&self) -> Layout {
        let mut out = Layout { places: vec![None; self.items.len()], rows: Vec::new() };
        // The next item, the source row it would be in and whether it continues the row above.
        let (mut i, mut old, mut wrapped) = (0, Some(0), false);
        // The break before it is one the source has, typed or not.
        let mut there = false;
        // The source row the row above ended as.
        let mut above: Option<usize> = None;
        while i < self.items.len() {
            let starts = self.starts(i);
            old = starts.or(old);
            let step = match (old, above) {
                _ if out.rows.is_empty() => 0.0,
                // The step the page has between these two rows.
                (Some(r), Some(a)) if r == a + 1 && wrapped => self.across(a) - self.across(r),
                (Some(r), _) if r > 0 && !wrapped && (self.hard(r) || there) => self.across(r - 1) - self.across(r),
                _ if wrapped => self.setting.lead,
                _ => self.setting.lead + self.setting.apart,
            };
            let across = out.rows.last().map_or_else(|| self.across(0), |row| row.across - step);
            let fresh = !out.rows.is_empty() && old.is_none_or(|r| wrapped == self.hard(r) || (wrapped && above.is_none_or(|a| a + 1 != r)));
            if let Some(r) = starts
                && let Some(next) = self.unchanged(r)
                && !self.pulls(r, next)
            {
                there = matches!(self.items.get(next), Some(Item::Hard { .. }));
                let after = next + usize::from(there);
                self.follow(r, i..after, across, (wrapped, fresh), &mut out);
                (i, old, above, wrapped) = (after, Some(r + 1), Some(r), !there);
                continue;
            }
            let (to, end, same) = self.end(i, old, wrapped);
            self.lay(i..to, &end, old, (wrapped, fresh), across, &mut out);
            above = old.filter(|_| same);
            i = to;
            there = matches!(self.items.get(to), Some(Item::Hard { row: Some(_) }));
            (old, wrapped) = match end {
                End::Wrap => (above.map(|r| r + 1), true),
                End::Text => (None, false),
                End::Hard => {
                    i += 1;
                    above = None;
                    (if let Some(Item::Hard { row }) = self.items.get(to) { *row } else { None }, false)
                }
            };
        }
        out
    }

    fn across(&self, row: usize) -> f64 {
        self.par.rows.get(row).map_or(0.0, |r| r.across)
    }

    fn hard(&self, row: usize) -> bool {
        self.setting.hard.get(row).copied().unwrap_or(true)
    }

    /// The source row that item `i` starts, as it did there.
    fn starts(&self, i: usize) -> Option<usize> {
        let Some(Item::Kept(c)) = self.items.get(i) else { return None };
        let row = self.par.clusters.get(*c)?.row;
        let first = self.par.rows.get(row)?.clusters.start;
        (*c == first || self.ink.get(row)?.as_ref()?.start == *c).then_some(row)
    }

    /// Whether item `i` shows nothing.
    fn blank(&self, i: usize) -> bool {
        match self.items.get(i) {
            Some(Item::Kept(c)) => self.par.clusters.get(*c).is_some_and(|c| c.blank),
            Some(Item::Typed(t)) => t.blank,
            Some(Item::Soft { .. } | Item::Hard { .. }) | None => true,
        }
    }

    /// Where the row after source row `r` starts, when `r` is there with all its text and nothing else, and ends in the
    /// break it ended in.
    fn unchanged(&self, r: usize) -> Option<usize> {
        let ink = self.ink.get(r)?.as_ref()?;
        let first = self.at.get(ink.start).copied()??;
        let same = |(k, c): (usize, usize)| self.items.get(first + k) == Some(&Item::Kept(c));
        if !ink.clone().enumerate().all(same) {
            return None;
        }
        let mut i = first + ink.len();
        while matches!(self.items.get(i), Some(Item::Kept(_))) && self.blank(i) {
            i += 1;
        }
        match self.items.get(i) {
            None => (r + 1 == self.par.rows.len()).then_some(i),
            Some(Item::Soft { row, .. }) if *row == r + 1 => Some(i + 1),
            // Read by the caller, which steps over it.
            Some(Item::Hard { row: Some(row) }) if *row == r + 1 => Some(i),
            _ => None,
        }
    }

    /// Whether the word that starts the row after source row `r` changed so that it now fits into `r`.
    /// `next` is the first item of that row.
    fn pulls(&self, r: usize, next: usize) -> bool {
        if self.setting.one_line || self.hard(r + 1) || !matches!(self.setting.align, Align::Left | Align::Justify) {
            return false;
        }
        let Some(row) = self.par.rows.get(r) else { return false };
        let Some(ink) = self.ink.get(r + 1).and_then(Option::as_ref) else { return false };
        let word = ink.clone().filter_map(|c| self.par.clusters.get(c)).take_while(|c| !c.blank).count();
        let kept = (0..word).all(|k| self.items.get(next + k) == Some(&Item::Kept(ink.start + k)));
        let new = (next..self.items.len()).take_while(|i| !self.blank(*i)).last().map(|last| next..last + 1);
        let cluster = |c: usize| self.par.clusters.get(c);
        let (Some(new), Some((a, b))) = (new, cluster(ink.start).zip(cluster((ink.start + word).saturating_sub(1)))) else { return false };
        if kept && new.len() == word {
            return false;
        }
        let room = self.setting.right - (row.start + self.source_width(r)) - self.spaces.typical;
        self.width(new) <= room - CLOSE && b.end - a.start > room
    }

    /// Places source row `r`, which `items` are, as it was, at `across`.
    fn follow(&self, r: usize, items: Range<usize>, across: f64, (wrapped, fresh): (bool, bool), out: &mut Layout) {
        let Some(row) = self.par.rows.get(r) else { return };
        let n = out.rows.len();
        for c in row.clusters.clone() {
            if let Some(cluster) = self.par.clusters.get(c)
                && let Some(slot) = self.at.get(c).copied().flatten().and_then(|i| out.places.get_mut(i))
            {
                *slot = Some(Placed { row: n, start: cluster.start });
            }
        }
        out.rows.push(NewRow { items, across, start: row.start, end: row.end, source: Some(r), wrapped, fresh });
    }

    /// The room for a row, given the source row it is and whether it continues the one above.
    fn room(&self, old: Option<usize>, wrapped: bool) -> f64 {
        let Setting { align, left, right, .. } = self.setting;
        match align {
            Align::Center => {
                let centre = self.centre(old);
                2.0 * (centre - left).min(right - centre)
            }
            Align::Right => right - left,
            _ => right - self.start(old, wrapped),
        }
    }

    /// Where a row set from the left starts.
    fn start(&self, old: Option<usize>, wrapped: bool) -> f64 {
        match old.and_then(|r| Some((self.par.rows.get(r)?, self.par.clusters.get(self.par.rows.get(r)?.clusters.start)?))) {
            // The first row of a stretch keeps the spaces it starts with.
            Some((_, first)) if !wrapped => first.start,
            Some((row, _)) => row.start,
            None if wrapped => self.setting.body,
            None => self.par.rows.first().map_or(self.setting.body, |r| r.start),
        }
    }

    fn centre(&self, old: Option<usize>) -> f64 {
        old.and_then(|r| self.par.rows.get(r)).or(self.par.rows.first()).map_or(0.0, |r| (r.start + r.end) / 2.0)
    }

    /// Where the row that starts at item `i` ends, how, and whether that is where the source row it is ended.
    fn end(&self, i: usize, old: Option<usize>, wrapped: bool) -> (usize, End, bool) {
        let stop = (i..self.items.len()).find(|i| matches!(self.items.get(*i), Some(Item::Hard { .. }))).unwrap_or(self.items.len());
        let last = if stop < self.items.len() { End::Hard } else { End::Text };
        let room = self.room(old, wrapped);
        // The break the source row ended in, when it is still there.
        let same =
            old.and_then(|r| (i..stop).find(|i| matches!(self.items.get(*i), Some(Item::Soft { row, .. }) if *row == r + 1)).map(|b| (r, b + 1)));
        if let Some((r, next)) = same {
            let (new, was) = (self.width(i..next), self.source_width(r));
            let (size, reached) = self.par.rows.get(r).map_or((0.0, 0.0), |r| (r.size, r.end));
            let from_left = matches!(self.setting.align, Align::Left | Align::Justify);
            let small = (new - was).abs() <= new.max(was) * SMALL_CHANGE;
            let slack = match (small, self.setting.align) {
                (false, _) => self.setting.loose,
                (true, Align::Justify) => room * SMALL_CHANGE,
                (true, _) => (room * SMALL_CHANGE).min(size * OVERHANG).max(self.setting.loose),
            };
            let fits =
                new <= room.max(was) + slack + CLOSE && (!from_left || self.start(old, wrapped) + new <= self.setting.wall.max(reached) + CLOSE);
            let word = (next..stop).take_while(|i| !self.blank(*i)).last().map_or(0.0, |last| self.width(next..last + 1));
            let more = new + self.spaces.typical + word <= room - CLOSE;
            if self.setting.one_line || (fits && (!more || (small && !self.pulls_after(r, next, i, room)))) {
                return (next, End::Wrap, true);
            }
        }
        let spare = if self.setting.align == Align::Center { self.setting.spare * 2.0 } else { self.setting.spare };
        let width = self.width(i..stop);
        // The last row takes a small change as those that wrap do.
        let ends = old.filter(|r| r + 1 == self.par.rows.len()).and_then(|r| Some((self.par.rows.get(r)?, self.source_width(r))));
        let small = ends.is_some_and(|(row, was)| {
            (width - was).abs() <= width.max(was) * SMALL_CHANGE
                && width <= room.max(was) + (room * SMALL_CHANGE).min(row.size * OVERHANG)
                && row.end + width - was <= self.setting.wall.max(row.end) + CLOSE
        });
        if self.setting.one_line || small || (self.par.rows.len() == 1 && width <= room + spare) {
            return (stop, last, true);
        }
        match self.fill(i..stop, room, spare) {
            Some(next) => (next, End::Wrap, same.is_some_and(|(_, b)| b == next)),
            None => (stop, last, false),
        }
    }

    /// As [`Flow::pulls`], for a row that changed too: whether the word after its break fits now and did not before.
    fn pulls_after(&self, r: usize, next: usize, i: usize, room: f64) -> bool {
        let kept =
            matches!(self.items.get(next), Some(Item::Kept(c)) if self.ink.get(r + 1).and_then(Option::as_ref).is_some_and(|ink| ink.start == *c));
        let word = (next..self.items.len()).take_while(|i| !self.blank(*i)).last().map(|last| next..last + 1);
        !kept && word.is_some_and(|word| self.width(i..next) + self.spaces.typical + self.width(word) <= room - CLOSE)
    }

    /// The first item of `items` that `room` does not take, at a place where a row may start. A word may need `spare` too.
    fn fill(&self, items: Range<usize>, room: f64, spare: f64) -> Option<usize> {
        let (mut x, mut last, mut ink) = (0.0, None, 0_usize);
        for i in items.clone() {
            if !self.blank(i) {
                if ink > 0 && self.breaks.get(i).copied().unwrap_or(false) {
                    last = Some(i);
                }
                let reach = x + self.ink_width(i);
                if last.is_some() && reach > room + CLOSE {
                    return last;
                }
                // A word wider than the room breaks where it must.
                if ink > 0 && reach > room + spare + CLOSE {
                    return Some(i);
                }
                ink += 1;
            }
            x += self.step(i, items.end);
        }
        None
    }

    /// Places `items` as row `across`.
    fn lay(&self, items: Range<usize>, end: &End, old: Option<usize>, (wrapped, fresh): (bool, bool), across: f64, out: &mut Layout) {
        let first = items.clone().find(|i| !self.blank(*i));
        let last = items.clone().rev().find(|i| !self.blank(*i));
        let width = self.width(items.clone());
        // Spaces a wrapped row would start with stay behind the row above.
        let from = if wrapped { first.unwrap_or(items.end) } else { items.start };
        let indent = first.map_or(0.0, |first| (from..first).map(|i| self.step(i, items.end)).sum::<f64>());
        let start = match self.setting.align {
            Align::Center => self.centre(old) - width / 2.0 - indent,
            Align::Right => self.setting.right - width - indent,
            _ => self.start(old, wrapped),
        };
        let inner = || first.zip(last).map_or(0..0, |(a, b)| a..b).filter(|i| self.blank(*i) && self.step(*i, items.end) > 0.0);
        let share = match (self.setting.align, end) {
            (Align::Justify, End::Wrap) if inner().count() > 0 => (self.room(old, wrapped) - width - indent) / inner().count() as f64,
            _ => 0.0,
        };
        let row = out.rows.len();
        let mut x = start;
        let gone =
            |i: usize| matches!((end, self.items.get(i)), (End::Wrap, Some(Item::Typed(_)))) && !self.trails && last.is_some_and(|last| i > last);
        for i in items.clone() {
            if i < from || gone(i) {
                continue;
            }
            if let Some(slot) = out.places.get_mut(i) {
                *slot = Some(Placed { row, start: x });
            }
            x += self.step(i, items.end);
            if first.zip(last).is_some_and(|(a, b)| (a..b).contains(&i)) && self.blank(i) && self.step(i, items.end) > 0.0 {
                x += share;
            }
        }
        let start = start + indent;
        let items = items.start..items.end + usize::from(matches!(end, End::Hard));
        let end = last.and_then(|i| Some(out.places.get(i).copied()??.start + self.ink_width(i))).unwrap_or(start);
        out.rows.push(NewRow { items, across, start, end, source: None, wrapped, fresh });
    }

    /// From the start of item `i` to the start of the one after it, in the same row, which ends before item `end`.
    fn step(&self, i: usize, end: usize) -> f64 {
        let next = self.items.get(i + 1).filter(|_| i + 1 < end);
        match self.items.get(i) {
            Some(Item::Kept(c)) => {
                let Some(cluster) = self.par.clusters.get(*c) else { return 0.0 };
                let justified = cluster.blank && self.setting.align == Align::Justify;
                if let Some(Item::Kept(d)) = next
                    && *d == c + 1
                    && !justified
                    && let Some(following) = self.par.clusters.get(*d)
                    && following.row == cluster.row
                {
                    return following.start - cluster.start;
                }
                if cluster.blank { self.spaces.of_cluster(self.par, *c) } else { self.spaces.pen(self.par, *c) }
            }
            Some(Item::Typed(t)) => t.advance,
            // The space of a wrap shows only where the text goes on.
            Some(Item::Soft { space, .. }) if next.is_some() => space.as_ref().map_or(0.0, |s| s.advance),
            _ => 0.0,
        }
    }

    /// How wide item `i` looks.
    fn ink_width(&self, i: usize) -> f64 {
        match self.items.get(i) {
            Some(Item::Kept(c)) => self.par.clusters.get(*c).map_or(0.0, |c| c.end - c.start),
            Some(Item::Typed(t)) => t.width,
            _ => 0.0,
        }
    }

    /// The width of `items` in one row, without the spaces before and after them.
    fn width(&self, items: Range<usize>) -> f64 {
        let first = items.clone().find(|i| !self.blank(*i));
        let last = items.clone().rev().find(|i| !self.blank(*i));
        first.zip(last).map_or(0.0, |(first, last)| (first..last).map(|i| self.step(i, items.end)).sum::<f64>() + self.ink_width(last))
    }

    /// The width of source row `r` as [`Flow::width`] measures: without what justification added.
    fn source_width(&self, r: usize) -> f64 {
        let (Some(row), Some(ink)) = (self.par.rows.get(r), self.ink.get(r).and_then(Option::as_ref)) else { return 0.0 };
        if self.setting.align != Align::Justify {
            return row.end - row.start;
        }
        let stretched = ink.clone().filter(|c| self.par.clusters.get(*c).is_some_and(|c| c.blank));
        let added = |c: usize| Some(self.par.clusters.get(c + 1)?.start - self.par.clusters.get(c)?.start - self.spaces.of_cluster(self.par, c));
        row.end - row.start - stretched.filter_map(added).sum::<f64>()
    }
}

/// The least gap that is written for a space, in sizes of the text: a page is read as having a space from a fifth on.
const LEAST_GAP: f64 = 0.21;

/// How wide the spaces of a paragraph are when nothing stretches them.
pub(super) struct Spaces {
    /// As they are drawn, over what their font says; 1 where justification stretched them.
    pub(super) drawn: f64,
    /// A space of the paragraph, in points.
    pub(super) typical: f64,
}

impl Spaces {
    pub(super) fn of(par: &Paragraph, justified: bool) -> Self {
        let blanks = || par.clusters.iter().enumerate().filter(|(_, c)| c.blank);
        let step = |c: usize| {
            let (cluster, next) = (par.clusters.get(c)?, par.clusters.get(c + 1)?);
            (cluster.row == next.row).then(|| next.start - cluster.start)
        };
        let mut ratios: Vec<f64> = blanks().filter_map(|(c, _)| Some(step(c)? / natural_space(par, c)?)).filter(|r| r.is_finite()).collect();
        let mut steps: Vec<f64> = blanks().filter_map(|(c, _)| step(c)).collect();
        let mut naturals: Vec<f64> = blanks().filter_map(|(c, _)| natural_space(par, c)).collect();
        let median = |values: &mut Vec<f64>| {
            values.sort_by(f64::total_cmp);
            values.get(values.len() / 2).copied()
        };
        let drawn = if justified { 1.0 } else { median(&mut ratios).unwrap_or(1.0).clamp(0.7, 1.6) };
        let size = par.rows.first().map_or(12.0, |r| r.size);
        let typical = match median(&mut naturals) {
            Some(natural) => natural * drawn,
            // Spaces are gaps here: a justified row's are wider than the last row's.
            None if justified => steps.iter().copied().fold(size * 0.28, f64::min).max(size * LEAST_GAP),
            None => median(&mut steps).unwrap_or(size * 0.27).clamp(size * LEAST_GAP, size * 0.6),
        };
        Self { drawn, typical }
    }

    fn of_cluster(&self, par: &Paragraph, c: usize) -> f64 {
        natural_space(par, c).map_or(self.typical, |natural| natural * self.drawn)
    }

    /// How far cluster `c` moves the pen when what follows it isn't what followed it on the page.
    fn pen(&self, par: &Paragraph, c: usize) -> f64 {
        let Some(cluster) = par.clusters.get(c) else { return 0.0 };
        let last = par.glyphs.get(cluster.glyphs.clone()).and_then(<[_]>::last);
        let show = last.and_then(|g| par.shows.get(g.show));
        last.zip(show).map_or(cluster.end - cluster.start, |(g, show)| g.start - cluster.start + g.advance * show.unit + tracking(par, g.show))
    }
}

/// The advance of space cluster `c` in its font, in points, without word spacing: what a row that isn't stretched gives it.
fn natural_space(par: &Paragraph, c: usize) -> Option<f64> {
    let cluster = par.clusters.get(c).filter(|c| c.blank)?;
    let glyph = par.glyphs.get(cluster.glyphs.clone())?.first()?;
    let show = par.shows.get(glyph.show)?;
    let word_spacing = if glyph.code == [32] { show.state.word_spacing * show.state.scale } else { 0.0 };
    Some((glyph.advance - word_spacing) * show.unit).filter(|w| *w > 0.0)
}

/// How far apart the letters of `show` are set by adjustments between them, in points. Producers
/// round, and pairs are kerned: only a step most letters share counts.
pub(super) fn tracking(par: &Paragraph, show: usize) -> f64 {
    let Some(show) = par.shows.get(show) else { return 0.0 };
    let glyphs = par.glyphs.get(show.glyphs.clone()).unwrap_or_default();
    let mut gaps: Vec<f64> = glyphs.windows(2).filter_map(|pair| Some(pair.get(1)?.at - pair.first()?.at - pair.first()?.advance)).collect();
    let em = show.state.size * show.state.scale;
    if gaps.len() < 4 {
        return 0.0;
    }
    gaps.sort_by(f64::total_cmp);
    let middle = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    let shared = gaps.iter().filter(|gap| (**gap - middle).abs() < em * 0.012).count();
    if middle.abs() > em * 0.015 && middle.abs() < em && shared * 10 >= gaps.len() * 7 { middle * show.unit } else { 0.0 }
}

/// For each item, whether a row may start with it.
fn breaks(par: &Paragraph, items: &[Item]) -> Vec<bool> {
    let mut out = vec![false; items.len()];
    // The characters of the word being read, each with its item.
    let mut word: Vec<(char, usize)> = Vec::new();
    let mut close = |word: &mut Vec<(char, usize)>| {
        let text: String = word.iter().map(|(c, _)| *c).collect();
        let mut inside = crate::linebreak::breaks_before_chars(&text);
        for (k, slot) in inside.iter_mut().enumerate().skip(2) {
            let at = |k: usize| word.get(k).map_or(' ', |(c, _)| *c);
            *slot |= matches!(at(k - 1), '-' | '\u{2010}' | '\u{2013}' | '\u{2014}') && at(k - 2).is_alphanumeric() && at(k).is_alphabetic();
        }
        for (k, (_, item)) in word.iter().enumerate() {
            let starts = k == 0 || word.get(k - 1).is_some_and(|(_, before)| before != item);
            if starts
                && (k == 0 || inside.get(k).copied().unwrap_or(false))
                && let Some(slot) = out.get_mut(*item)
            {
                *slot = true;
            }
        }
        word.clear();
    };
    for (i, item) in items.iter().enumerate() {
        let text: Vec<char> = match item {
            Item::Kept(c) => par.clusters.get(*c).and_then(|c| par.text.get(c.text.clone())).unwrap_or_default().to_vec(),
            Item::Typed(t) => t.text.chars().collect(),
            Item::Soft { .. } | Item::Hard { .. } => {
                close(&mut word);
                continue;
            }
        };
        // A no-break space holds the words beside it together.
        if text.iter().all(|c| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}')) {
            close(&mut word);
        } else {
            word.extend(text.into_iter().map(|c| (c, i)));
        }
    }
    close(&mut word);
    out
}
