//! Writing an edit into the page's operators. An operator whose text stays where it is stays as it
//! is. One whose text only moves keeps its bytes, and the operator that places it is changed. Only
//! an operator that gains, loses or splits text is written again, in the state it was in: its
//! font, colour, spacing, marked content and clip are the ones around it.

use super::super::interp::Shown;
use super::super::lines::show_side_effects;
use super::super::{Dict, HashMap, Matrix, Object, Op, PdfString};
use super::read::Paragraph;

/// A move in user space.
pub(super) type Move = (f64, f64);

/// What an edit does to the operators of a page.
#[derive(Default)]
pub(super) struct Changes {
    /// Text that is drawn elsewhere, by operator.
    pub(super) moved: HashMap<usize, Move>,
    /// Text that is written again: what each operator shows instead.
    pub(super) redrawn: HashMap<usize, Vec<Piece>>,
    /// Operators that go before one that stays or moves.
    pub(super) before: HashMap<usize, Vec<Op>>,
    /// Operators written instead of others, or none.
    pub(super) replaced: HashMap<usize, Vec<Op>>,
}

/// A glyph in the text space of its operator, from where the operator started.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Piece {
    pub(super) x: f64,
    pub(super) y: f64,
    /// Raised above its baseline, in text space.
    pub(super) rise: f64,
    pub(super) code: Vec<u8>,
    /// Its font, when it is not the operator's.
    pub(super) font: Option<String>,
    /// How far it moves the pen.
    pub(super) advance: f64,
    /// Operators that go right before it, and right after it: marks around it.
    pub(super) opens: Vec<Op>,
    pub(super) closes: Vec<Op>,
}

/// Where an operator that shows text stands.
#[derive(Clone, Debug)]
pub(super) struct Stand {
    pub(super) tm: Matrix,
    pub(super) tlm: Matrix,
    pub(super) ctm: Matrix,
    pub(super) font: String,
    pub(super) size: f64,
    pub(super) scale: f64,
    pub(super) rise: f64,
    /// How far it moves the pen, in text space.
    pub(super) advance: f64,
}

impl Stand {
    pub(super) fn of(s: &Shown) -> Self {
        let font = String::from_utf8_lossy(&s.font).into_owned();
        Self { tm: s.tm, tlm: s.tlm, ctm: s.state.ctm, font, size: s.state.size, scale: s.state.scale, rise: s.state.rise, advance: s.advance }
    }

    /// Where it starts from its line matrix, in text space.
    fn pen(&self) -> Option<f64> {
        let back = linear(&self.tlm).invert()?;
        let (x, y) = back.apply(self.tm.0[4] - self.tlm.0[4], self.tm.0[5] - self.tlm.0[5]);
        (x.is_finite() && y.abs() < 1e-6 * (1.0 + x.abs())).then_some(x)
    }

    /// A move of user space in its text space.
    pub(super) fn inward(&self, by: Move) -> Option<Move> {
        let (x, y) = linear(&self.tm.then(&self.ctm)).invert()?.apply(by.0, by.1);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }
}

fn linear(m: &Matrix) -> Matrix {
    Matrix([m.0[0], m.0[1], m.0[2], m.0[3], 0.0, 0.0])
}

/// A number as it is written: rounding must not show, whatever the scale it is used at.
pub(super) fn number(v: f64) -> Object {
    let rounded = (v * 1e5).round() / 1e5;
    if rounded.fract() == 0.0 && rounded.abs() < 1e15 { Object::Int(rounded as i64) } else { Object::Real(rounded) }
}

fn written(v: f64) -> f64 {
    (v * 1e5).round() / 1e5
}

fn td(x: f64, y: f64) -> Op {
    Op::new("Td", vec![number(x), number(y)])
}

fn shows(op: &Op) -> bool {
    matches!(op.op.as_slice(), b"Tj" | b"TJ" | b"'" | b"\"")
}

fn places(op: &Op) -> bool {
    matches!(op.op.as_slice(), b"Td" | b"TD" | b"Tm" | b"T*")
}

/// Whether what operator `op` shows can go elsewhere or be written again, as [`patches`] does.
pub(super) fn changeable(ops: &[Op], stands: &HashMap<usize, Stand>, op: usize) -> bool {
    let Some(begin) = ops.get(..op).and_then(|before| before.iter().rposition(|op| op.is("BT"))) else { return false };
    let end = ops.iter().skip(op).position(|op| op.is("ET")).map_or(ops.len(), |i| op + i);
    let plain = ops.get(begin..end).is_some_and(|ops| !ops.iter().any(|op| op.is("q") || op.is("Q") || op.is("cm")));
    plain && stands.get(&op).is_some_and(|s| s.pen().is_some() && s.inward((0.0, 0.0)).is_some())
}

