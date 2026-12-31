//! How a paragraph is set: its edges, its alignment, the step between its rows and which of its
//! breaks were typed. A PDF says none of this; it is read off the paragraph, the text and rules
//! around it and the page.

use super::super::interp::to_frame;
use super::super::{TextBlock, TextLine};
use super::flow::{Align, Setting};
use super::read::Paragraph;
use super::scene::{Box4, Scene, bounds, join};

/// A row of the page's text, measured along and across the lines of the paragraph.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TextRow {
    /// The paragraph it is in, and its row there.
    pub(super) block: usize,
    pub(super) row: usize,
    /// Its text from the first to the last glyph that isn't a space.
    pub(super) start: f64,
    pub(super) end: f64,
    pub(super) across: f64,
    pub(super) size: f64,
    /// Runs in the direction of the paragraph.
    pub(super) along: bool,
    /// How wide its first word is.
    pub(super) word: f64,
}

impl TextRow {
    /// What its letters cover: from below its baseline to the top of its capitals.
    pub(super) fn covers(&self) -> Box4 {
        [self.start, self.across - self.size * 0.22, self.end, self.across + self.size * 0.74]
    }
}

/// The box of what `line` shows, in the frame of `dir`.
pub(super) fn line_box(line: &TextLine, dir: (f64, f64)) -> Box4 {
    let square = dir.0.abs() < 1e-3 || dir.1.abs() < 1e-3;
    if line.ink.is_empty() || !square {
        let own = line.direction();
        return if (own.0 - dir.0).abs() < 1e-3 && (own.1 - dir.1).abs() < 1e-3 { line.frame_rect() } else { corners(line.rect, dir) };
    }
    line.ink.iter().map(|ink| corners(*ink, dir)).reduce(join).unwrap_or(line.rect)
}

