//! Find and Replace: text search over the body's paragraphs with Word's options.

use crate::document::Document;
use crate::edit::{self, Pos};

/// Home ▸ Find ▸ Advanced Find options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindOpts {
    pub match_case: bool,
    /// Only matches with no letter or digit right before or after them.
    pub whole_words: bool,
}

fn fold(c: char, opts: FindOpts) -> char {
    if opts.match_case { c } else { c.to_lowercase().next().unwrap_or(c) }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn matches_at(text: &[char], needle: &[char], i: usize, opts: FindOpts) -> bool {
    if i + needle.len() > text.len() || !text[i..i + needle.len()].iter().zip(needle).all(|(a, b)| fold(*a, opts) == fold(*b, opts)) {
        return false;
    }
    if opts.whole_words {
        let before = i.checked_sub(1).map(|k| text[k]);
        let after = text.get(i + needle.len()).copied();
        if before.is_some_and(is_word_char) || after.is_some_and(is_word_char) {
            return false;
        }
    }
    true
}

/// The first match in `text` starting at or after `from`.
pub fn find_forward(text: &[char], needle: &[char], from: usize, opts: FindOpts) -> Option<usize> {
    if needle.is_empty() || needle.len() > text.len() {
        return None;
    }
    (from..=text.len() - needle.len()).find(|&i| matches_at(text, needle, i, opts))
}

/// The last match in `text` that ends at or before `before`.
pub fn find_backward(text: &[char], needle: &[char], before: usize, opts: FindOpts) -> Option<usize> {
    if needle.is_empty() || needle.len() > text.len() || before < needle.len() {
        return None;
    }
    let last = (before - needle.len()).min(text.len() - needle.len());
    (0..=last).rev().find(|&i| matches_at(text, needle, i, opts))
}

fn para_chars(doc: &Document, path: &[usize]) -> Vec<char> {
    edit::para_in(&doc.body, path).map(|p| p.plain_text()).unwrap_or_default().chars().collect()
}

/// The next match after `from` (or before it when `back`), wrapping around the document.
/// Returns the match as (start, end).
pub fn find_next(doc: &Document, needle: &str, from: &Pos, back: bool, opts: FindOpts) -> Option<(Pos, Pos)> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() {
        return None;
    }
    let paths = edit::para_paths(&doc.body);
    let n = paths.len();
    if n == 0 {
        return None;
    }
    let si = paths.iter().position(|p| *p == from.path).unwrap_or(0);
    for k in 0..=n {
        let pi = if back { (si + n * 2 - k) % n } else { (si + k) % n };
        let path = &paths[pi];
        let text = para_chars(doc, path);
        let hit = match (back, k) {
            (false, 0) => find_forward(&text, &needle, from.off, opts),
            (false, _) => find_forward(&text, &needle, 0, opts),
            (true, 0) => find_backward(&text, &needle, from.off, opts),
            (true, _) => find_backward(&text, &needle, text.len(), opts),
        };
        if let Some(i) = hit {
            // The last round revisits the start paragraph from the other side: only matches not seen yet.
            if k == n && ((!back && i >= from.off) || (back && i + needle.len() <= from.off)) {
                continue;
            }
            return Some((Pos::body(path.clone(), i), Pos::body(path.clone(), i + needle.len())));
        }
    }
    None
}

/// Every match in the body, in document order.
pub fn find_all(doc: &Document, needle: &str, opts: FindOpts) -> Vec<(Pos, Pos)> {
    let needle: Vec<char> = needle.chars().collect();
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    for path in edit::para_paths(&doc.body) {
        let text = para_chars(doc, &path);
        let mut from = 0;
        while let Some(i) = find_forward(&text, &needle, from, opts) {
            out.push((Pos::body(path.clone(), i), Pos::body(path.clone(), i + needle.len())));
            from = i + needle.len();
        }
    }
    out
}

/// Replace every match; each replacement takes the formatting of the text it replaces.
/// Returns how many were made.
pub fn replace_all(doc: &mut Document, needle: &str, with: &str, opts: FindOpts) -> usize {
    let nlen = needle.chars().count();
    let wlen = with.chars().count();
    let nchars: Vec<char> = needle.chars().collect();
    if nlen == 0 {
        return 0;
    }
    let mut count = 0;
    for path in edit::para_paths(&doc.body) {
        let mut from = 0;
        loop {
            let text = para_chars(doc, &path);
            let Some(i) = find_forward(&text, &nchars, from, opts) else { break };
            let rpr = edit::para_in(&doc.body, &path).and_then(|p| p.rpr_at(i + 1));
            let a = Pos::body(path.clone(), i);
            edit::delete_range(doc, &a, &Pos::body(path.clone(), i + nlen));
            if wlen > 0 {
                edit::insert_text(doc, &a, with, rpr);
            }
            count += 1;
            // Carry on after the replacement, so a replacement that contains the search text
            // (cat → cats) is never searched again.
            from = i + wlen;
            if count > 100_000 {
                return count;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn options() {
        let t = c("Cat cat catalog concat CAT");
        let any = FindOpts::default();
        let case = FindOpts { match_case: true, ..any };
        let whole = FindOpts { whole_words: true, ..any };
        assert_eq!(find_forward(&t, &c("cat"), 0, any), Some(0));
        assert_eq!(find_forward(&t, &c("cat"), 0, case), Some(4));
        assert_eq!(find_forward(&t, &c("cat"), 5, whole), Some(23));
        assert_eq!(find_backward(&t, &c("cat"), t.len(), case), Some(19));
        assert_eq!(find_backward(&t, &c("cat"), 3, any), Some(0));
        assert_eq!(find_backward(&t, &c("cat"), 2, any), None);
    }

    #[test]
    fn replace_all_and_wrap_around() {
        let mut doc = Document::new_blank();
        let at = edit::start_of_doc(&doc);
        let at = edit::insert_text(&mut doc, &at, "cat and cat", None);
        let at = edit::split_paragraph(&mut doc, &at);
        edit::insert_text(&mut doc, &at, "a Cat", None);
        // A replacement that contains the search text replaces every match once.
        assert_eq!(replace_all(&mut doc, "cat", "cats", FindOpts::default()), 3);
        let t: Vec<String> = edit::para_paths(&doc.body).iter().map(|p| edit::para_in(&doc.body, p).unwrap().plain_text()).collect();
        assert_eq!(t, vec!["cats and cats", "a cats"]);
        // Forward from the last match wraps to the first; backward from the first wraps to the last.
        let opts = FindOpts { match_case: true, whole_words: true };
        let (a, _) = find_next(&doc, "cats", &Pos::body(vec![1], 6), false, opts).unwrap();
        assert_eq!(a, Pos::body(vec![0], 0));
        let (a, _) = find_next(&doc, "cats", &Pos::body(vec![0], 0), true, opts).unwrap();
        assert_eq!(a, Pos::body(vec![1], 2));
        assert_eq!(find_all(&doc, "cats", opts).len(), 3);
        assert!(find_next(&doc, "dog", &Pos::body(vec![0], 0), false, opts).is_none());
    }
}