/// The operators written instead of each changed one, or `None` when the page draws its text in a way this
/// can't change.
pub(super) fn patches(ops: &[Op], stands: &HashMap<usize, Stand>, changes: Changes) -> Option<HashMap<usize, Vec<Op>>> {
    let Changes { moved, redrawn, mut before, replaced } = changes;
    let mut out = replaced;
    let mut from = 0;
    while let Some(begin) = ops.iter().skip(from).position(|op| op.is("BT")).map(|i| from + i) {
        let end = ops.iter().skip(begin).position(|op| op.is("ET")).map_or(ops.len(), |i| begin + i);
        from = end.max(begin + 1);
        let changed = |i: &usize| moved.contains_key(i) || redrawn.contains_key(i);
        if !(begin..end).any(|i| changed(&i)) {
            continue;
        }
        if ops.get(begin..end)?.iter().any(|op| op.is("q") || op.is("Q") || op.is("cm")) {
            return None;
        }
        // How far the line matrix is from where the page had it, in user space.
        let mut now: Move = (0.0, 0.0);
        for i in begin..end {
            let op = ops.get(i)?;
            // The next text placed by this operator, and where it goes.
            let next = (i + 1..end)
                .take_while(|i| !ops.get(*i).is_some_and(|op| places(op) || op.is("'") || op.is("\"")))
                .find(|i| ops.get(*i).is_some_and(shows));
            let want = |i: usize| if redrawn.contains_key(&i) { None } else { Some(moved.get(&i).copied().unwrap_or((0.0, 0.0))) };
            if places(op) {
                let absolute = op.is("Tm");
                let to = match next {
                    Some(next) => want(next).unwrap_or(if absolute { (0.0, 0.0) } else { now }),
                    None if absolute => (0.0, 0.0),
                    None => now,
                };
                if absolute {
                    if to != (0.0, 0.0) {
                        let [a, b, c, d, e, f] = op.nums::<6>()?;
                        let ctm = stands.get(&next?)?.ctm;
                        let (x, y) = linear(&ctm).invert()?.apply(to.0, to.1);
                        out.insert(
                            i,
                            vec![Op::new("Tm", [a, b, c, d].map(Object::Real).into_iter().map(tidy).chain([number(e + x), number(f + y)]).collect())],
                        );
                    }
                } else if to != now {
                    let (x, y) = stands.get(&next?)?.inward((to.0 - now.0, to.1 - now.1))?;
                    out.insert(
                        i,
                        match op.nums::<2>().filter(|_| op.is("Td")) {
                            Some([tx, ty]) => vec![td(tx + x, ty + y)],
                            None => vec![op.clone(), td(x, y)],
                        },
                    );
                }
                now = to;
                continue;
            }
            if !shows(op) {
                continue;
            }
            // What `'` and `"` do besides showing text comes first; the text itself is then shown by `Tj`.
            let mut lead = show_side_effects(op);
            let moves_line = !lead.is_empty();
            let plain = || if moves_line { Op::new("Tj", op.operands.last().cloned().into_iter().collect()) } else { op.clone() };
            let stand = stands.get(&i);
            // Whether the next text in the line starts where this one leaves the pen. Text that goes elsewhere is placed anew.
            let follows = next.is_some_and(|next| match redrawn.get(&next) {
                Some(pieces) => !stands.get(&next).is_some_and(|stand| steps_first(stand, pieces, now)),
                None => want(next).is_none_or(|to| to == now),
            });
            if let Some(pieces) = redrawn.get(&i) {
                let stand = stand?;
                lead.extend(before.remove(&i).unwrap_or_default());
                lead.extend(redraw(stand, pieces, stand.inward(now)?, moves_line, follows)?);
                out.insert(i, lead);
                continue;
            }
            let to = want(i).unwrap_or(now);
            let mut marks = before.remove(&i).unwrap_or_default();
            if to == now {
                if !marks.is_empty() {
                    lead.append(&mut marks);
                    lead.push(plain());
                    out.insert(i, lead);
                }
                continue;
            }
            // Text placed by the pen alone, or by its own line move.
            let stand = stand?;
            let (x, y) = stand.inward((to.0 - now.0, to.1 - now.1))?;
            let pen = if moves_line { 0.0 } else { stand.pen()? };
            lead.push(td(pen + x, y));
            lead.append(&mut marks);
            lead.push(plain());
            lead.push(td(-written(pen + x), -written(y)));
            if follows {
                lead.extend(adjust(stand, pen + stand.advance)?);
            }
            out.insert(i, lead);
        }
    }
    Some(out)
}

