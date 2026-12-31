//! What a page draws besides text, measured along and across the lines of one paragraph.

use std::ops::Range;
use std::sync::Arc;

use super::super::interp::to_frame;
use super::super::{Dict, Document, HashMap, HashSet, Matrix, Object, Op};

/// `[along0, across0, along1, across1]`: for upright text a box in user space.
pub(super) type Box4 = [f64; 4];

pub(super) const NOTHING: Box4 = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];

pub(super) fn join(a: Box4, b: Box4) -> Box4 {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Whether two boxes share more than `reach` both ways.
pub(super) fn meet(a: Box4, b: Box4, reach: f64) -> bool {
    a[0].max(b[0]) + reach < a[2].min(b[2]) && a[1].max(b[1]) + reach < a[3].min(b[3])
}

/// The box around `points` (user space) in the frame of `dir`.
pub(super) fn bounds(dir: (f64, f64), points: impl IntoIterator<Item = (f64, f64)>) -> Box4 {
    points.into_iter().map(|p| to_frame(dir, p)).fold(NOTHING, |b, (x, y)| join(b, [x, y, x, y]))
}

/// What two boxes share: nothing when they lie apart.
fn shared(a: Box4, b: Box4) -> Box4 {
    let both = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if both[0] <= both[2] && both[1] <= both[3] { both } else { NOTHING }
}

fn corners([x0, y0, x1, y1]: [f64; 4]) -> [(f64, f64); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// The box a rectangle of `m`'s space has in the frame of `dir`.
pub(super) fn placed(dir: (f64, f64), m: &Matrix, rect: [f64; 4]) -> Box4 {
    bounds(dir, corners(rect).map(|(x, y)| m.apply(x, y)))
}

/// A path the page paints or clips with.
#[derive(Clone, Debug)]
pub(super) struct Shape {
    /// The operators that build it, up to the one that paints it.
    pub(super) ops: Range<usize>,
    pub(super) ctm: Matrix,
    /// Its points, without the width of its line.
    pub(super) bounds: Box4,
    /// What can be seen of it: the clips it is drawn in cut it off. Browsers paint a small box as one as large as the page
    /// behind a small clip.
    shown: Box4,
    /// It is filled with white.
    pub(super) white: bool,
    /// Every edge runs along or across the text.
    pub(super) square: bool,
    pub(super) filled: bool,
    pub(super) stroked: bool,
    pub(super) clips: bool,

    /// The clips it is drawn in, indexes into [`Scene::shapes`].
    pub(super) under: Arc<Vec<usize>>,
}

impl Shape {
    pub(super) fn painted(&self) -> bool {
        self.filled || self.stroked
    }

    /// What it covers.
    pub(super) fn covers(&self) -> Box4 {
        self.shown
    }
}

/// An image, a form or a shading.
#[derive(Clone, Debug)]
pub(super) struct Picture {
    pub(super) op: usize,
    pub(super) ctm: Matrix,
    pub(super) bounds: Box4,
    pub(super) under: Arc<Vec<usize>>,
}

#[derive(Default)]
pub(super) struct Scene {
    pub(super) shapes: Vec<Shape>,
    pub(super) pictures: Vec<Picture>,
    /// For each operator that shows text: the clips (indexes into [`Scene::shapes`]) it is drawn in.
    pub(super) clips: HashMap<usize, Arc<Vec<usize>>>,
    /// The operators that show running headers and footers.
    pub(super) running: HashSet<usize>,
}

/// Whether `op`, which sets the colour of fills, sets white. `counted` says whether the numbers of `sc` and `scn` are light or
/// ink as those of the colour spaces every page has are, and is kept up to date.
fn sets_white(doc: &Document, resources: &Dict, op: &Op, counted: &mut bool) -> bool {
    let light = |numbers: &[f64]| numbers.iter().all(|n| *n >= 0.999);
    let numbers: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
    let all = numbers.len() == op.operands.len();
    match (op.op.as_slice(), numbers.as_slice()) {
        (b"cs", _) => {
            let named = |name: &[u8]| matches!(name, b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK" | b"ICCBased" | b"CalRGB" | b"CalGray");
            let space = op.name(0).and_then(|name| {
                let space = resources.get(b"ColorSpace").and_then(|s| doc.dict(s)).and_then(|s| s.get(name).map(|s| doc.resolve(s)));
                let kind =
                    space.as_deref().and_then(|s| s.as_array().and_then(|a| a.first()).or(Some(s))).and_then(Object::as_name).map(<[u8]>::to_vec);
                kind.or_else(|| Some(name.to_vec()))
            });
            *counted = space.is_some_and(|space| named(&space));
            false
        }
        (b"g", [_]) | (b"rg", [_, _, _]) => light(&numbers),
        (b"sc" | b"scn", [_] | [_, _, _]) if all && *counted => light(&numbers),
        (b"k", [_, _, _, _]) => numbers.iter().all(|n| *n <= 0.001),
        (b"sc" | b"scn", [_, _, _, _]) if all && *counted => numbers.iter().all(|n| *n <= 0.001),
        _ => false,
    }
}

/// More paths than this are left where they are.
const MAX_SHAPES: usize = 20_000;
/// The edges of a clip slant by less than this, in points, where it cuts the corners of a line.
pub(super) const MITRE: f64 = 2.0;

#[derive(Default)]
struct Path {
    from: Option<usize>,
    points: Vec<(f64, f64)>,
    at: (f64, f64),
    start: (f64, f64),
    /// How far its edges are from running along or across the text, in points.
    slant: f64,
    clips: bool,
}

impl Path {
    fn to(&mut self, dir: (f64, f64), p: (f64, f64)) {
        let (a, b) = (to_frame(dir, self.at), to_frame(dir, p));
        self.slant = self.slant.max((a.0 - b.0).abs().min((a.1 - b.1).abs()));
        self.points.push(p);
        self.at = p;
    }
}

impl Scene {
    /// Reads the page whose joined operators are `ops`, for text that runs in direction `dir`.
    pub(super) fn read(doc: &Document, ops: &[Op], resources: &Dict, dir: (f64, f64)) -> Self {
        let mut scene = Self::default();
        let mut held = None;
        let none = Dict::new();
        let objects = super::super::resource_dict(doc, resources, b"XObject", &mut held).unwrap_or(&none);
        let mut held_states = None;
        let states = super::super::resource_dict(doc, resources, b"ExtGState", &mut held_states).unwrap_or(&none);
        // The matrix, the width of lines, the clips, whether fills are white, and whether their numbers say so.
        let mut now: (Matrix, f64, Arc<Vec<usize>>, bool, bool) = (Matrix::IDENTITY, 1.0, Arc::default(), false, true);
        let mut saved = Vec::new();
        let mut path = Path::default();
        // For each open marked-content sequence, whether it is a running header or footer.
        let mut running: Vec<bool> = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            match op.op.as_slice() {
                b"BMC" | b"BDC" => {
                    let list = match op.operands.get(1) {
                        Some(Object::Dict(list)) => Some(list.clone()),
                        Some(Object::Name(name)) => resources.get(b"Properties").and_then(|p| doc.dict(p)).and_then(|p| doc.dict(p.get(name)?)),
                        _ => None,
                    };
                    let artifact = op.name(0) == Some(b"Artifact") && list.is_some_and(|l| l.name(b"Type") == Some(b"Pagination"));
                    running.push(artifact || running.last().copied().unwrap_or(false));
                }
                b"EMC" => drop(running.pop()),
                b"q" => saved.push(now.clone()),
                b"Q" => now = saved.pop().unwrap_or(now),
                b"cm" => {
                    if let Some(m) = op.nums::<6>() {
                        now.0 = Matrix(m).then(&now.0);
                    }
                }
                b"w" => now.1 = op.num(0).unwrap_or(now.1),
                b"g" | b"rg" | b"k" | b"cs" | b"sc" | b"scn" => now.3 = sets_white(doc, resources, op, &mut now.4),
                b"gs" => {
                    let params = op.name(0).and_then(|name| states.get(name)).and_then(|p| doc.dict(p));
                    now.1 = params.and_then(|p| doc.resolve(p.get(b"LW")?).as_f64()).unwrap_or(now.1);
                }
                b"m" | b"l" | b"c" | b"v" | b"y" | b"re" => {
                    path.from.get_or_insert(i);
                    let at = |x: f64, y: f64| now.0.apply(x, y);
                    match (op.op.as_slice(), op.nums::<2>(), op.nums::<4>(), op.nums::<6>()) {
                        (b"m", Some([x, y]), ..) => {
                            path.at = at(x, y);
                            path.start = path.at;
                            path.points.push(path.at);
                        }
                        (b"l", Some([x, y]), ..) => path.to(dir, at(x, y)),
                        (b"re", _, Some([x, y, w, h]), _) => {
                            let [a, b, c, d] = corners([x, y, x + w, y + h]).map(|(x, y)| at(x, y));
                            (path.at, path.start) = (a, a);
                            path.points.push(a);
                            [b, c, d, a].into_iter().for_each(|p| path.to(dir, p));
                        }
                        (b"v" | b"y", _, Some([a, b, c, d]), _) => {
                            path.points.extend([at(a, b), at(c, d)]);
                            (path.at, path.slant) = (at(c, d), f64::INFINITY);
                        }
                        (b"c", _, _, Some([a, b, c, d, e, f])) => {
                            path.points.extend([at(a, b), at(c, d), at(e, f)]);
                            (path.at, path.slant) = (at(e, f), f64::INFINITY);
                        }
                        _ => {}
                    }
                }
                b"h" => path.to(dir, path.start),
                b"W" | b"W*" => path.clips = true,
                b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                    let path = std::mem::take(&mut path);
                    let Some(from) = path.from.filter(|_| scene.shapes.len() < MAX_SHAPES) else { continue };
                    let paint = op.op.first().copied().unwrap_or(b'n');
                    let stroked = matches!(paint, b'S' | b's' | b'B' | b'b');
                    let bounds = bounds(dir, path.points);
                    // Half the width of its line, in points.
                    let half = if stroked { now.1.abs() * (now.0.0[0].hypot(now.0.0[1]) + now.0.0[2].hypot(now.0.0[3])) / 4.0 } else { 0.0 };
                    let drawn = [bounds[0] - half, bounds[1] - half, bounds[2] + half, bounds[3] + half];
                    let clips = now.2.iter().filter_map(|c| scene.shapes.get(*c)).filter(|clip| clip.square);
                    let shape = Shape {
                        ops: from..i + 1,
                        ctm: now.0,
                        bounds,
                        shown: clips.fold(drawn, |shown, clip| shared(shown, clip.bounds)),
                        white: now.3,
                        square: path.slant <= if paint == b'n' { MITRE } else { 0.02 },
                        filled: matches!(paint, b'f' | b'F' | b'B' | b'b'),
                        stroked,
                        clips: path.clips,
                        under: now.2.clone(),
                    };
                    if shape.clips {
                        Arc::make_mut(&mut now.2).push(scene.shapes.len());
                    }
                    scene.shapes.push(shape);
                }
                b"Do" => {
                    if let Some(bounds) = op.last_name().and_then(|name| object_bounds(doc, objects.get(name)?, &now.0, dir)) {
                        scene.pictures.push(Picture { op: i, ctm: now.0, bounds, under: now.2.clone() });
                    }
                }
                b"BI" => scene.pictures.push(Picture { op: i, ctm: now.0, bounds: placed(dir, &now.0, [0.0, 0.0, 1.0, 1.0]), under: now.2.clone() }),
                b"sh" => {
                    // A shading fills the clip it is painted in.
                    let clip = now.2.iter().filter_map(|c| scene.shapes.get(*c)).map(|s| s.bounds);
                    let bounds = clip.reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]);
                    scene.pictures.extend(bounds.map(|bounds| Picture { op: i, ctm: now.0, bounds, under: now.2.clone() }));
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    scene.clips.insert(i, now.2.clone());
                    if running.last() == Some(&true) {
                        scene.running.insert(i);
                    }
                }
                _ => {}
            }
        }
        scene
    }

    /// The box the clips of operator `op` leave visible, when it has any.
    pub(super) fn clip_of(&self, op: usize) -> Option<Box4> {
        let clips = self.clips.get(&op)?.iter().filter_map(|c| self.shapes.get(*c)).filter(|s| s.square).map(|s| s.bounds);
        clips.reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])])
    }
}

/// Where the page's object `object` is drawn under `ctm`.
fn object_bounds(doc: &Document, object: &Object, ctm: &Matrix, dir: (f64, f64)) -> Option<Box4> {
    let object = doc.resolve(object);
    let Object::Stream(stream) = &*object else { return None };
    if stream.dict.name(b"Subtype") != Some(b"Form") {
        return Some(placed(dir, ctm, [0.0, 0.0, 1.0, 1.0]));
    }
    let numbers =
        |key: &[u8]| -> Option<Vec<f64>> { doc.resolve(stream.dict.get(key)?).as_array()?.iter().map(|n| doc.resolve(n).as_f64()).collect() };
    let [x0, y0, x1, y1] = <[f64; 4]>::try_from(numbers(b"BBox")?).ok()?;
    let matrix = numbers(b"Matrix").and_then(|m| <[f64; 6]>::try_from(m).ok()).map_or(Matrix::IDENTITY, Matrix);
    Some(placed(dir, &matrix.then(ctm), [x0, y0, x1, y1]))
}
