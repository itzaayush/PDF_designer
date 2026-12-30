//! What an edit keeps: for each character of a draft, the character of the paragraph it is.

use super::super::blocks::kept_words;

/// For each character of `new`, the character of `old` it is; `None` for one that was typed.
/// Words are matched first, so words left alone between two changes stay themselves; within a
/// changed stretch, what it starts and ends with stays. `wraps` says of a character of `old` that
/// it is a line break where the text only wrapped: a space in its place is no change, and where
/// rows were typed next to it, it is one of the breaks typed.
pub(super) fn kept(old: &[char], new: &[char], wraps: impl Fn(usize) -> bool) -> Vec<Option<usize>> {
    let mut of = vec![None; new.len()];
    let (old_words, new_words) = (words(old), words(new));
    let texts = |chars: &[char], words: &[std::ops::Range<usize>]| {
        words.iter().map(|w| chars.get(w.clone()).unwrap_or_default().to_vec()).collect::<Vec<_>>()
    };
    let (a, b) = (texts(old, &old_words), texts(new, &new_words));
    // Past what the word by word comparison takes, only the text around the changes is kept.
    let same = kept_words(&a, &b).unwrap_or_else(|| {
        let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let tail = a.iter().rev().zip(b.iter().rev()).take(a.len().min(b.len()) - head).take_while(|(x, y)| x == y).count();
        let of = |i: usize| if i < head { Some(i) } else { (i >= a.len() - tail).then(|| i + b.len() - a.len()) };
        (0..a.len()).map(of).collect()
    });
    let mut set = |from: usize, to: usize| {
        if let Some(slot) = of.get_mut(to) {
            *slot = Some(from);
        }
    };
    // Where the changed stretch before the next kept word starts.
    let (mut o, mut n) = (0, 0);
    let ends = old_words.iter().zip(same).filter_map(|(word, kept)| Some((word.clone(), new_words.get(kept?)?.clone())));
    for (word, there) in ends.chain([(old.len()..old.len(), new.len()..new.len())]) {
        let (gone, typed) = (old.get(o..word.start).unwrap_or_default(), new.get(n..there.start).unwrap_or_default());
        let head = gone.iter().zip(typed).take_while(|(a, b)| a == b).count();
        let tail = gone.iter().rev().zip(typed.iter().rev()).take(gone.len().min(typed.len()) - head).take_while(|(a, b)| a == b).count();
        (0..head).for_each(|i| set(o + i, n + i));
        (1..=tail).for_each(|i| set(word.start - i, there.start - i));
        (0..word.len()).for_each(|i| set(word.start + i, there.start + i));
        (o, n) = (word.end, there.end);
    }
    // A wrap with a typed row next to it: up to the next break, typed as well, there is only typed text.
    let row_typed = |steps: &mut dyn Iterator<Item = usize>| {
        let mut text = false;
        for i in steps {
            match (new.get(i), of.get(i).copied().flatten()) {
                (Some('\n'), from) => return text && from.is_none(),
                (Some(c), from) if !c.is_whitespace() => match from {
                    Some(_) => return false,
                    None => text = true,
                },
                _ => {}
            }
        }
        false
    };
    let wrap = |i: &usize| new.get(*i) == Some(&'\n') && of.get(*i).copied().flatten().is_some_and(&wraps);
    let typed: Vec<usize> = (0..new.len()).filter(wrap).filter(|i| row_typed(&mut (i + 1..new.len())) || row_typed(&mut (0..*i).rev())).collect();
    for i in typed {
        if let Some(slot) = of.get_mut(i) {
            *slot = None;
        }
    }
    let mut at = vec![None; old.len()];
    for (i, from) in of.iter().enumerate() {
        if let Some(slot) = from.and_then(|from| at.get_mut(from)) {
            *slot = Some(i);
        }
    }
    let there = |i: usize| at.get(i).copied().flatten();
    for i in (0..old.len()).filter(|i| there(*i).is_none() && wraps(*i)) {
        let before = i.checked_sub(1).map_or(Some(None), |i| there(i).map(Some));
        let next = before.map(|before| before.map_or(0, |b| b + 1));
        if let Some(next) = next
            && there(i + 1) == Some(next + 1)
            && new.get(next).is_some_and(|c| *c == ' ')
            && let Some(slot) = of.get_mut(next)
        {
            *slot = Some(i);
        }
    }
    of
}