fn corners([x0, y0, x1, y1]: [f64; 4], dir: (f64, f64)) -> Box4 {
    bounds(dir, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// The rows of `blocks`.
pub(super) fn text_rows(blocks: &[TextBlock], lines: &[TextLine], dir: (f64, f64)) -> Vec<TextRow> {
    let mut out = Vec::new();
    for (block, b) in blocks.iter().enumerate() {
        for (row, runs) in b.rows.iter().enumerate() {
            let runs: Vec<&TextLine> = runs.iter().filter_map(|i| lines.get(*i)).collect();
            let Some(first) = runs.first() else { continue };
            let Some(place) = runs.iter().map(|line| line_box(line, dir)).reduce(join) else { continue };
            let own = first.direction();
            let along = (own.0 - dir.0).abs() < 1e-3 && (own.1 - dir.1).abs() < 1e-3;
            let size = runs.iter().map(|line| line.size).fold(0.0, f64::max);
            let across = if along { to_frame(dir, (first.origin.x, first.origin.baseline)).1 } else { place[1] + size * 0.22 };
            let word = first.ink.first().map_or(place[2] - place[0], |ink| {
                let word = corners(*ink, dir);
                word[2] - word[0]
            });
            out.push(TextRow { block, row, start: place[0], end: place[2], across, size, along, word });
        }
    }
    out
}

/// What is known of a page when a paragraph of it is set.
pub(super) struct Around<'a> {
    pub(super) par: &'a Paragraph,
    pub(super) lines: &'a [TextLine],
    pub(super) blocks: &'a [TextBlock],
    /// The paragraph's number among `blocks`.
    pub(super) block: usize,
    pub(super) rows: &'a [TextRow],
    pub(super) scene: &'a Scene,
    /// The page's visible area in the paragraph's frame.
    pub(super) page: Box4,
}

/// Two places meant to be the same, in points.
const SAME: f64 = 0.7;

/// The room the rows of a paragraph have, and how sure that is.
struct Frame {
    left: f64,
    right: f64,
    /// Told by more than the paragraph's own rows.
    sure: bool,
}

impl Around<'_> {
    pub(super) fn setting(&self) -> Setting {
        let par = self.par;
        let size = par.rows.iter().map(|r| r.size).fold(0.0, f64::max).max(1.0);
        let space = size * 0.27;
        let own_left = par.rows.iter().map(|r| r.start).fold(f64::INFINITY, f64::min);
        let own_right = par.rows.iter().map(|r| r.end).fold(f64::NEG_INFINITY, f64::max);
        let cell = self.cell(own_left, own_right, size);
        let [floor, wall] = self.limits(own_left, own_right, cell, size);
        let widest = par.rows.iter().map(|r| r.end - r.start).fold(0.0, f64::max);

        // A row wrapped where the next word would have run past the longest row.
        let marked = |r: usize| self.break_mark(r);
        let reach = |r: usize| Some(par.rows.get(r)?.end + space + self.first_word(r + 1)?);
        let wrapped = |r: usize| r < par.rows.len() && marked(r).unwrap_or_else(|| reach(r - 1).is_none_or(|reach| reach > own_right + 0.5));
        let align = self.align(own_right, size, &wrapped, cell);
        let anchored = matches!(align, Align::Center | Align::Right);
        // Rows set from the middle or the right say how wide the frame is, not where it ends.
        let wide =
            |r: usize| if anchored { par.rows.get(r).and_then(|row| Some(row.end - row.start + space + self.first_word(r + 1)?)) } else { reach(r) };
        let wraps = |r: usize, most: f64| marked(r).unwrap_or_else(|| wide(r - 1).is_none_or(|wide| wide > most + 0.5));
        let own = if anchored { widest } else { own_right };
        let least = (1..par.rows.len()).filter(|r| wraps(*r, own)).filter_map(|r| wide(r - 1)).fold(f64::INFINITY, f64::min);
        let inner = cell.map(|[left, right]| {
            let pad = if align == Align::Right { right - own_right } else { own_left - left }.clamp(0.5, 24.0);
            [left + pad, right - pad]
        });
        let margin = self.margin();
        let [page_left, page_right] = [self.page[0] + margin, self.page[2] - margin];
        // The room in the column of the page or the table.
        let [column_left, column_right] = inner.unwrap_or([page_left, page_right]);
        let middle = (own_left + own_right) / 2.0;
        // The frame when `least` is what the shortest row that wrapped would have needed for its next word.
        let frame = |least: f64| match align {
            Align::Justify => Frame { left: own_left, right: own_right, sure: true },
            Align::Left => {
                let (right, sure) = self.right_edge(own_left, own_right, least, inner.map(|i| i[1]), size);
                Frame { left: own_left, right: right.min(wall), sure }
            }
            Align::Center | Align::Right => {
                let room = if align == Align::Center {
                    2.0 * (middle - column_left.max(floor)).min(column_right.min(wall) - middle)
                } else {
                    own_right - column_left.max(floor)
                };
                // Its rows wrap in all the room there is, or in a frame as wide as the widest.
                let sure = room < least;
                let room = if sure { room.max(widest) } else { widest };
                let right = if align == Align::Center { middle + room / 2.0 } else { own_right };
                Frame { left: right - room, right, sure }
            }
        };
        let most = |frame: &Frame| if anchored { frame.right - frame.left } else { frame.right };
        let open = frame(f64::INFINITY);
        let typed = align != Align::Justify && least + 0.5 < most(&open) && self.typed(widest, space);
        let frame = if typed { open } else { frame(least) };
        let [left, right] = [frame.left.min(own_left), frame.right.max(own_right)];
        let loose = if frame.sure || !least.is_finite() { 0.0 } else { least - 0.1 - if anchored { right - left } else { right } };
        // A cell's padding, or all the room there is when nothing tells where the frame ends.
        let past =
            if frame.sure { cell.map_or([0.0; 2], |[a, b]| [left - a - size * 0.12, b - right - size * 0.12]) } else { [left - floor, wall - right] };
        let spare = match align {
            Align::Left | Align::Justify => past[1],
            Align::Right => past[0],
            Align::Center => past[0].min(past[1]),
        };
        let ran_on = |r: usize| align == Align::Left && marked(r).is_none() && self.runs_on(r, widest);
        let hard: Vec<bool> = (0..par.rows.len()).map(|r| r > 0 && !wraps(r, if anchored { right - left } else { right }) && !ran_on(r)).collect();
        let body = self.body(&hard, size);
        let lead = self.lead(&hard, size);
        let apart = self.apart(&hard, lead, size);
        Setting {
            align,
            left,
            right,
            loose: loose.clamp(0.0, (wall - right).max(0.0)),
            spare: spare.max(0.0),
            body,
            wall,
            lead,
            apart,
            hard,
            one_line: false,
        }
    }

    /// The places on both sides that nothing may be printed past: the walls of the cell, other text and pictures at
    /// this height, the edges of the page.
    fn limits(&self, left: f64, right: f64, cell: Option<[f64; 2]>, size: f64) -> [f64; 2] {
        let pictures = self.scene.pictures.iter().map(|p| p.bounds).filter(|b| self.crosses(b) && b[2] - b[0] < (self.page[2] - self.page[0]) * 0.8);
        let [mut low, mut high] = cell.unwrap_or([f64::NEG_INFINITY, f64::INFINITY]);
        // What is flat is a line to write on, and the text before a near one is a label.
        let drawn = self.scene.shapes.iter().filter(|s| s.painted() && !s.white).map(super::scene::Shape::covers);
        let wall = |b: &Box4| b[3] - b[1] > size * 0.3 && (b[0] - left).max(right - b[2]) > size * 8.0;
        let drawn = drawn.filter(|b| wall(b) && b[0] > low + 1.0 && b[2] < high - 1.0 && self.crosses(b));
        let beside: Vec<[f64; 2]> = self.beside(size).map(|r| [r.start, r.end]).chain(pictures.chain(drawn).map(|b| [b[0], b[2]])).collect();
        low = beside.iter().filter(|b| b[1] < left + size * 0.3).map(|b| b[1] + size * 0.35).fold(low.max(self.page[0] + 6.0), f64::max);
        high = beside.iter().filter(|b| b[0] > right - size * 0.3).map(|b| b[0] - size * 0.35).fold(high.min(self.page[2] - 6.0), f64::min);
        [low.min(left), high.max(right)]
    }

    /// The text of row `r`.
    fn row_chars(&self, r: usize) -> impl DoubleEndedIterator<Item = char> + '_ {
        let clusters = self.par.rows.get(r).map_or(0..0, |row| row.clusters.clone()).filter_map(|c| self.par.clusters.get(c));
        clusters.filter_map(|c| self.par.text.get(c.text.clone())).flatten().copied()
    }

    /// Whether a sentence goes on from the row above `r`, though its first word had room there: programs that set all rows
    /// of a paragraph at once, as InDesign and TeX do, end some early to make the others even.
    fn runs_on(&self, r: usize, widest: f64) -> bool {
        let rows = &self.par.rows;
        let full = |row: &super::read::Row| row.end - row.start > widest * 0.7;
        let set = rows.len() > 3 && rows.iter().take(rows.len() - 1).all(full);
        let ended = r > 0 && self.row_chars(r - 1).rfind(|c| !c.is_whitespace()).is_none_or(|c| matches!(c, '.' | '!' | '?' | ':' | ';'));
        set && !ended && self.row_chars(r).find(|c| !c.is_whitespace()).is_some_and(char::is_lowercase)
    }

    /// Whether the breaks of the paragraph were typed, as the lines of an address are, though each row could have
    /// wrapped at the end of the longest: how likely rows typed one by one look like that, and start as these do.
    fn typed(&self, widest: f64, space: f64) -> bool {
        let mut odds = 1.0;
        for r in 1..self.par.rows.len() {
            match self.break_mark(r) {
                Some(true) => return false,
                Some(false) => continue,
                None => {}
            }
            let start = self.row_chars(r).find(|c| c.is_alphanumeric()).unwrap_or(' ');
            let ended = self.row_chars(r - 1).rfind(|c| !c.is_whitespace()).is_some_and(|c| matches!(c, '.' | '!' | '?' | ':'));
            odds *= ((space + self.first_word(r).unwrap_or(widest)) / widest.max(1.0)).min(1.0);
            odds *= match start {
                c if c.is_lowercase() => 0.1,
                c if (c.is_uppercase() || c.is_numeric()) && !ended => 3.6,
                _ => 1.0,
            };
        }
        odds > 1.0
    }

    /// The space a paragraph started by the edit gets above it: that of the paragraph's own typed breaks, else half its
    /// size, or less where the paragraphs around it stand closer.
    fn apart(&self, hard: &[bool], lead: f64, size: f64) -> f64 {
        let rows = &self.par.rows;
        let mut own: Vec<f64> = rows
            .windows(2)
            .zip(hard.iter().skip(1))
            .filter(|(_, hard)| **hard)
            .filter_map(|(pair, _)| Some(pair.first()?.across - pair.get(1)?.across - lead))
            .collect();
        own.sort_by(f64::total_cmp);
        if let Some(middle) = own.get(own.len() / 2) {
            return middle.clamp(0.0, size * 2.0);
        }
        let Some((first, last)) = rows.first().zip(rows.last()) else { return size / 2.0 };
        let like = |r: &&TextRow| r.block != self.block && r.along && (r.size - size).abs() < size * 0.02 && (r.start - first.start).abs() <= SAME;
        let below = self.rows.iter().filter(like).filter(|r| r.across < last.across).map(|r| last.across - r.across).min_by(f64::total_cmp);
        let above = self.rows.iter().filter(like).filter(|r| r.across > first.across).map(|r| r.across - first.across).min_by(f64::total_cmp);
        [below, above].into_iter().flatten().map(|step| step - lead).find(|gap| *gap >= -0.5).map_or(size / 2.0, |gap| gap.clamp(0.0, size / 2.0))
    }

    /// Whether something painted between the rows lies over one of them. The older rewrite draws them all after it.
    pub(super) fn covered(&self) -> bool {
        let par = self.par;
        let last = par.shows.iter().map(|s| s.op).max().unwrap_or(0);
        par.rows.iter().any(|row| {
            let ops = par.clusters.get(row.clusters.clone()).unwrap_or_default().iter().filter_map(|c| par.shows.get(par.show_of(c)?)).map(|s| s.op);
            let Some(drawn) = ops.max() else { return false };
            let place = [row.start, row.across, row.end, row.across + row.size * 0.5];
            let over = |b: Box4| {
                let shared = (b[2].min(place[2]) - b[0].max(place[0])).max(0.0) * (b[3].min(place[3]) - b[1].max(place[1])).max(0.0);
                shared > (place[2] - place[0]) * (place[3] - place[1]) * 0.6
            };
            self.scene.shapes.iter().any(|s| s.filled && (drawn..last).contains(&s.ops.start) && over(s.covers()))
        })
    }

    /// What the text says of the break before row `r`: whether it only wrapped, as an earlier edit marked it.
    fn break_mark(&self, r: usize) -> Option<bool> {
        let line = self.blocks.get(self.block)?.rows.get(r)?.first().and_then(|i| self.lines.get(*i))?;
        (line.soft_break || line.hard_break).then_some(line.soft_break)
    }

    /// The width of the first word of row `r`.
    fn first_word(&self, r: usize) -> Option<f64> {
        let row = self.par.rows.get(r)?;
        let mut word = row.clusters.clone().filter_map(|c| self.par.clusters.get(c)).skip_while(|c| c.blank).take_while(|c| !c.blank);
        let first = word.next()?;
        Some(word.last().unwrap_or(first).end - first.start)
    }

    /// The rows of other text at the height of the paragraph.
    fn beside(&self, size: f64) -> impl Iterator<Item = &TextRow> {
        let near = move |across: f64, r: &TextRow| (r.across - across).abs() < (size + r.size) * 0.4;
        self.rows.iter().filter(move |r| r.block != self.block && self.par.rows.iter().any(|own| near(own.across, r)))
    }

    /// Whether `b` stands at the height of the paragraph.
    fn crosses(&self, b: &Box4) -> bool {
        let covers = |r: &super::read::Row| b[1] < r.across + r.size * 0.6 && b[3] > r.across;
        self.par.rows.iter().any(covers)
    }

    /// The edges of the cell or box the paragraph stands in: the nearest upright rules or box sides on both sides
    /// of it, or its clip.
    fn cell(&self, left: f64, right: f64, size: f64) -> Option<[f64; 2]> {
        let mut found = [f64::NEG_INFINITY, f64::INFINITY];
        let mut take = |x: f64| {
            if x <= left + 0.5 {
                found[0] = found[0].max(x);
            } else if x >= right - 0.5 {
                found[1] = found[1].min(x);
            }
        };
        let mut boxes: Vec<Box4> = Vec::new();
        for shape in self.scene.shapes.iter().filter(|s| s.painted() && s.square && self.crosses(&s.covers())) {
            let b = shape.covers();
            if b[2] - b[0] < 3.0 {
                take((b[0] + b[2]) / 2.0);
            } else if b[0] <= left + 0.5 && b[2] >= right - 0.5 {
                boxes.push(b);
            }
        }
        // Clips of single cells; a clip as wide as the page's text says nothing.
        let shows = self.par.shows.first().and_then(|s| self.scene.clip_of(s.op));
        let narrow = |b: &Box4| b[2] - b[0] < (self.page[2] - self.page[0]) * 0.75 && b[0] <= left + 0.5 && b[2] >= right - 0.5;
        boxes.extend(shows.filter(narrow));
        for b in boxes {
            take(b[0]);
            take(b[2]);
        }
        let (before, after) = (left - found[0], found[1] - right);
        // Beside one of its sides, or in the middle.
        let near = before.min(after) < size * 4.0 || (before - after).abs() <= SAME;
        (found.iter().all(|x| x.is_finite()) && near).then_some(found)
    }

    /// How far the text of the page stays from its edges: as it starts on the left, else as it ends on the right. Text
    /// that starts well into the page says nothing of its margins.
    fn margin(&self) -> f64 {
        let along = || self.rows.iter().filter(|r| r.along);
        let left = along().map(|r| r.start).fold(f64::INFINITY, f64::min) - self.page[0];
        let right = self.page[2] - along().filter(|r| r.block != self.block).map(|r| r.end).fold(f64::NEG_INFINITY, f64::max);
        let most = (self.page[2] - self.page[0]) * 0.2;
        [left, right].into_iter().find(|m| (6.0..=most).contains(m)).unwrap_or(most.min(54.0))
    }

    /// The edge the paragraph's rows wrap at: not before `own`, its longest row, and before `least`, what its shortest
    /// overlong row would have reached. Also whether more than those rows say so.
    fn right_edge(&self, left: f64, own: f64, least: f64, inner: Option<f64>, size: f64) -> (f64, bool) {
        let fits = |x: &f64| *x >= own - SAME && *x < least - 0.05;
        if let Some(inner) = inner.filter(fits) {
            return (inner, true);
        }
        // The same distance from the page's right edge as the text has from its left one.
        let mirrored = self.page[2] - self.margin();
        // Paragraphs of the same column, and what their own breaks say of its edge.
        let mut reached = own;
        let mut bound = least;
        for (i, block) in self.blocks.iter().enumerate().filter(|(i, b)| *i != self.block && b.rows.len() > 1) {
            let rows: Vec<&TextRow> = self.rows.iter().filter(|r| r.block == i && r.along).collect();
            let start = rows.iter().map(|r| r.start).fold(f64::INFINITY, f64::min);
            let end = rows.iter().map(|r| r.end).fold(f64::NEG_INFINITY, f64::max);
            // A list or a quotation stands further in, in the same column.
            if start > left + SAME * 2.0 || (start < left - size * 5.0) || end <= left + size || block.invisible {
                continue;
            }
            if end < least {
                reached = reached.max(end);
            }
            for pair in rows.windows(2) {
                if let [above, below] = pair {
                    let reach = above.end + above.size * 0.27 + below.word;
                    if reach > end + 0.5 {
                        bound = bound.min(reach);
                    }
                }
            }
        }
        if fits(&mirrored) && mirrored >= reached - SAME && (mirrored < bound || !bound.is_finite()) {
            return (mirrored, true);
        }
        // Nothing tells more: as far as text of this column goes.
        if reached > own + SAME || least.is_finite() { (reached, false) } else { (mirrored.max(own), true) }
    }

    /// Whether the rows are set from the left, the right, the middle or between both edges.
    fn align(&self, right: f64, size: f64, wraps: &dyn Fn(usize) -> bool, cell: Option<[f64; 2]>) -> Align {
        let rows = &self.par.rows;
        if rows.len() > 1 {
            let full: Vec<&super::read::Row> = (1..rows.len()).filter(|r| wraps(*r)).filter_map(|r| rows.get(r - 1)).collect();
            let starts: Vec<f64> = rows.iter().map(|r| r.start).collect();
            let even = |values: &[f64], by: f64| {
                values.iter().copied().fold(f64::NEG_INFINITY, f64::max) - values.iter().copied().fold(f64::INFINITY, f64::min) <= by
            };
            let centres: Vec<f64> = rows.iter().map(|r| (r.start + r.end) / 2.0).collect();
            if !even(&starts, size * 0.5) && even(&centres, 1.0_f64.max(size * 0.12)) {
                return Align::Center;
            }
            let ends: Vec<f64> = rows.iter().map(|r| r.end).collect();
            let body = starts.get(1..).unwrap_or_default();
            if even(&ends, SAME) && (!even(body, size * 0.5) || (rows.len() == 2 && !even(&starts, size * 3.0))) {
                return Align::Right;
            }
            let flush = full.iter().filter(|r| (r.end - right).abs() <= SAME).count();
            if !full.is_empty() && flush == full.len() {
                let stretched = full.iter().any(|r| self.stretched(r));
                let shared = self.rows.iter().filter(|r| r.block != self.block && (r.end - right).abs() <= SAME * 0.6 && self.wrapped_row(r)).count();
                // Only the last row of justified text has the spaces its font sets.
                let last = rows.last().filter(|_| !wraps(rows.len())).and_then(|last| self.space(last));
                let wider = |r: &&&super::read::Row| self.space(r).zip(last).is_some_and(|(space, last)| (space / last - 1.0).abs() > 0.025);
                let uneven = !full.is_empty() && full.iter().filter(wider).count() == full.len();
                if (flush > 1 && (stretched || flush > 2)) || (stretched && shared > 0) || (shared > 1 && flush == 1) || uneven {
                    return Align::Justify;
                }
            }
            return Align::Left;
        }
        let Some(row) = rows.first() else { return Align::Left };
        let centre = (row.start + row.end) / 2.0;
        // The rows above and below it in the same column or table column.
        let column = self
            .rows
            .iter()
            .filter(|r| r.block != self.block && r.along && r.end > row.start && r.start < row.end && (r.across - row.across).abs() > size * 0.8);
        let column: Vec<&TextRow> = match cell {
            // Across a table's column, not the text around it.
            Some([left, right]) => column.filter(|r| r.start > left - 1.0 && r.end < right + 1.0).collect(),
            None => column.collect(),
        };
        let count = |same: &dyn Fn(&TextRow) -> bool| column.iter().filter(|r| same(r)).count();
        let starts = count(&|r| (r.start - row.start).abs() <= SAME);
        let ends = count(&|r| (r.end - row.end).abs() <= SAME);
        let centres = count(&|r| ((r.start + r.end) / 2.0 - centre).abs() <= SAME && (r.start - row.start).abs() > 1.0);
        if starts > 0 && starts >= ends && starts >= centres {
            return Align::Left;
        }
        if centres > ends && centres > 0 {
            return Align::Center;
        }
        if ends > 0 {
            return Align::Right;
        }
        // Alone in its column: a cell's text, or a title, can stand in the middle, or at the right edge.
        if let Some([left, right]) = cell {
            let (before, after) = (row.start - left, right - row.end);
            return if (before - after).abs() <= 0.8 && before > size * 0.8 { Align::Center } else { Align::Left };
        }
        let others = || self.rows.iter().filter(|r| r.block != self.block && r.along);
        if others().any(|r| (r.start - row.start).abs() <= SAME) {
            return Align::Left;
        }
        let page = (self.page[0] + self.page[2]) / 2.0;
        if (centre - page).abs() < size && row.start - self.page[0] > self.margin() + size {
            return Align::Center;
        }
        // At the right margin of the page, or level with other text that ends there.
        let margin = self.page[2] - row.end;
        let shared = others().filter(|r| (r.end - row.end).abs() <= SAME).count() > 1;
        let usual = [self.margin(), 36.0, 54.0, 56.7, 70.9, 72.0, 90.0].iter().any(|m| (m - margin).abs() <= 1.5);
        if (shared || usual) && row.start > page { Align::Right } else { Align::Left }
    }

    /// The middle one of the spaces of a row, in sizes of its text.
    fn space(&self, row: &super::read::Row) -> Option<f64> {
        let at = |c: usize| self.par.clusters.get(c);
        let step = |c: usize| at(c).filter(|c| c.blank).zip(at(c + 1)).filter(|(a, b)| a.row == b.row && !b.blank).map(|(a, b)| b.start - a.start);
        let mut steps: Vec<f64> = row.clusters.clone().filter_map(step).collect();
        steps.sort_by(f64::total_cmp);
        steps.get(steps.len() / 2).map(|step| step / row.size.max(1.0)).filter(|step| *step > 0.0)
    }

    /// Whether the spaces of a row are wider or narrower than its font sets them.
    fn stretched(&self, row: &super::read::Row) -> bool {
        let par = self.par;
        let mut ratios: Vec<f64> = Vec::new();
        let mut spaced = false;
        for c in row.clusters.clone() {
            let (Some(cluster), Some(next)) = (par.clusters.get(c), par.clusters.get(c + 1)) else { continue };
            if !cluster.blank || next.row != cluster.row || next.blank {
                continue;
            }
            let Some(glyph) = par.glyphs.get(cluster.glyphs.clone()).and_then(<[_]>::first) else {
                spaced = true;
                continue;
            };
            let Some(show) = par.shows.get(glyph.show) else { continue };
            spaced |= show.state.word_spacing.abs() > 1e-6;
            let natural = (glyph.end - glyph.start) + show.state.char_spacing * show.state.scale * show.unit;
            if natural > 0.0 {
                ratios.push((next.start - cluster.start) / natural);
            }
        }
        ratios.sort_by(f64::total_cmp);
        spaced || ratios.get(ratios.len() / 2).is_some_and(|middle| (middle - 1.0).abs() > 0.02)
    }

    /// Whether a row of another paragraph is followed by one it wrapped into.
    fn wrapped_row(&self, r: &TextRow) -> bool {
        self.rows.iter().any(|next| next.block == r.block && next.row == r.row + 1)
    }

    /// Where a row that continues another starts.
    fn body(&self, hard: &[bool], size: f64) -> f64 {
        let rows = &self.par.rows;
        let mut wrapped: Vec<f64> = rows.iter().zip(hard).skip(1).filter(|(_, hard)| !**hard).map(|(r, _)| r.start).collect();
        if !wrapped.is_empty() {
            wrapped.sort_by(f64::total_cmp);
            return wrapped.get(wrapped.len() / 2).copied().unwrap_or(0.0);
        }
        let Some(first) = rows.first() else { return 0.0 };
        if let Some(text) = self.after_marker() {
            return text;
        }
        // A first line set in, as the paragraphs around it have theirs.
        let like = |r: &&TextRow| r.row == 0 && r.block != self.block && r.along && (r.start - first.start).abs() <= SAME;
        let bodies =
            self.rows.iter().filter(like).filter_map(|r| self.rows.iter().find(|next| next.block == r.block && next.row == 1)).map(|r| r.start);
        bodies.filter(|body| (body - first.start).abs() < size * 5.0).min_by(f64::total_cmp).unwrap_or(first.start)
    }

    /// Where the text of a list item starts, after its bullet or number.
    fn after_marker(&self) -> Option<f64> {
        let row = self.par.rows.first()?;
        let clusters = || row.clusters.clone().filter_map(|c| self.par.clusters.get(c)).skip_while(|c| c.blank);
        let marker: String = clusters().take_while(|c| !c.blank).filter_map(|c| self.par.text.get(c.text.clone())).flatten().collect();
        let last = clusters().take_while(|c| !c.blank).last()?;
        let text = clusters().skip_while(|c| !c.blank).find(|c| !c.blank)?;
        let bullet = marker.chars().count() == 1 && !marker.chars().all(char::is_alphanumeric);
        let number = marker.chars().count() <= 6
            && marker.ends_with(['.', ')'])
            && (marker.trim_matches(['.', ')', '(']).chars().all(|c| c.is_ascii_digit())
                || marker.chars().filter(|c| c.is_alphabetic()).count() == 1);
        // A tab after it, not just a space.
        ((bullet || number) && text.start - last.end > row.size * 0.45).then_some(text.start)
    }

    /// The step between rows: the paragraph's own, else that of text like it on the page.
    fn lead(&self, hard: &[bool], size: f64) -> f64 {
        let own = self.par.rows.windows(2).zip(hard.iter().skip(1));
        let step = |pair: &[super::read::Row]| pair.first().zip(pair.get(1)).map(|(a, b)| a.across - b.across);
        let mut steps: Vec<f64> = own.clone().filter(|(_, hard)| !**hard).filter_map(|(pair, _)| step(pair)).collect();
        if steps.is_empty() {
            steps = own.filter_map(|(pair, _)| step(pair)).collect();
            steps.sort_by(f64::total_cmp);
            steps.truncate(1);
        }
        steps.retain(|s| *s > size * 0.7);
        steps.sort_by(f64::total_cmp);
        if let Some(middle) = steps.get(steps.len() / 2) {
            return *middle;
        }
        // As a multiple of the size, from the paragraphs of the page: those of the same size first.
        let mut like: Vec<(bool, f64, f64)> = Vec::new();
        for pair in self.rows.windows(2) {
            if let [a, b] = pair
                && a.block == b.block
                && a.along
                && b.row == a.row + 1
                && a.across - b.across > a.size * 0.8
                && a.across - b.across < a.size * 2.2
            {
                like.push(((a.size - size).abs() > size * 0.02, (a.size - size).abs(), (a.across - b.across) / a.size));
            }
        }
        like.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)));
        let near = like.iter().take_while(|l| like.first().is_some_and(|first| (l.1 - first.1).abs() < 0.05)).count();
        like.get(near / 2).map_or(size * 1.2, |(_, _, ratio)| size * ratio)
    }
}
