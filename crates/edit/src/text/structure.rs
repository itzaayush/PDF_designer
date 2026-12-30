//! Which paragraph of a tagged document each piece of a page's content belongs to.

use super::{Dict, Document, HashMap, Object};

/// Elements that stand inside a paragraph (ISO 32000-2 §14.8.4.7), only wrap what is in them, or are part of an item with
/// its number or bullet.
const INLINE: [&[u8]; 22] = [
    b"NonStruct",
    b"Private",
    b"Lbl",
    b"LBody",
    b"Span",
    b"Quote",
    b"Reference",
    b"BibEntry",
    b"Code",
    b"Link",
    b"Annot",
    b"Em",
    b"Strong",
    b"Sub",
    b"Ruby",
    b"RB",
    b"RT",
    b"RP",
    b"Warichu",
    b"WT",
    b"WP",
    b"Formula",
];
/// Elements that hold paragraphs: text right in one of them says nothing of where a paragraph ends.
/// So does text in a drawing.
const GROUPS: [&[u8]; 16] = [
    b"Document",
    b"DocumentFragment",
    b"Part",
    b"Art",
    b"Sect",
    b"Div",
    b"Aside",
    b"Table",
    b"THead",
    b"TBody",
    b"TFoot",
    b"TR",
    b"L",
    b"TOC",
    b"Figure",
    b"Form",
];
/// How far up the tree, and along a chain of role names or number tree nodes, is looked.
const MAX_DEPTH: usize = 32;
/// The marked-content sequences of a page that are looked up.
const MAX_CONTENT: usize = 50_000;

/// The paragraph each marked-content sequence of `page` is part of, by its `/MCID`. A link or a footnote mark is an element
/// of its own inside its paragraph, and so its text and the text around it are sequences of their own.
pub(super) fn paragraphs(doc: &Document, page: &Dict) -> HashMap<i64, usize> {
    let read = || {
        let key = integer(doc, page.get(b"StructParents")?)?;
        let root = doc.dict(doc.dict(&Object::Ref(doc.root()?))?.get(b"StructTreeRoot")?)?;
        let owners = number(doc, &doc.dict(root.get(b"ParentTree")?)?, key, MAX_DEPTH)?;
        let roles = root.get(b"RoleMap").and_then(|roles| doc.dict(roles)).unwrap_or_default();
        let mut known: HashMap<pdfcraft_cos::ObjRef, Option<usize>> = HashMap::new();
        let mut found = HashMap::new();
        for (id, owner) in owners.as_array()?.iter().enumerate().take(MAX_CONTENT) {
            let Some(element) = owner.as_ref() else { continue };
            let paragraph = *known.entry(element).or_insert_with(|| paragraph(doc, &roles, element));
            if let (Ok(id), Some(paragraph)) = (i64::try_from(id), paragraph) {
                found.insert(id, paragraph);
            }
        }
        Some(found)
    };
    read().unwrap_or_default()
}

/// Numbers from here on are paragraphs of the tree. No operator of a page has one.
const FROM_TREE: usize = usize::MAX / 2;

/// Whether `scope`, the region a piece of text is in, is a paragraph the structure tree told.
pub(super) fn told(scope: Option<usize>) -> bool {
    scope.is_some_and(|scope| scope >= FROM_TREE)
}

/// The element around `element`, or itself, that is no inline one.
fn paragraph(doc: &Document, roles: &Dict, element: pdfcraft_cos::ObjRef) -> Option<usize> {
    let mut at = element;
    for _ in 0..MAX_DEPTH {
        let dict = doc.dict(&Object::Ref(at))?;
        let mut role = dict.name(b"S")?.to_vec();
        for _ in 0..MAX_DEPTH {
            match roles.name(&role) {
                Some(mapped) if !INLINE.contains(&role.as_slice()) && mapped != role.as_slice() => role = mapped.to_vec(),
                _ => break,
            }
        }
        if GROUPS.contains(&role.as_slice()) {
            return None;
        }
        if !INLINE.contains(&role.as_slice()) {
            return FROM_TREE.checked_add(usize::try_from(at.num).ok()?);
        }
        at = dict.get(b"P")?.as_ref()?;
    }
    None
}

fn integer(doc: &Document, value: &Object) -> Option<i64> {
    match doc.resolve(value).as_ref() {
        Object::Int(value) => Some(*value),
        _ => None,
    }
}

/// What number tree `node` holds for `key`.
fn number(doc: &Document, node: &Dict, key: i64, depth: usize) -> Option<Object> {
    let list = |name: &[u8]| node.get(name).map(|list| doc.resolve(list));
    if let Some(pairs) = list(b"Nums") {
        let mut pairs = pairs.as_array()?.chunks(2);
        return pairs.find_map(|pair| match pair {
            [found, value] if integer(doc, found) == Some(key) => Some(doc.resolve(value).as_ref().clone()),
            _ => None,
        });
    }
    let kids = list(b"Kids")?;
    kids.as_array()?.iter().filter_map(|kid| doc.dict(kid)).find_map(|kid| {
        let limits = kid.get(b"Limits").map(|limits| doc.resolve(limits));
        let limits = limits.as_deref().and_then(Object::as_array).map(|limits| limits.iter().map(|limit| integer(doc, limit)).collect::<Vec<_>>());
        let holds = !matches!(limits.as_deref(), Some([Some(low), Some(high)]) if key < *low || key > *high);
        if holds && depth > 0 { number(doc, &kid, key, depth - 1) } else { None }
    })
}
