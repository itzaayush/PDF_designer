//! Making room below a paragraph that grows. What follows it in its column moves down by as much,
//! with the rules, boxes, pictures, links and highlights that belong to it; a table goes as one,
//! and the row and the box the paragraph stands in get taller. Text beside the paragraph, the
//! foot of the page and everything a wide enough gap away stay where they are.

use std::collections::{BTreeSet, HashSet};

use super::super::interp::to_frame;
use super::super::{HashMap, Object, Op};
use super::flow::Layout;
use super::marks::Note;
use super::scene::{Box4, MITRE, NOTHING, join, meet};
use super::setting::Around;
use super::write::{Changes, Move, number};

/// What moves, and by how much.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shift {
    /// How far down, in points.
    pub(super) down: f64,
    pub(super) blocks: BTreeSet<usize>,
    pub(super) pictures: BTreeSet<usize>,
    pub(super) notes: BTreeSet<usize>,
    /// Shapes that go whole.
    pub(super) shapes: BTreeSet<usize>,
    /// Shapes and clips whose points below this place go: they get taller.
    pub(super) taller: HashMap<usize, f64>,
    /// Operators that show glyphs nobody can read, beside text that moves.
    pub(super) unread: BTreeSet<usize>,
    /// White nobody sees that would hide what comes to stand there: it is no longer painted.
    pub(super) bared: BTreeSet<usize>,
}

impl Shift {
    /// Whether anything goes anywhere: a paragraph can also grow into room it has.
    pub(super) fn moves(&self) -> bool {
        let still = self.blocks.is_empty() && self.pictures.is_empty() && self.notes.is_empty() && self.shapes.is_empty() && self.taller.is_empty();
        (self.down > 0.0 && !still) || !self.bared.is_empty()
    }
}

/// Things that move together.
#[derive(Clone, Debug)]
struct Unit {
    bounds: Box4,
    blocks: Vec<usize>,
    shapes: Vec<usize>,
    pictures: Vec<usize>,
    notes: Vec<usize>,
    /// The foot of the page, which stays.
    fixed: bool,
    /// The box around the paragraph, or the rows of its table below it: only what is below the paragraph moves.
    around: bool,
    table: bool,
}

impl Unit {
    fn new() -> Self {
        Self {
            bounds: NOTHING,
            blocks: Vec::new(),
            shapes: Vec::new(),
            pictures: Vec::new(),
            notes: Vec::new(),
            fixed: false,
            around: false,
            table: false,
        }
    }
}

/// What can move on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Thing {
    Block(usize),
    Shape(usize),
    Picture(usize),
    Note(usize),
}

pub(super) struct Room<'a> {
    pub(super) around: &'a Around<'a>,
    /// Where each operator of the page that shows text stands.
    pub(super) stands: &'a HashMap<usize, super::write::Stand>,
    pub(super) layout: &'a Layout,
    pub(super) notes: &'a [Note],
    /// Shapes that belong to the paragraph's own text: its underlines and highlights.
    pub(super) own: &'a HashSet<usize>,
    pub(super) lead: f64,
    /// The edge the paragraph's rows wrap at.
    pub(super) right: f64,
}

/// Rules this close to each other are one table, in points.
const TOUCH: f64 = 3.6;
/// More of them than this and the page's drawings are left where they are.
const MAX_THINGS: usize = 6000;

struct Sets(Vec<usize>);

impl Sets {
    fn of(&mut self, i: usize) -> usize {
        let mut root = i;
        while let Some(up) = self.0.get(root).copied().filter(|up| *up != root) {
            root = up;
        }
        let mut at = i;
        while let Some(slot) = self.0.get_mut(at).filter(|up| **up != root) {
            at = std::mem::replace(slot, root);
        }
        root
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        if let Some(slot) = self.0.get_mut(a.max(b)) {
            *slot = a.min(b);
        }
    }
}