/// A number of the source written again.
fn tidy(v: Object) -> Object {
    match v {
        Object::Real(v) if v.fract() == 0.0 && v.abs() < 1e15 => Object::Int(v as i64),
        other => other,
    }
}

/// A step along the line this small is not written, in thousandths of the size.
const NO_STEP: f64 = 0.005;

/// Whether `pieces`, written where `stand` stood while its line matrix is moved by `now`, start with a move of their own.
fn steps_first(stand: &Stand, pieces: &[Piece], now: Move) -> bool {
    pieces
        .first()
        .zip(stand.inward(now))
        .is_some_and(|(piece, now)| (piece.y - now.1).abs() > 1e-5 || (1000.0 * (piece.x - now.0) / (stand.size * stand.scale)).abs() > NO_STEP)
}

/// Moves the pen by `x` without showing anything.
fn adjust(stand: &Stand, x: f64) -> Option<Option<Op>> {
    let em = stand.size * stand.scale;
    let n = -1000.0 * x / em;
    if !n.is_finite() {
        return None;
    }
    Some((n.abs() > NO_STEP).then(|| Op::new("TJ", vec![Object::Array(vec![number(n)])])))
}

/// The operators that show `pieces` where `stand` stood. `now`: how far its line matrix has moved, in its text space.
fn redraw(stand: &Stand, pieces: &[Piece], now: Move, fresh: bool, follows: bool) -> Option<Vec<Op>> {
    let em = stand.size * stand.scale;
    if em.abs() < 1e-12 {
        return None;
    }
    let start = if fresh { 0.0 } else { stand.pen()? };
    let mut out = Vec::new();
    // Where the line matrix is from the one the operator met, and the pen from there.
    let (mut line, mut pen) = ((0.0, 0.0), start);
    let mut font: Option<&str> = None;
    let mut rise = 0.0;
    let mut text: Vec<Object> = Vec::new();
    let flush = |text: &mut Vec<Object>, out: &mut Vec<Op>| match std::mem::take(text) {
        text if text.is_empty() => {}
        text if matches!(text.as_slice(), [Object::String(_)]) => out.push(Op::new("Tj", text)),
        text => out.push(Op::new("TJ", vec![Object::Array(text)])),
    };
    for piece in pieces {
        let (x, y) = (start + piece.x - now.0, piece.y - now.1);
        let n = -1000.0 * (x - pen) / em;
        if !n.is_finite() {
            return None;
        }
        let steps = n.abs() > NO_STEP;
        // A step to the first glyph is a move of its own: before the text of an array it would read as a space.
        if (y - line.1).abs() > 1e-5 || (steps && text.is_empty()) {
            flush(&mut text, &mut out);
            let (dx, dy) = (written(x - line.0), written(y - line.1));
            out.push(td(dx, dy));
            line = (line.0 + dx, line.1 + dy);
            pen = line.0;
        } else if steps {
            text.push(number(n));
            pen -= written(n) / 1000.0 * em;
        }
        if !piece.opens.is_empty() {
            flush(&mut text, &mut out);
            out.extend(piece.opens.iter().cloned());
        }
        if piece.font.as_deref() != font {
            flush(&mut text, &mut out);
            font = piece.font.as_deref();
            out.push(Op::new("Tf", vec![Object::name(font.unwrap_or(&stand.font)), number(stand.size)]));
        }
        if (piece.rise - rise).abs() > 1e-6 {
            flush(&mut text, &mut out);
            rise = piece.rise;
            out.push(Op::new("Ts", vec![number(stand.rise + rise)]));
        }
        match text.last_mut() {
            Some(Object::String(last)) => last.bytes.extend_from_slice(&piece.code),
            _ => text.push(string(&piece.code)),
        }
        pen += piece.advance;
        if !piece.closes.is_empty() {
            flush(&mut text, &mut out);
            out.extend(piece.closes.iter().cloned());
        }
    }
    flush(&mut text, &mut out);
    if font.is_some() {
        out.push(Op::new("Tf", vec![Object::name(&stand.font), number(stand.size)]));
    }
    if rise != 0.0 {
        out.push(Op::new("Ts", vec![number(stand.rise)]));
    }
    if line != (0.0, 0.0) {
        out.push(td(-line.0, -line.1));
        pen = 0.0;
    }
    if follows {
        out.extend(adjust(stand, start + stand.advance - pen)?);
    }
    Some(out)
}

