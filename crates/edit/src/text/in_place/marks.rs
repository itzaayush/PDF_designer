//! What belongs to the letters of a paragraph without being text: the rules under and through
//! them, the highlights behind them, and the links and markups that lie on them. They follow
//! the letters they were made for.

use std::collections::{BTreeMap, HashSet};

use pdfcraft_cos::ObjRef;

use super::super::{Dict, Document, HashMap, Object, Op};
use super::flow::{Item, Layout};
use super::room::reshaped;
use super::scene::{Box4, NOTHING, bounds, join};
use super::setting::Around;
use super::write::{Changes, Move, number};

/// An annotation of the page.
#[derive(Clone, Debug)]
pub(super) struct Note {
    /// Its object, or its place in the page's list when it is written there.
    pub(super) object: Option<ObjRef>,
    pub(super) index: usize,
    pub(super) dict: Dict,
    /// Where it is, in the frame of the paragraph.
    pub(super) bounds: Box4,
}

/// The page's annotations, without the windows of comments.
pub(super) fn notes(doc: &Document, page: &Dict, dir: (f64, f64)) -> Vec<Note> {
    let list = page.get(b"Annots").map(|a| doc.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    let read = |(index, entry): (usize, &Object)| {
        let dict = doc.dict(entry)?;
        let rect = numbers(doc, &dict, b"Rect")?;
        let [x0, y0, x1, y1] = <[f64; 4]>::try_from(rect).ok()?;
        let bounds = bounds(dir, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
        (dict.name(b"Subtype") != Some(b"Popup") && bounds.iter().all(|v| v.is_finite())).then_some(Note {
            object: entry.as_ref(),
            index,
            dict,
            bounds,
        })
    };
    list.iter().enumerate().take(4096).filter_map(read).collect()
}

fn numbers(doc: &Document, dict: &Dict, key: &[u8]) -> Option<Vec<f64>> {
    doc.resolve(dict.get(key)?).as_array()?.iter().map(|n| doc.resolve(n).as_f64()).collect()
}

/// The shapes that underline, strike out or highlight text of the paragraph, each with its row.
pub(super) fn own_shapes(around: &Around) -> Vec<(usize, usize)> {
    let of_row = |b: &Box4, r: &super::read::Row| {
        let (tall, low, high) = (b[3] - b[1], b[1] - r.across, b[3] - r.across);
        let beside = b[0] < r.start - r.size * 0.4 || b[2] > r.end + r.size * 0.6 || b[2] - b[0] < r.size * 0.2;
        let rule = tall <= r.size * 0.16 && low > r.size * -0.4 && high < r.size * 0.75;
        let ground = tall > r.size * 0.5 && low > r.size * -0.55 && high < r.size * 1.35;
        !beside && (rule || ground)
    };
    let painted = around.scene.shapes.iter().enumerate().filter(|(_, s)| s.painted() && s.square);
    painted.filter_map(|(i, s)| Some((i, around.par.rows.iter().position(|r| of_row(&s.covers(), r))?))).collect()
}

/// Where a stretch of a row of the source is after the edit: for each row it is in now, its start
/// and end along the row and how far across it moved.
pub(super) struct Follow<'a> {
    pub(super) around: &'a Around<'a>,
    pub(super) items: &'a [Item],
    pub(super) layout: &'a Layout,
}

impl Follow<'_> {
    /// `None` when it covers no text of the row.
    fn stretch(&self, row: usize, from: f64, to: f64) -> Option<Vec<[f64; 3]>> {
        let par = self.around.par;
        let source = par.rows.get(row)?;
        let covered = |c: &usize| {
            let Some(c) = par.clusters.get(*c) else { return false };
            let shared = c.end.min(to) - c.start.max(from);
            shared > 0.0 && shared >= (c.end - c.start) * 0.5
        };
        let clusters: Vec<usize> = source.clusters.clone().filter(covered).collect();
        let ink: Vec<usize> = clusters.iter().copied().filter(|c| par.clusters.get(*c).is_some_and(|c| !c.blank)).collect();
        let (first, last) = (par.clusters.get(*ink.first()?)?, par.clusters.get(*ink.last()?)?);
        let (before, after) = (from - first.start, to - last.end);
        // Operators all of whose text it covers: what is typed there is part of it too.
        let shows: HashSet<usize> = clusters.iter().filter_map(|c| par.show_of(par.clusters.get(*c)?)).collect();
        let whole = |s: &usize| {
            let letters = par.clusters.iter().enumerate().filter(|(_, c)| !c.blank && par.show_of(c) == Some(*s));
            letters.fold(true, |all, (i, _)| all && clusters.contains(&i))
        };
        let shows: HashSet<usize> = shows.into_iter().filter(whole).collect();
        let kept = |item: &Item| matches!(item, Item::Kept(c) if clusters.contains(c));
        let (head, tail) = (self.items.iter().position(kept), self.items.iter().rposition(kept));
        let inside = |i: usize| head.zip(tail).is_some_and(|(a, b)| (a..=b).contains(&i));
        let mut rows: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for (i, item) in self.items.iter().enumerate() {
            let width = match item {
                Item::Kept(c) if clusters.contains(c) => par.clusters.get(*c).filter(|c| !c.blank).map(|c| c.end - c.start),
                Item::Typed(t) if inside(i) || shows.contains(&t.show) => (!t.blank).then_some(t.width),
                _ => None,
            };
            if let (Some(width), Some(place)) = (width, self.layout.places.get(i).copied().flatten()) {
                let reach = rows.entry(place.row).or_insert((f64::INFINITY, f64::NEG_INFINITY));
                *reach = (reach.0.min(place.start), reach.1.max(place.start + width));
            }
        }
        let across = |n: usize| self.layout.rows.get(n).map_or(0.0, |r| r.across - source.across);
        Some(rows.into_iter().map(|(n, (a, b))| [a + before, b + after, across(n)]).collect())
    }

    /// The shapes `own` whose text is elsewhere now, each with the stretches it covers.
    pub(super) fn moved(&self, own: &[(usize, usize)]) -> Vec<(usize, Vec<[f64; 3]>)> {
        let moved = |(s, row): &(usize, usize)| {
            let [from, _, to, _] = self.around.scene.shapes.get(*s)?.bounds;
            let rows = self.stretch(*row, from, to)?;
            let stays = matches!(rows.as_slice(), [[a, b, across]] if (a - from).abs() < 0.01 && (b - to).abs() < 0.01 && across.abs() < 0.01);
            (!stays).then_some((*s, rows))
        };
        own.iter().filter_map(moved).collect()
    }

    /// Redraws the underlines and highlights of the paragraph's text where that text is now.
    pub(super) fn shapes(&self, own: &[(usize, usize)], ops: &[Op], changes: &mut Changes) -> Option<()> {
        let dir = self.around.par.dir;
        for (s, rows) in self.moved(own) {
            let shape = self.around.scene.shapes.get(s)?;
            let [from, _, to, _] = shape.bounds;
            let back = shape.ctm.invert()?;
            let mut out = Vec::new();
            for [start, end, across] in rows {
                let place = |x: f64, y: f64| {
                    let p = shape.ctm.apply(x, y);
                    let (a, b) = super::super::interp::to_frame(dir, p);
                    let a = if to - from > 1e-6 { start + (a - from) * (end - start) / (to - from) } else { start };
                    let b = b + across;
                    back.apply(a * dir.0 - b * dir.1, a * dir.1 + b * dir.0)
                };
                for i in shape.ops.clone() {
                    let op = ops.get(i)?;
                    out.push(reshaped(op, &place).unwrap_or_else(|| op.clone()));
                }
            }
            for (k, i) in shape.ops.clone().enumerate() {
                changes.replaced.insert(i, if k == 0 { std::mem::take(&mut out) } else { Vec::new() });
            }
        }
        Some(())
    }

    /// The links and markups on the paragraph's text, changed to lie on it where it is now.
    pub(super) fn notes(&self, doc: &Document, notes: &[Note]) -> HashMap<usize, Dict> {
        let par = self.around.par;
        let mut out = HashMap::new();
        for (n, note) in notes.iter().enumerate() {
            let on_text = matches!(note.dict.name(b"Subtype"), Some(b"Link" | b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly"));
            let quads = numbers(doc, &note.dict, b"QuadPoints").filter(|q| !q.is_empty() && q.len().is_multiple_of(8));
            let areas: Vec<Box4> = match &quads {
                Some(quads) => quads.chunks(8).map(|q| bounds(par.dir, q.chunks(2).filter_map(|p| Some((*p.first()?, *p.get(1)?))))).collect(),
                None => vec![note.bounds],
            };
            let row_of = |b: &Box4| {
                let middle = (b[1] + b[3]) / 2.0;
                let near =
                    |r: &super::read::Row| middle > r.across - r.size * 0.35 && middle < r.across + r.size * 0.95 && b[3] - b[1] < r.size * 2.2;
                par.rows.iter().position(|r| near(r) && b[0] < r.end && b[2] > r.start)
            };
            if !on_text || !areas.iter().any(|b| row_of(b).is_some()) {
                continue;
            }
            let mut now: Vec<Box4> = Vec::new();
            for area in &areas {
                let rows = row_of(area).and_then(|r| self.stretch(r, area[0], area[2]));
                match rows {
                    Some(rows) if !rows.is_empty() => now.extend(rows.into_iter().map(|[a, b, across]| [a, area[1] + across, b, area[3] + across])),
                    // Its text is gone, or it lies elsewhere: it stays.
                    _ => now.push(*area),
                }
            }
            let same = now.len() == areas.len() && now.iter().zip(&areas).all(|(a, b)| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01));
            if same {
                continue;
            }
            let user = |a: f64, b: f64| (a * par.dir.0 - b * par.dir.1, a * par.dir.1 + b * par.dir.0);
            let mut dict = note.dict.clone();
            if quads.is_some() || now.len() > 1 {
                let corners = |b: &Box4| [user(b[0], b[3]), user(b[2], b[3]), user(b[0], b[1]), user(b[2], b[1])];
                let points = now.iter().flat_map(corners).flat_map(|(x, y)| [number(x), number(y)]);
                dict.set(b"QuadPoints".to_vec(), Object::Array(points.collect()));
            }
            if now.len() != areas.len() {
                // Its picture was made for one piece.
                dict.remove(b"AP");
            }
            let all = now.iter().copied().fold(NOTHING, join);
            let rect = [user(all[0], all[1]), user(all[2], all[3])];
            let rect = [rect[0].0.min(rect[1].0), rect[0].1.min(rect[1].1), rect[0].0.max(rect[1].0), rect[0].1.max(rect[1].1)];
            dict.set(b"Rect".to_vec(), Object::Array(rect.map(number).to_vec()));
            out.insert(n, dict);
        }
        out
    }
}

/// Annotation `dict` moved `by` in user space.
pub(super) fn shifted(doc: &Document, dict: &Dict, by: Move) -> Dict {
    let mut out = dict.clone();
    let moved = |list: Vec<f64>| {
        Object::Array(list.chunks(2).flat_map(|p| [p.first().map(|x| number(x + by.0)), p.get(1).map(|y| number(y + by.1))]).flatten().collect())
    };
    for key in [b"Rect".as_slice(), b"QuadPoints", b"L", b"CL", b"Vertices"] {
        if let Some(list) = numbers(doc, dict, key) {
            out.set(key.to_vec(), moved(list));
        }
    }
    if let Some(lines) = dict.get(b"InkList").map(|l| doc.resolve(l)).and_then(|l| l.as_array().cloned()) {
        let line = |l: &Object| doc.resolve(l).as_array()?.iter().map(|n| doc.resolve(n).as_f64()).collect::<Option<Vec<f64>>>().map(moved);
        out.set(b"InkList".to_vec(), Object::Array(lines.iter().map(|l| line(l).unwrap_or_else(|| l.clone())).collect()));
    }
    out
}

/// Writes the changed annotations of the page.
pub(super) fn write_notes(doc: &mut Document, page: ObjRef, notes: &[Note], changed: HashMap<usize, Dict>) -> Result<(), pdfcraft_cos::CosError> {
    let mut inline: Vec<(usize, Dict)> = Vec::new();
    for (n, dict) in changed {
        let Some(note) = notes.get(n) else { continue };
        match note.object {
            Some(object) => doc.set(object, Object::Dict(dict)),
            None => inline.push((note.index, dict)),
        }
    }
    if inline.is_empty() {
        return Ok(());
    }
    let mut list =
        doc.get(page).as_dict().and_then(|p| p.get(b"Annots").map(|a| doc.resolve(a))).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    for (index, dict) in inline {
        if let Some(slot) = list.get_mut(index) {
            *slot = Object::Dict(dict);
        }
    }
    doc.update_dict(page, |d| d.set(b"Annots".to_vec(), Object::Array(list)))?;
    Ok(())
}