fn wide(b: Box4, by: f64) -> Box4 {
    [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
}

fn holds(outer: Box4, inner: Box4, slack: f64) -> bool {
    outer[0] <= inner[0] + slack && outer[1] <= inner[1] + slack && outer[2] >= inner[2] - slack && outer[3] >= inner[3] - slack
}

impl Room<'_> {
    /// What moves down by `down` so the paragraph fits. `None` when the page has no room.
    pub(super) fn find(&self, down: f64) -> Option<Shift> {
        let unseen = self.unseen();
        let units = self.units(&unseen);
        let down = down - self.spare_height(&units);
        if down < 0.2 {
            return Some(Shift { bared: self.hiding(&unseen, &[]), ..Shift::default() });
        }
        // The widest gap that is still filled is tried last: the less moves together, the more shows.
        [2.2, 1.3, 0.6, 0.3].into_iter().find_map(|spare| self.push(&units, down, self.lead * spare)).map(|mut moved| {
            self.sides(&units, &mut moved);
            let mut shift = Shift { down, ..Shift::default() };
            let moved: Vec<&Unit> = moved.into_iter().filter_map(|u| units.get(u)).collect();
            let lands: Vec<Box4> = moved.iter().map(|u| u.bounds).map(|b| [b[0], b[1] - down, b[2], b[3] - down]).collect();
            shift.bared = self.hiding(&unseen, &lands);
            for unit in moved {
                shift.blocks.extend(&unit.blocks);
                shift.pictures.extend(&unit.pictures);
                shift.notes.extend(&unit.notes);
                for s in &unit.shapes {
                    let below = self.around.scene.shapes.get(*s).is_some_and(|s| s.covers()[3] <= self.cut() + 0.01);
                    if unit.around && !below {
                        shift.taller.insert(*s, self.cut());
                    } else {
                        shift.shapes.insert(*s);
                    }
                }
            }
            self.clips(&unseen, &mut shift);
            shift.unread = self.unread_beside(&shift.blocks);
            shift
        })
    }

    /// The white shapes on the white page: with nothing under them, they show nothing and hide nothing.
    fn unseen(&self) -> BTreeSet<usize> {
        let (scene, dir) = (self.around.scene, self.around.par.dir);
        let mut unseen = BTreeSet::new();
        for (i, shape) in scene.shapes.iter().enumerate().take(MAX_THINGS).filter(|(_, s)| s.white && s.filled && !s.stroked) {
            let (at, place) = (shape.ops.start, shape.covers());
            let on = |b: Box4| meet(b, place, 1.0);
            let shapes = scene.shapes.iter().take(i).enumerate().any(|(k, s)| s.painted() && !unseen.contains(&k) && on(s.covers()));
            let pictures = || scene.pictures.iter().any(|p| p.op < at && on(p.bounds));
            let text = || self.around.lines.iter().any(|l| l.ops.iter().any(|op| *op < at) && on(super::setting::line_box(l, dir)));
            if !shapes && !pictures() && !text() {
                unseen.insert(i);
            }
        }
        unseen
    }

    /// Those of `unseen` that are painted over the paragraph's new rows, or over what comes to stand at `lands`.
    fn hiding(&self, unseen: &BTreeSet<usize>, lands: &[Box4]) -> BTreeSet<usize> {
        let first = self.around.par.shows.iter().map(|s| s.op).min().unwrap_or(0);
        let size = self.last().1;
        let rows: Vec<Box4> = self.layout.rows.iter().map(|r| [r.start, r.across - size * 0.22, r.end, r.across + size * 0.74]).collect();
        let hides = |s: &usize| {
            let shape = self.around.scene.shapes.get(*s);
            shape.is_some_and(|s| s.ops.start > first && rows.iter().chain(lands).any(|b| meet(*b, s.covers(), 0.0)))
        };
        unseen.iter().copied().filter(hides).collect()
    }

    /// How much taller the paragraph can get before the row of its table has to: another cell of the row is taller.
    fn spare_height(&self, units: &[Unit]) -> f64 {
        let Some(table) = units.iter().find(|u| u.table).map(|u| u.bounds) else { return 0.0 };
        let own = self.own();
        let cells = self.around.rows.iter().filter(|r| r.block != self.around.block).map(super::setting::TextRow::covers);
        let lower = cells.filter(|c| c[1] >= table[3] - 0.5 && c[1] < own[1] && c[0] > table[0] && c[2] < table[2]).map(|c| c[1]);
        (own[1] - lower.fold(own[1], f64::min)).max(0.0)
    }

    fn last(&self) -> (f64, f64) {
        self.around.par.rows.last().map_or((0.0, 0.0), |r| (r.across, r.size))
    }

    /// Between the paragraph and what is below it: just under its last baseline, as rules can run close under the text.
    fn cut(&self) -> f64 {
        let (across, size) = self.last();
        across - size * 0.12
    }

    /// The paragraph before and after the edit: its width, and its bottom before.
    fn own(&self) -> Box4 {
        let rows = &self.around.par.rows;
        let before = rows.iter().fold(NOTHING, |b, r| join(b, [r.start, r.across - r.size * 0.22, r.end, r.across + r.size * 0.74]));
        let after = self.layout.rows.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| (a.min(r.start), b.max(r.end)));
        [before[0].min(after.0), before[1], before[2].max(after.1), before[3]]
    }

    fn bounds(&self, thing: Thing) -> Box4 {
        match thing {
            Thing::Block(b) => self.around.rows.iter().filter(|r| r.block == b).fold(NOTHING, |all, r| join(all, r.covers())),
            Thing::Shape(s) => self.around.scene.shapes.get(s).map_or(NOTHING, |s| s.covers()),
            Thing::Picture(p) => self.around.scene.pictures.get(p).map_or(NOTHING, |p| p.bounds),
            Thing::Note(n) => self.notes.get(n).map_or(NOTHING, |n| n.bounds),
        }
    }

    /// Whether `b` is a ground the whole page stands on.
    fn ground(&self, b: Box4) -> bool {
        let page = self.around.page;
        b[2] - b[0] > (page[2] - page[0]) * 0.9 && b[3] - b[1] > (page[3] - page[1]) * 0.8
    }

    fn units(&self, unseen: &BTreeSet<usize>) -> Vec<Unit> {
        let (scene, rows) = (self.around.scene, self.around.rows);
        let own = self.own();
        let mut things: Vec<Thing> = (0..self.around.blocks.len()).map(Thing::Block).collect();
        things.extend(
            (0..scene.shapes.len())
                .filter(|s| scene.shapes.get(*s).is_some_and(super::scene::Shape::painted) && !self.own.contains(s) && !unseen.contains(s))
                .map(Thing::Shape),
        );
        things.extend((0..scene.pictures.len()).map(Thing::Picture));
        things.extend((0..self.notes.len()).map(Thing::Note));
        let boxes: Vec<Box4> = things.iter().map(|t| self.bounds(*t)).collect();
        let usable = |i: usize| boxes.get(i).is_some_and(|b| b.iter().all(|v| v.is_finite()) && !self.ground(*b));
        let all: Vec<usize> = (0..things.len()).filter(|i| usable(*i)).take(MAX_THINGS).collect();
        let at = |i: usize| boxes.get(i).copied().unwrap_or(NOTHING);
        let kind = |i: usize| things.get(i).copied().unwrap_or(Thing::Note(usize::MAX));
        let mut sets = Sets((0..things.len()).collect());

        // Rules and boxes that touch are one table or drawing.
        let mut shapes: Vec<usize> = all.iter().copied().filter(|i| matches!(kind(*i), Thing::Shape(_))).collect();
        shapes.sort_by(|a, b| at(*a)[1].total_cmp(&at(*b)[1]));
        for (k, a) in shapes.iter().enumerate() {
            for b in shapes.iter().skip(k + 1).take_while(|b| at(**b)[1] <= at(*a)[3] + TOUCH) {
                if meet(wide(at(*a), TOUCH / 2.0), wide(at(*b), TOUCH / 2.0), 0.0) {
                    sets.join(*a, *b);
                }
            }
        }
        let mut drawings: HashMap<usize, (Box4, Vec<usize>)> = HashMap::new();
        for i in &shapes {
            let drawing = drawings.entry(sets.of(*i)).or_insert((NOTHING, Vec::new()));
            drawing.0 = join(drawing.0, at(*i));
            drawing.1.push(*i);
        }
        // A drawing with rules between its edges is a table; it holds what stands in it. So does a box, unless
        // the paragraph stands in it too.
        let mut home: Option<usize> = None;
        let mut holders: Vec<usize> = Vec::new();
        let mut order: Vec<_> = drawings.into_iter().collect();
        order.sort_by_key(|(root, _)| *root);
        for (root, (bounds, members)) in &order {
            let square = members.iter().all(|i| matches!(kind(*i), Thing::Shape(s) if scene.shapes.get(s).is_some_and(|s| s.square)));
            let table = square && self.ruled(members.iter().map(|i| at(*i)));
            let ours = holds(*bounds, own, 2.0) || (table && holds(*bounds, [own[0], own[1], own[0] + 1.0, own[3]], 2.0));
            if ours && !table {
                holders.extend(members);
                continue;
            }
            if ours {
                home = Some(*root);
            }
            for i in all.iter().filter(|i| !matches!(kind(**i), Thing::Shape(_))) {
                let b = at(*i);
                let centre = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                if centre.0 > bounds[0] && centre.0 < bounds[2] && centre.1 > bounds[1] - 0.5 && centre.1 < bounds[3] + 0.5 {
                    sets.join(*root, *i);
                }
            }
        }
        // Underlines, highlights and pictures go with the text they touch, links and marks with what they lie on.
        for i in all.iter().filter(|i| !matches!(kind(**i), Thing::Block(_))) {
            for j in &all {
                let (a, b) = (at(*i), at(*j));
                if !meet(wide(a, 1.5), wide(b, 1.5), 0.0) {
                    continue;
                }
                let together = match (kind(*i), kind(*j)) {
                    (Thing::Shape(_), Thing::Block(k)) if !holders.contains(i) => {
                        k != self.around.block
                            && rows.iter().any(|r| {
                                r.block == k
                                    && meet(wide(r.covers(), 1.0), wide(a, 0.4), 0.0)
                                    && a[3] - a[1] < (r.size * 2.5).max(b[3] - b[1] + r.size)
                            })
                    }
                    (Thing::Picture(_), Thing::Block(_) | Thing::Shape(_) | Thing::Picture(_)) => {
                        i != j && !holders.contains(j) && meet(a, b, 0.5) && kind(*j) != Thing::Block(self.around.block)
                    }
                    (Thing::Note(_), Thing::Block(_) | Thing::Shape(_) | Thing::Picture(_)) => {
                        !holders.contains(j) && meet(a, b, 0.3) && kind(*j) != Thing::Block(self.around.block)
                    }
                    _ => false,
                };
                if together {
                    sets.join(*i, *j);
                }
            }
        }
        for (label, text) in self.labels() {
            let number = |block: usize| all.iter().copied().find(|i| kind(*i) == Thing::Block(block));
            if let (Some(label), Some(text)) = (number(label), number(text)) {
                sets.join(label, text);
            }
        }
        let table = self.columns(&all, &kind, &mut sets);
        if home.is_none() && table {
            home = all.iter().copied().find(|i| kind(*i) == Thing::Block(self.around.block));
        }
        let home = home.map(|h| sets.of(h));

        let mut units: HashMap<usize, Unit> = HashMap::new();
        for i in &all {
            let thing = kind(*i);
            if thing == Thing::Block(self.around.block) || holders.contains(i) {
                continue;
            }
            let root = sets.of(*i);
            let mut bounds = at(*i);
            let around = Some(root) == home;
            if around {
                // Of the table the paragraph stands in, what is below it.
                if bounds[1] >= self.cut() || (matches!(thing, Thing::Block(_)) && bounds[3] > self.cut() + self.last().1 * 0.3) {
                    continue;
                }
                // Of a rule or box that runs past it, the bottom.
                if bounds[3] > self.cut() {
                    bounds[3] = bounds[1];
                }
            }
            let unit = units.entry(root).or_insert_with(Unit::new);
            unit.around |= around;
            unit.table |= around;
            unit.bounds = join(unit.bounds, bounds);
            match thing {
                Thing::Block(b) => unit.blocks.push(b),
                Thing::Shape(s) => unit.shapes.push(s),
                Thing::Picture(p) => unit.pictures.push(p),
                Thing::Note(n) => unit.notes.push(n),
            }
        }
        // The edges of the table count too, where no cell of it has text.
        if let Some(unit) = home.and_then(|h| units.get_mut(&h)) {
            for i in all.iter().filter(|i| Some(sets.of(**i)) == home) {
                unit.bounds = [unit.bounds[0].min(at(*i)[0]), unit.bounds[1], unit.bounds[2].max(at(*i)[2]), unit.bounds[3]];
            }
        }
        for i in holders {
            let b = at(i);
            if let Thing::Shape(s) = kind(i)
                && b[1] < self.cut()
            {
                units.insert(i, Unit { bounds: [b[0], b[1], b[2], b[1]], shapes: vec![s], around: true, ..Unit::new() });
            }
        }
        let mut order: Vec<(usize, Unit)> = units.into_iter().collect();
        order.sort_by_key(|(root, _)| *root);
        let mut units: Vec<Unit> = order.into_iter().map(|(_, unit)| unit).collect();
        self.foot(&mut units);
        units
    }

    /// The operators whose glyphs read as nothing, and which are in no paragraph for that, where the text nearest to them in
    /// their row is of one of `blocks`: icons, and symbols of fonts that don't say what they show.
    fn unread_beside(&self, blocks: &BTreeSet<usize>) -> BTreeSet<usize> {
        let read: HashSet<usize> = self.around.lines.iter().flat_map(|l| l.ops.iter().copied()).collect();
        let dir = self.around.par.dir;
        let beside = |(op, stand): (&usize, &super::write::Stand)| {
            let (along, across) = to_frame(dir, stand.tm.then(&stand.ctm).apply(0.0, 0.0));
            let away = |r: &super::setting::TextRow| (r.start - along).max(along - r.end).max(0.0);
            let near = self.around.rows.iter().filter(|r| r.along && (r.across - across).abs() < r.size * 0.8 && away(r) < r.size * 5.0);
            let row = near.min_by(|a, b| away(a).total_cmp(&away(b)))?;
            blocks.contains(&row.block).then_some(*op)
        };
        self.stands.iter().filter(|(op, _)| !read.contains(op)).filter_map(beside).collect()
    }

    /// The numbers and bullets that stand by themselves, each with the text it belongs to: what starts in its row, right
    /// after it.
    fn labels(&self) -> Vec<(usize, usize)> {
        let rows = self.around.rows;
        let short = |r: &&super::setting::TextRow| {
            let block = self.around.blocks.get(r.block);
            r.along && block.is_some_and(|b| b.rows.len() == 1 && (1..=6).contains(&b.text.trim().chars().count()))
        };
        let text_of = |label: &super::setting::TextRow| {
            let after = |r: &&super::setting::TextRow| {
                r.along
                    && r.row == 0
                    && r.block != label.block
                    && (r.across - label.across).abs() < 1.5
                    && r.start > label.end - 0.5
                    && r.start - label.end < label.size * 5.0
            };
            rows.iter().filter(after).min_by(|a, b| a.start.total_cmp(&b.start))
        };
        rows.iter().filter(short).filter_map(|label| Some((label.block, text_of(label)?.block))).collect()
    }

    /// Whether shapes with these bounds divide an area into rows or columns.
    fn ruled(&self, boxes: impl Iterator<Item = Box4>) -> bool {
        let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
        let note = |list: &mut Vec<f64>, v: f64| {
            if !list.iter().any(|known| (known - v).abs() < TOUCH) {
                list.push(v);
            }
        };
        for b in boxes {
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            if h > TOUCH {
                [b[0], b[2]].into_iter().for_each(|x| note(&mut xs, x));
            }
            if w > TOUCH {
                [b[1], b[3]].into_iter().for_each(|y| note(&mut ys, y));
            }
        }
        xs.len() + ys.len() > 4
    }

    /// Joins text that stands in rows and columns without rules between them. Says whether the paragraph does.
    fn columns(&self, all: &[usize], kind: &dyn Fn(usize) -> Thing, sets: &mut Sets) -> bool {
        let rows = self.around.rows;
        let number = |block: usize| all.iter().copied().find(|i| kind(*i) == Thing::Block(block));
        let single = |r: &&super::setting::TextRow| r.along && r.row == 0 && !rows.iter().any(|other| other.block == r.block && other.row == 1);
        let mut lines: Vec<Vec<&super::setting::TextRow>> = Vec::new();
        // A bullet or a number goes with its text, and is no cell of its own.
        let labels: HashSet<usize> = self.labels().into_iter().map(|(label, _)| label).collect();
        let mut singles: Vec<_> = rows.iter().filter(single).filter(|r| !labels.contains(&r.block)).collect();
        singles.sort_by(|a, b| b.across.total_cmp(&a.across));
        for row in singles {
            match lines.last_mut().filter(|line| line.first().is_some_and(|first| (first.across - row.across).abs() < 1.0)) {
                Some(line) => line.push(row),
                None => lines.push(vec![row]),
            }
        }
        // What stands at the edge of running text is a row of its column, not a cell. Two columns have rows at one height
        // too. A table in a column can start at its edge.
        let wide = (self.around.page[2] - self.around.page[0]) * 0.25;
        let mut edges: HashMap<i64, (usize, usize)> = HashMap::new();
        for row in rows.iter().filter(|r| r.along && r.start.is_finite()) {
            let edge = edges.entry(row.start.round() as i64).or_default();
            *edge = (edge.0 + 1, edge.1 + usize::from(row.end - row.start > wide));
        }
        let long = (0..self.around.blocks.len()).filter(|b| self.around.blocks.get(*b).is_some_and(|b| b.rows.len() >= 4));
        let long: Vec<f64> = long.map(|b| self.bounds(Thing::Block(b))).filter(|b| b[2] - b[0] > wide).map(|b| b[0]).collect();
        // A wide paragraph of four rows, or six rows at one edge, most of them wide.
        let cell = |r: &&super::setting::TextRow| {
            let at = r.start.round() as i64;
            let (all, wide) = (at - 1..=at + 1).filter_map(|x| edges.get(&x)).fold((0, 0), |sum, edge| (sum.0 + edge.0, sum.1 + edge.1));
            !long.iter().any(|left| (left - r.start).abs() < 1.5) && (all < 6 || wide * 2 < all)
        };
        for line in &mut lines {
            line.sort_by(|a, b| a.start.total_cmp(&b.start));
            let first = line.iter().position(cell).unwrap_or(line.len());
            let mut at = 1..;
            line.retain(|r| at.next() == Some(first) || cell(r));
        }
        lines.retain(|line| line.len() > 1);
        let mut ours = false;
        for pair in lines.windows(2) {
            let [above, below] = pair else { continue };
            let (Some(a), Some(b)) = (above.first(), below.first()) else { continue };
            let near = a.across - b.across < a.size.max(b.size) * 4.0;
            let same = |x: &&super::setting::TextRow, y: &&super::setting::TextRow| (x.start - y.start).abs() < 1.0 || (x.end - y.end).abs() < 1.0;
            let aligned = above.iter().filter(|x| below.iter().any(|y| same(x, y))).count();
            if near && aligned * 2 >= above.len().min(below.len()) && aligned > 0 {
                let members: Vec<usize> = above.iter().chain(below).filter_map(|r| number(r.block)).collect();
                members.windows(2).for_each(|two| {
                    if let [x, y] = two {
                        sets.join(*x, *y);
                    }
                });
                ours |= above.iter().chain(below).any(|r| r.block == self.around.block);
            }
        }
        ours
    }

    /// Marks the foot of the page: its running footer and page number.
    fn foot(&self, units: &mut [Unit]) {
        let page = self.around.page;
        let height = page[3] - page[1];
        // A rule over the foot is part of it.
        let rule = |u: &Unit| u.blocks.is_empty() && u.pictures.is_empty() && u.bounds[3] - u.bounds[1] < 3.0;
        let tops: Vec<Box4> = units.iter().filter(|u| !rule(u)).map(|u| u.bounds).collect();
        let rules: Vec<Box4> = units.iter().filter(|u| rule(u) && u.bounds[2] - u.bounds[0] > (page[2] - page[0]) * 0.25).map(|u| u.bounds).collect();
        let own = self.own();
        for unit in units.iter_mut().filter(|u| !u.around) {
            let shown = |b: &usize| {
                self.around.blocks.get(*b).into_iter().flat_map(|b| &b.lines).filter_map(|i| self.around.lines.get(*i)).flat_map(|l| &l.ops)
            };
            let marked = unit.blocks.iter().any(|b| shown(b).any(|op| self.around.scene.running.contains(op)));
            // Little text near the bottom edge, apart from what is above it.
            let above = tops.iter().copied().chain([own]).filter(|b| b[1] >= unit.bounds[3] - 0.5 && b[0] < unit.bounds[2] && b[2] > unit.bounds[0]);
            let gap = above.map(|b| b[1] - unit.bounds[3]).fold(f64::INFINITY, f64::min);
            let apart = unit.bounds[3] - unit.bounds[1] < self.lead * 2.4 && gap > self.lead * 1.3;
            // Further up it takes more to tell: a rule over it, other text in its line, or a page number.
            let top = unit.bounds[3] - page[1];
            let ruled = || {
                rules
                    .iter()
                    .any(|r| r[1] > unit.bounds[3] - 0.5 && r[1] < unit.bounds[3] + self.lead * 2.0 && r[0] < unit.bounds[2] && r[2] > unit.bounds[0])
            };
            let told = || ruled() || unit.blocks.iter().any(|b| self.in_line(*b) || self.numbers_page(*b));
            unit.fixed = marked || (apart && (top < height * 0.09 || (top < height * 0.16 && !unit.blocks.is_empty() && told())));
        }
        let feet: Vec<Box4> = units.iter().filter(|u| u.fixed).map(|u| u.bounds).collect();
        for unit in units.iter_mut().filter(|u| !u.around && rule(u)) {
            unit.fixed |= feet
                .iter()
                .any(|f| unit.bounds[1] > f[3] - 0.5 && unit.bounds[1] < f[3] + self.lead * 2.0 && f[0] < unit.bounds[2] && f[2] > unit.bounds[0]);
        }
    }

    /// Whether `block` is a row with other text in its line, well apart from it.
    fn in_line(&self, block: usize) -> bool {
        let rows = || self.around.rows.iter().filter(|r| r.along);
        let own = rows().find(|r| r.block == block).filter(|_| rows().filter(|r| r.block == block).count() == 1);
        let far = |a: &super::setting::TextRow, b: &super::setting::TextRow| b.start > a.end + a.size * 2.0 || b.end < a.start - a.size * 2.0;
        own.is_some_and(|own| rows().any(|r| r.block != block && (r.across - own.across).abs() < 1.0 && far(own, r)))
    }

    /// Whether `block` says nothing but the number of the page: `7`, `- 7 -`, `Page 7 of 12`.
    fn numbers_page(&self, block: usize) -> bool {
        let Some(text) = self.around.blocks.get(block).map(|b| b.text.to_lowercase()) else { return false };
        let mut words = text.split(|c: char| c.is_whitespace() || matches!(c, '-' | '\u{2013}' | '\u{2014}' | '/' | '|')).filter(|w| !w.is_empty());
        let number = |w: &str| w.len() <= 4 && w.chars().all(|c| c.is_ascii_digit() || matches!(c, 'i' | 'v' | 'x'));
        text.chars().any(|c| c.is_alphanumeric())
            && words.clone().count() <= 4
            && words.clone().any(number)
            && words.all(|w| number(w) || matches!(w, "page" | "of" | "p."))
    }

    /// The units that move when the paragraph grows by `down` and gaps wider than that and `spare` stay.
    fn push(&self, units: &[Unit], down: f64, spare: f64) -> Option<BTreeSet<usize>> {
        let page = self.around.page;
        let own = self.own();
        let lowest = units.iter().filter(|u| u.fixed).map(|u| u.bounds[1]).fold(own[1], f64::min);
        // Not nearer to the edge of the page than its text comes already, or than printers can take.
        let floor = page[1] + (lowest - page[1]).clamp(6.0, 20.0);
        if own[1] - down < floor {
            return None;
        }
        let across = |a: &Box4, b: &Box4| a[0].max(b[0]) + 1.0 < a[2].min(b[2]);
        let mut moved = BTreeSet::new();
        // What presses down: the paragraph, then everything it moved.
        let mut pressing = vec![[own[0].min(self.right), own[1], own[2].max(self.right), own[3]]];
        while let Some(above) = pressing.pop() {
            for (i, unit) in units.iter().enumerate() {
                let below = unit.bounds[3] <= above[1] + self.last().1 * 0.35;
                if moved.contains(&i) || !below || !across(&above, &unit.bounds) {
                    continue;
                }
                let gap = above[1] - unit.bounds[3];
                // The bottom of a box, or of a cell, comes closer to its text than other text does.
                let needs = if unit.around {
                    spare.min(self.lead * 0.35)
                } else if unit.fixed {
                    spare.min(self.lead * 0.5)
                } else {
                    spare
                };
                if gap >= down + needs {
                    continue;
                }
                if unit.fixed || unit.bounds[1] - down < floor {
                    return None;
                }
                moved.insert(i);
                pressing.push(unit.bounds);
            }
        }
        // Nothing may land on what stays.
        let lands = |from: &Box4| [from[0], from[1] - down, from[2], from[3] - down];
        let stays: Vec<Box4> = units.iter().enumerate().filter(|(i, u)| !moved.contains(i) && !u.around).map(|(_, u)| u.bounds).collect();
        let clear = moved
            .iter()
            .filter_map(|i| units.get(*i))
            .filter(|u| !u.around)
            .all(|u| !stays.iter().any(|s| meet(lands(&u.bounds), *s, 0.5) && !meet(u.bounds, *s, 0.5)));
        clear.then_some(moved)
    }

    /// Adds to `moved` the upright sides of boxes that are drawn line by line, or row by row: they go with the edge, or with
    /// the piece of the side, that they end at.
    fn sides(&self, units: &[Unit], moved: &mut BTreeSet<usize>) {
        let place = |unit: &Unit| {
            let shape = unit.shapes.first().filter(|_| unit.around && !unit.table)?;
            self.around.scene.shapes.get(*shape).map(super::scene::Shape::covers)
        };
        let mut ends: Vec<Box4> = moved.iter().filter_map(|i| place(units.get(*i)?)).collect();
        while let Some(end) = ends.pop() {
            for (i, side) in units.iter().enumerate().filter_map(|(i, unit)| Some((i, place(unit)?))) {
                let meets = side[2] - side[0] < TOUCH && (side[1] - end[3]).abs() < TOUCH && side[0] > end[0] - TOUCH && side[2] < end[2] + TOUCH;
                if meets && moved.insert(i) {
                    ends.push(side);
                }
            }
        }
    }

    /// The clips that go with what they show, or get taller for it.
    fn clips(&self, unseen: &BTreeSet<usize>, shift: &mut Shift) {
        let (scene, down) = (self.around.scene, shift.down);
        let shown = |b: usize| {
            self.around.blocks.get(b).into_iter().flat_map(|b| &b.lines).filter_map(|i| self.around.lines.get(*i)).flat_map(|l| l.ops.iter().copied())
        };
        let moving: HashSet<usize> = shift.blocks.iter().flat_map(|b| shown(*b)).collect();
        // What each clip shows: how far down that ends which goes down, and whether all of it moves.
        let mut users: HashMap<usize, (f64, bool)> = HashMap::new();
        let slack = self.last().1 * 0.3;
        let mut note = |clips: &[usize], bottom: f64, goes: bool, moves: bool| {
            for c in clips {
                let user = users.entry(*c).or_insert((f64::INFINITY, true));
                user.1 &= moves;
                // What the clip cut off before stays cut off.
                if goes && scene.shapes.get(*c).is_some_and(|clip| bottom > clip.bounds[1] - slack) {
                    user.0 = user.0.min(bottom - down);
                }
            }
        };
        let bottoms: HashMap<usize, f64> = self
            .around
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(b, _)| {
                let bottom = self.bounds(Thing::Block(b))[1];
                shown(b).map(move |op| (op, bottom)).collect::<Vec<_>>()
            })
            .collect();
        for (op, clips) in &scene.clips {
            let moves = moving.contains(op);
            let bottom = bottoms.get(op).copied().unwrap_or(f64::INFINITY);
            let ours = shown(self.around.block).any(|own| own == *op);
            note(clips, bottom, moves || ours, moves);
        }
        for (i, shape) in scene.shapes.iter().enumerate().filter(|(_, s)| s.painted()) {
            let (whole, taller) = (shift.shapes.contains(&i), shift.taller.contains_key(&i));
            // White nobody sees is no reason to keep a clip where it is.
            if !unseen.contains(&i) {
                note(&shape.under, shape.covers()[1], whole || taller, whole);
            }
        }
        for (i, picture) in scene.pictures.iter().enumerate() {
            let moves = shift.pictures.contains(&i);
            note(&picture.under, picture.bounds[1], moves, moves);
        }
        for (clip, (bottom, moves)) in users {
            let Some(shape) = scene.shapes.get(clip).filter(|s| !shift.shapes.contains(&clip) && !shift.taller.contains_key(&clip) && !s.painted())
            else {
                continue;
            };
            let own = shape.bounds;
            if moves && own[3] <= self.cut() + self.last().1 * 0.35 {
                shift.shapes.insert(clip);
            } else if own[1] > bottom - 0.5 && shape.square {
                // Its bottom edge alone goes down, corners cut off it included.
                shift.taller.insert(clip, own[1] + ((own[3] - own[1]) / 2.0).min(MITRE));
            }
        }
    }
}