/// The words and line breaks of `text`, as ranges.
fn words(text: &[char]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, c) in text.iter().enumerate().filter(|(_, c)| !c.is_whitespace() || **c == '\n') {
        match out.last_mut().filter(|last| last.end == i && *c != '\n' && text.get(last.start) != Some(&'\n')) {
            Some(last) => last.end = i + 1,
            None => out.push(i..i + 1),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The draft with what was typed in brackets.
    fn typed(old: &str, new: &str) -> String {
        let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
        let of = kept(&old, &new, |i| old.get(i) == Some(&'\n'));
        let mut out = String::new();
        for (c, from) in new.iter().zip(&of) {
            match from {
                Some(from) => {
                    assert!(old[*from] == *c || (old[*from] == '\n' && *c == ' '));
                    out.push(*c);
                }
                None => out.push_str(&format!("[{c}]")),
            }
        }
        assert!(of.iter().flatten().is_sorted_by(|a, b| a < b), "each once, in order: {of:?}");
        out
    }

    #[test]
    fn only_what_was_typed_is_new() {
        assert_eq!(typed("one two three", "one two three"), "one two three");
        assert_eq!(typed("the team moved", "the team moted"), "the team mo[t]ed");
        assert_eq!(typed("a b c", "a x b c"), "a [x][ ]b c");
        assert_eq!(typed("sold 12 of 30", "sold 13 of 31"), "sold 1[3] of 3[1]");
        assert_eq!(typed("one two three", "one three"), "one three");
        assert_eq!(typed("", "ab"), "[a][b]");
        assert_eq!(typed("ab", ""), "");
        let long: String = (0..90).map(|i| format!("w{i} ")).collect();
        assert_eq!(typed("start end", &format!("start {long}end")).matches('[').count(), long.len());
    }

    #[test]
    fn a_wrap_written_as_a_space_is_no_change() {
        assert_eq!(typed("one\ntwo", "one two"), "one two");
        assert_eq!(typed("one \ntwo", "one two"), "one two");
        // Joined on purpose.
        assert_eq!(typed("one\ntwo", "onetwo"), "one[t]wo".replace("[t]", "t"));
        assert_eq!(typed("one\ntwo", "one\nand two"), "one\n[a][n][d][ ]two");
        // Both words beside it changed.
        assert_eq!(typed("one two\nthree four", "one ten\nsix four"), "one t[e][n]\n[s][i][x] four");
        // Of words alike, the ones in the same row.
        assert_eq!(typed("Alpha first row.\nAlpha next row.", "One.\nAlpha next row."), "[O][n][e].\nAlpha next row.");
    }

    #[test]
    fn rows_typed_beside_a_wrap_leave_no_wrap_there() {
        assert_eq!(typed("one\ntwo", "one\nand\nmore\ntwo"), "one[\n][a][n][d][\n][m][o][r][e][\n]two");
        assert_eq!(typed("a long row\nand end.", "a row\nTwo\nThree"), "a row[\n][T][w][o][\n][T][h][r][e][e]");
        // A row split further on is none, an empty row only splits the text there, and taking a row away leaves a wrap.
        assert_eq!(typed("one\ntwo three", "one\ntwo\nthree"), "one\ntwo[\n]three");
        assert_eq!(typed("one\ntwo", "one\n\ntwo"), "one\n[\n]two");
        assert_eq!(typed("one\ntwo\nthree", "one\nthree"), "one\nthree");
    }
}
