//! Moving several objects of a page by different amounts as one step: Align and Distribute.

use pdfcraft_cos::Document;

use super::{EditableObject, ObjectTarget, editable_objects, move_objects};
use crate::EditError;

/// Moves each object by its own user-space vector as one atomic operation. All targets refer to the inventory of
/// `page` as it is now. A refusal leaves the document untouched.
pub fn arrange_objects(doc: &mut Document, page: usize, moves: &[(ObjectTarget, [f64; 2])]) -> Result<(), EditError> {
    let start = editable_objects(doc, page)?;
    let mut waiting = Vec::new();
    for (target, by) in moves.iter().filter(|(_, by)| *by != [0.0, 0.0]) {
        let object = start.iter().find(|o| o.target == *target);
        waiting.push((object.ok_or_else(|| EditError::Invalid("a selected object no longer exists; select the objects again".into()))?, *by));
    }
    // A paragraph that lands next to one still waiting can join it. The one that was lost goes first then.
    for _ in 0..=waiting.len() {
        let mut work = doc.clone();
        match move_each(&mut work, page, &waiting)? {
            None => {
                *doc = work;
                return Ok(());
            }
            Some(lost) => waiting[..=lost].rotate_right(1),
        }
    }
    Err(EditError::Invalid("these items run together when they are lined up; move them one at a time".into()))
}

/// Moves the objects one after another; returns the position of the first that could not be found any more.
fn move_each(doc: &mut Document, page: usize, moves: &[(&EditableObject, [f64; 2])]) -> Result<Option<usize>, EditError> {
    for (position, (object, by)) in moves.iter().enumerate() {
        // Moving a paragraph can change how the page's text is grouped and numbered.
        let now = editable_objects(doc, page)?;
        let same_place = |o: &EditableObject| o.rect.iter().zip(object.rect).all(|(a, b)| (a - b).abs() < 0.05);
        let Some(here) = now.iter().find(|o| o.target.kind == object.target.kind && o.text == object.text && same_place(o)) else {
            return Ok(Some(position));
        };
        move_objects(doc, page, &[here.target], *by)?;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{reopen, text_page};

    fn labels(spots: &[(&str, f64, f64)]) -> Document {
        text_page(&spots.iter().map(|(text, x, y)| format!("BT /F1 12 Tf {x} {y} Td ({text}) Tj ET\n")).collect::<String>())
    }

    /// Where each label stands: its left edge and its baseline's place, by text.
    fn places(doc: &Document) -> Vec<(String, i64, i64)> {
        let mut all: Vec<_> = editable_objects(doc, 0)
            .unwrap()
            .into_iter()
            .map(|o| (o.text.unwrap_or_default(), o.rect[0].round() as i64, o.rect[1].round() as i64))
            .collect();
        all.sort();
        all
    }

    fn moves(doc: &Document, by: &[(&str, [f64; 2])]) -> Vec<(ObjectTarget, [f64; 2])> {
        let all = editable_objects(doc, 0).unwrap();
        by.iter().map(|(text, by)| (all.iter().find(|o| o.text.as_deref() == Some(*text)).unwrap().target, *by)).collect()
    }

    #[test]
    fn objects_line_up_in_one_step() {
        let mut doc = labels(&[("One", 50.0, 700.0), ("Two", 80.0, 600.0), ("Three", 120.0, 500.0)]);
        let before = places(&doc);
        let by = moves(&doc, &[("One", [0.0, 0.0]), ("Two", [-30.0, 0.0]), ("Three", [-70.0, 0.0])]);
        arrange_objects(&mut doc, 0, &by).unwrap();
        let after = places(&reopen(&doc));
        assert!(after.iter().all(|(_, x, _)| *x == 50), "{after:?}");
        assert!(before.iter().zip(&after).all(|(b, a)| (&b.0, b.2) == (&a.0, a.2)), "same words at the same height: {after:?}");
    }

    /// The first label goes from the top of the page to the bottom, so the others are numbered differently after it.
    #[test]
    fn each_object_is_found_again_after_the_ones_before_it_moved() {
        let mut doc = labels(&[("One", 50.0, 700.0), ("Two", 80.0, 600.0), ("Three", 120.0, 500.0)]);
        let by = moves(&doc, &[("One", [0.0, -400.0]), ("Two", [10.0, 0.0]), ("Three", [-20.0, 5.0])]);
        let start = places(&doc);
        arrange_objects(&mut doc, 0, &by).unwrap();
        let expected: Vec<_> = start
            .into_iter()
            .map(|(text, x, y)| match text.as_str() {
                "One" => (text, x, y - 400),
                "Two" => (text, x + 10, y),
                _ => (text, x - 20, y + 5),
            })
            .collect();
        assert_eq!(places(&reopen(&doc)), expected);
    }

    /// Two labels side by side are stacked into lines of one paragraph.
    #[test]
    fn labels_that_become_one_paragraph_still_land_where_they_should() {
        let mut doc = labels(&[("Left", 50.0, 700.0), ("Right", 300.0, 686.0)]);
        let by = moves(&doc, &[("Left", [0.0, 0.5]), ("Right", [-250.0, 0.0])]);
        arrange_objects(&mut doc, 0, &by).unwrap();
        let rows: Vec<_> = crate::text::text_lines(&reopen(&doc), 0).unwrap().into_iter().map(|l| (l.text, l.rect[0].round() as i64)).collect();
        assert_eq!(rows, [("Left".to_string(), 50), ("Right".to_string(), 50)]);
    }

    #[test]
    fn a_refusal_changes_nothing() {
        let mut doc = labels(&[("One", 50.0, 700.0), ("Two", 80.0, 600.0)]);
        let before = places(&doc);
        let mut by = moves(&doc, &[("One", [5.0, 0.0])]);
        by.push((ObjectTarget { kind: super::super::ObjectKind::Text, index: 9 }, [5.0, 0.0]));
        assert!(arrange_objects(&mut doc, 0, &by).is_err());
        assert_eq!(places(&doc), before);
    }
}