/// Moves what `shift` says, `by` in user space.
pub(super) fn apply(shift: &Shift, by: Move, around: &Around, ops: &[Op], changes: &mut Changes) -> Option<()> {
    let shows = |op: &usize| ops.get(*op).is_some_and(|op| matches!(op.op.as_slice(), b"Tj" | b"TJ" | b"'" | b"\""));
    for block in shift.blocks.iter().filter_map(|b| around.blocks.get(*b)) {
        for op in block.lines.iter().filter_map(|i| around.lines.get(*i)).flat_map(|l| l.ops.iter().copied()).filter(shows) {
            changes.moved.insert(op, by);
        }
    }
    changes.moved.extend(shift.unread.iter().filter(|op| shows(op)).map(|op| (*op, by)));
    let dir = around.par.dir;
    let taller = shift.taller.iter().map(|(s, below)| (*s, *below));
    for (s, below) in shift.shapes.iter().map(|s| (*s, f64::INFINITY)).chain(taller) {
        let shape = around.scene.shapes.get(s)?;
        let back = shape.ctm.invert()?;
        let to = |x: f64, y: f64| {
            let p = shape.ctm.apply(x, y);
            if to_frame(dir, p).1 < below { back.apply(p.0 + by.0, p.1 + by.1) } else { (x, y) }
        };
        for i in shape.ops.clone() {
            let op = ops.get(i)?;
            if let Some(op) = reshaped(op, &to) {
                changes.replaced.insert(i, vec![op]);
            }
        }
    }
    for s in &shift.bared {
        let paints = around.scene.shapes.get(*s)?.ops.end.checked_sub(1)?;
        changes.replaced.insert(paints, vec![Op::new("n", Vec::new())]);
    }
    for p in &shift.pictures {
        let picture = around.scene.pictures.get(*p)?;
        let m = picture.ctm.0;
        let (x, y) = super::super::Matrix([m[0], m[1], m[2], m[3], 0.0, 0.0]).invert()?.apply(by.0, by.1);
        let cm = |x: f64, y: f64| Op::new("cm", [1.0, 0.0, 0.0, 1.0].map(number).into_iter().chain([number(x), number(y)]).collect());
        changes.replaced.insert(picture.op, vec![cm(x, y), ops.get(picture.op)?.clone(), cm(-x, -y)]);
    }
    Some(())
}