/// `code` as producers write it: two-byte codes in hexadecimal.
fn string(code: &[u8]) -> Object {
    let mut string = PdfString::literal(code.to_vec());
    string.hex = code.len() > 1;
    Object::String(string)
}

/// The `BDC` operator `op` with `text` as what its content reads as. `properties` are the page's named lists.
pub(super) fn reads_as(op: &Op, text: &str, properties: &dyn Fn(&[u8]) -> Option<Dict>) -> Option<Op> {
    let mut list = match op.operands.get(1)? {
        Object::Dict(list) => list.clone(),
        Object::Name(name) => properties(name)?,
        _ => return None,
    };
    list.set(b"ActualText".to_vec(), Object::String(PdfString::text(text)));
    Some(Op::new("BDC", vec![op.operands.first()?.clone(), Object::Dict(list)]))
}

/// The marker of a break an earlier edit wrote right before operator `op`: its two operators.
pub(super) fn break_marker(ops: &[Op], op: usize) -> Option<[usize; 2]> {
    let near = op.saturating_sub(4)..op;
    let open =
        near.rev().find(|i| ops.get(*i).is_some_and(|op| (op.is("BMC") || op.is("BDC")) && matches!(op.name(0), Some(b"PCSoft" | b"PCHard"))))?;
    ops.get(open + 1).filter(|op| op.is("EMC")).map(|_| [open, open + 1])
}

/// The empty marker of a break before a row: `/PCSoft` where the text wrapped, with the spaces it took, `/PCHard`
/// where a break was typed.
pub(super) fn mark_break(wrapped: Option<usize>) -> [Op; 2] {
    let open = match wrapped {
        Some(gap) => {
            let mut properties = Dict::new();
            properties.set(b"N".to_vec(), Object::Int(i64::try_from(gap).unwrap_or(1)));
            Op::new("BDC", vec![Object::name("PCSoft"), Object::Dict(properties)])
        }
        None => Op::new("BMC", vec![Object::name("PCHard")]),
    };
    [open, Op::new("EMC", vec![])]
}

/// Marks around a shaped word, which say what it reads as.
pub(super) fn mark_word(text: &str) -> [Op; 2] {
    let mut properties = Dict::new();
    properties.set(b"ActualText".to_vec(), Object::String(PdfString::text(text)));
    [Op::new("BDC", vec![Object::name("Span"), Object::Dict(properties)]), Op::new("EMC", vec![])]
}