/// The path operator `op` with its points where `to` puts them; `None` when it has none.
pub(super) fn reshaped(op: &Op, to: &dyn Fn(f64, f64) -> (f64, f64)) -> Option<Op> {
    let keep = |old: &Object, new: f64| if old.as_f64().is_some_and(|old| (old - new).abs() < 1e-7) { old.clone() } else { number(new) };
    let points = |n: usize| -> Option<Op> {
        let operands = op.operands.get(op.operands.len().checked_sub(n)?..)?;
        let mut out = Vec::with_capacity(n);
        for pair in operands.chunks(2) {
            let [x, y] = pair else { return None };
            let (a, b) = to(x.as_f64()?, y.as_f64()?);
            out.extend([keep(x, a), keep(y, b)]);
        }
        Some(Op::new(std::str::from_utf8(&op.op).ok()?, out))
    };
    match op.op.as_slice() {
        b"m" | b"l" => points(2),
        b"v" | b"y" => points(4),
        b"c" => points(6),
        b"re" => {
            let [x, y, w, h] = op.operands.get(op.operands.len().checked_sub(4)?..)? else { return None };
            let (x0, y0, w0, h0) = (x.as_f64()?, y.as_f64()?, w.as_f64()?, h.as_f64()?);
            let (a, b) = (to(x0, y0), to(x0 + w0, y0 + h0));
            Some(Op::new("re", vec![keep(x, a.0), keep(y, a.1), keep(w, b.0 - a.0), keep(h, b.1 - a.1)]))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "room_tests.rs"]
mod tests;