/// The shows of `par` that `/ActualText` of operator `span` stands for.
pub(super) fn spanned(par: &Paragraph, span: usize) -> impl Iterator<Item = usize> + '_ {
    par.shows.iter().enumerate().filter(move |(_, s)| s.span == Some(span)).map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcraft_content::{parse, serialize_ops};

    fn stands(ops: &[Op]) -> HashMap<usize, Stand> {
        // Ten units a letter, at size 10.
        let (mut tm, mut tlm) = (Matrix::IDENTITY, Matrix::IDENTITY);
        let mut out = HashMap::new();
        for (i, op) in ops.iter().enumerate() {
            match op.op.as_slice() {
                b"BT" => (tm, tlm) = (Matrix::IDENTITY, Matrix::IDENTITY),
                b"Tm" => {
                    tlm = Matrix(op.nums::<6>().unwrap());
                    tm = tlm;
                }
                b"Td" => {
                    let [x, y] = op.nums::<2>().unwrap();
                    tlm = Matrix::translate(x, y).then(&tlm);
                    tm = tlm;
                }
                b"Tj" => {
                    let Some(Object::String(s)) = op.operands.last() else { panic!() };
                    let advance = s.bytes.len() as f64 * 10.0;
                    let stand = Stand { tm, tlm, ctm: Matrix::IDENTITY, font: "F1".into(), size: 10.0, scale: 1.0, rise: 0.0, advance };
                    out.insert(i, stand);
                    tm = Matrix::translate(advance, 0.0).then(&tm);
                }
                _ => {}
            }
        }
        out
    }

    fn apply(content: &str, change: impl FnOnce(&[usize], &mut Changes)) -> String {
        let ops = parse(content.as_bytes()).ops;
        let at: Vec<usize> = ops.iter().enumerate().filter(|(_, op)| shows(op)).map(|(i, _)| i).collect();
        let mut changes = Changes::default();
        change(&at, &mut changes);
        let mut patches = patches(&ops, &stands(&ops), changes).unwrap();
        let ops: Vec<Op> = ops.into_iter().enumerate().flat_map(|(i, op)| patches.remove(&i).unwrap_or_else(|| vec![op])).collect();
        String::from_utf8(serialize_ops(&ops)).unwrap().split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn piece(x: f64, y: f64, code: u8) -> Piece {
        Piece { x, y, rise: 0.0, code: vec![code], font: None, advance: 10.0, opens: vec![], closes: vec![] }
    }

    #[test]
    fn text_that_moves_keeps_its_operator_and_text_after_it_its_place() {
        // An absolute place is changed itself.
        assert_eq!(apply("BT 1 0 0 1 72 700 Tm (ab) Tj ET", |at, c| c.moved.extend([(at[0], (0.0, -14.0))])), "BT 1 0 0 1 72 686 Tm (ab) Tj ET");
        // A relative one too, and the next goes back.
        assert_eq!(
            apply("BT 72 700 Td (ab) Tj 0 -20 Td (cd) Tj 0 -20 Td (ef) Tj ET", |at, c| c.moved.extend([(at[1], (3.0, -14.0))])),
            "BT 72 700 Td (ab) Tj 3 -34 Td (cd) Tj -3 -6 Td (ef) Tj ET"
        );
        // Text on the same line, placed by the pen, is moved on its own.
        assert_eq!(
            apply("BT 72 700 Td (ab) Tj (cd) Tj (ef) Tj ET", |at, c| c.moved.extend([(at[1], (0.0, -14.0))])),
            "BT 72 700 Td (ab) Tj 20 -14 Td (cd) Tj -20 14 Td [-4000] TJ (ef) Tj ET"
        );
        // The pen goes back only for text that starts where it was.
        assert_eq!(
            apply("BT 72 700 Td (ab) Tj (cd) Tj (ef) Tj (gh) Tj ET", |at, c| {
                c.moved.extend([(at[1], (0.0, -14.0)), (at[2], (0.0, -14.0))]);
            }),
            "BT 72 700 Td (ab) Tj 20 -14 Td (cd) Tj -20 14 Td 40 -14 Td (ef) Tj -40 14 Td [-6000] TJ (gh) Tj ET"
        );
        assert_eq!(
            apply("BT 72 700 Td (ab) Tj (cd) Tj ET", |at, c| {
                c.redrawn.insert(at[0], vec![piece(0.0, 0.0, b'a')]);
                c.redrawn.insert(at[1], vec![piece(-10.0, 0.0, b'c')]);
            }),
            "BT 72 700 Td (a) Tj 10 0 Td (c) Tj -10 0 Td ET"
        );
    }

    #[test]
    fn an_operator_whose_text_splits_leaves_the_text_after_it_where_it_was() {
        let split = apply("BT 72 700 Td (abc) Tj (z) Tj ET", |at, c| {
            c.redrawn.insert(at[0], vec![piece(0.0, 0.0, b'a'), piece(12.0, 0.0, b'b'), piece(0.0, -14.0, b'c')]);
        });
        assert_eq!(split, "BT 72 700 Td [(a) -200 (b)] TJ 0 -14 Td (c) Tj 0 14 Td [-3000] TJ (z) Tj ET");
        // Nothing relies on the pen after the last text of a line.
        let last = apply("BT 72 700 Td (abc) Tj ET", |at, c| drop(c.redrawn.insert(at[0], vec![piece(0.0, 0.0, b'a')])));
        assert_eq!(last, "BT 72 700 Td (a) Tj ET");
    }

    #[test]
    fn a_letter_of_another_font_leaves_the_font_as_it_was() {
        let other = Piece { font: Some("PCCut0".into()), code: vec![0, 1], advance: 7.0, ..piece(10.0, 0.0, 0) };
        let out = apply("BT /F1 10 Tf 72 700 Td (ab) Tj ET", |at, c| {
            drop(c.redrawn.insert(at[0], vec![piece(0.0, 0.0, b'a'), other, piece(17.0, 0.0, b'b')]))
        });
        assert_eq!(out, "BT /F1 10 Tf 72 700 Td (a) Tj /PCCut0 10 Tf <0001> Tj /F1 10 Tf (b) Tj ET");
    }
}
