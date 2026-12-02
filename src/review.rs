//! Review features: tracked changes (list, accept, reject), comments, document
//! comparison and editing restrictions.
//!
//! Tracked changes are recorded by the editing functions in `edit` when
//! `w:trackRevisions` is on; this module reads and resolves them. Everything is
//! stored the way Word stores it (`w:ins`, `w:del`, `w:rPrChange`, paragraph-mark
//! revisions in `w:pPr/w:rPr`, `w:pPrChange`, comment ranges and `comments.xml`,
//! `w:documentProtection`).

use crate::document::{Comment, Comments, Document};
use crate::edit::{self, Pos};
use crate::layout::Story;
use crate::model::{self, Block, Inline, Paragraph, Run, RunItem};
use crate::opc::{self, Package};
use crate::props::{PPR_ORDER, SETTINGS_ORDER};
use crate::xml::{self, Element, Node};

// ---------------------------------------------------------------------------
// Tracked changes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevKind {
    Insert,
    Delete,
    Format,
    ParagraphInsert,
    ParagraphDelete,
    ParagraphFormat,
}

/// One tracked change, located by its paragraph and its index among that paragraph's changes.
#[derive(Clone, Debug)]
pub struct Revision {
    pub story: Story,
    pub path: Vec<usize>,
    /// Caret offset in the paragraph where the change is.
    pub off: usize,
    /// Index among the paragraph's revisions (inline ones in order, then the mark's).
    pub nth: usize,
    pub kind: RevKind,
    pub author: String,
    pub date: String,
    pub text: String,
}

fn who(e: &Element) -> (String, String) {
    (e.attr("w:author").unwrap_or("").to_string(), e.attr("w:date").unwrap_or("").to_string())
}

fn run_text(items: &[Inline]) -> String {
    let mut s = String::new();
    for i in items {
        match i {
            Inline::Run(r) => {
                for it in &r.items {
                    match it {
                        RunItem::Text(t) | RunItem::DelText(t) => s.push_str(t),
                        RunItem::Tab => s.push('\t'),
                        _ => {}
                    }
                }
            }
            Inline::Container { children, .. } => s.push_str(&run_text(children)),
            Inline::Other(_) => {}
        }
    }
    s
}

/// The revisions of one paragraph, in processing order.
fn para_revisions(p: &Paragraph, story: &Story, path: &[usize], out: &mut Vec<Revision>) {
    let mut nth = 0usize;
    fn rec(items: &[Inline], acc: &mut usize, nth: &mut usize, story: &Story, path: &[usize], out: &mut Vec<Revision>) {
        for it in items {
            match it {
                Inline::Container { shell, children } if matches!(shell.name.as_str(), "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom") => {
                    let del = matches!(shell.name.as_str(), "w:del" | "w:moveFrom");
                    let (author, date) = who(shell);
                    out.push(Revision {
                        story: story.clone(),
                        path: path.to_vec(),
                        off: *acc,
                        nth: *nth,
                        kind: if del { RevKind::Delete } else { RevKind::Insert },
                        author,
                        date,
                        text: run_text(children),
                    });
                    *nth += 1;
                    if !del {
                        rec(children, acc, nth, story, path, out);
                    }
                }
                Inline::Container { shell, children } => {
                    if shell.name != "w:del" {
                        rec(children, acc, nth, story, path, out);
                    }
                }
                Inline::Run(r) => {
                    if let Some(ch) = r.rpr.as_ref().and_then(|x| x.child("w:rPrChange")) {
                        let (author, date) = who(ch);
                        out.push(Revision { story: story.clone(), path: path.to_vec(), off: *acc, nth: *nth, kind: RevKind::Format, author, date, text: run_text(&[Inline::Run(r.clone())]) });
                        *nth += 1;
                    }
                    *acc += r.items.iter().map(model::item_len).sum::<usize>();
                }
                Inline::Other(_) => {}
            }
        }
    }
    let mut acc = 0;
    rec(&p.inlines, &mut acc, &mut nth, story, path, out);
    let mark = p.ppr.as_ref().and_then(|x| x.child("w:rPr"));
    for (name, kind) in [("w:ins", RevKind::ParagraphInsert), ("w:del", RevKind::ParagraphDelete)] {
        if let Some(e) = mark.and_then(|r| r.child(name)) {
            let (author, date) = who(e);
            out.push(Revision { story: story.clone(), path: path.to_vec(), off: acc, nth, kind, author, date, text: "¶".into() });
            nth += 1;
        }
    }
    if let Some(e) = p.ppr.as_ref().and_then(|x| x.child("w:pPrChange")) {
        let (author, date) = who(e);
        out.push(Revision { story: story.clone(), path: path.to_vec(), off: 0, nth, kind: RevKind::ParagraphFormat, author, date, text: String::new() });
    }
}

/// Every story that can hold revisions.
fn stories(doc: &Document) -> Vec<Story> {
    let mut v = vec![Story::Body];
    let mut hf: Vec<&String> = doc.header_footers.keys().collect();
    hf.sort();
    v.extend(hf.into_iter().map(|k| Story::HeaderFooter(k.clone())));
    v.extend(doc.footnotes.notes.iter().filter(|n| !n.special).map(|n| Story::Footnote(n.id.clone())));
    v.extend(doc.endnotes.notes.iter().filter(|n| !n.special).map(|n| Story::Endnote(n.id.clone())));
    v
}

/// All tracked changes in a story (or the whole document with `None`), in document order.
pub fn revisions(doc: &Document, story: Option<&Story>) -> Vec<Revision> {
    let mut out = Vec::new();
    let list = match story {
        Some(s) => vec![s.clone()],
        None => stories(doc),
    };
    for s in list {
        let Some(blocks) = edit::blocks_ref(doc, &s) else { continue };
        for path in edit::para_paths(blocks) {
            if let Some(p) = edit::para_in(blocks, &path) {
                para_revisions(p, &s, &path, &mut out);
            }
        }
    }
    out
}

/// Resolve revisions of one paragraph: all of them (`only` = None) or those whose index is
/// in `only`. Returns true when the paragraph should be merged with the next one.
fn resolve_para(p: &mut Paragraph, accept: bool, only: Option<&[usize]>) -> bool {
    let pick = |n: usize| only.is_none_or(|o| o.contains(&n));
    let mut nth = 0usize;
    fn rec(items: &mut Vec<Inline>, nth: &mut usize, accept: bool, pick: &dyn Fn(usize) -> bool) {
        let mut out: Vec<Inline> = Vec::with_capacity(items.len());
        for it in std::mem::take(items) {
            match it {
                Inline::Container { shell, mut children } if matches!(shell.name.as_str(), "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom") => {
                    let del = matches!(shell.name.as_str(), "w:del" | "w:moveFrom");
                    let me = *nth;
                    *nth += 1;
                    if !del {
                        rec(&mut children, nth, accept, pick);
                    }
                    if !pick(me) {
                        out.push(Inline::Container { shell, children });
                        continue;
                    }
                    // Keep the content (accepted insertion, rejected deletion) or drop it.
                    let keep = accept != del;
                    if keep {
                        if del {
                            undelete(&mut children);
                        }
                        out.extend(children);
                    }
                }
                Inline::Container { shell, mut children } => {
                    if shell.name != "w:del" {
                        rec(&mut children, nth, accept, pick);
                    }
                    out.push(Inline::Container { shell, children });
                }
                Inline::Run(mut r) => {
                    if r.rpr.as_ref().is_some_and(|x| x.child("w:rPrChange").is_some()) {
                        let me = *nth;
                        *nth += 1;
                        if pick(me) {
                            let rpr = r.rpr.as_mut().unwrap();
                            if accept {
                                rpr.remove_child("w:rPrChange");
                            } else {
                                let old = rpr.child("w:rPrChange").and_then(|c| c.child("w:rPr")).map(|o| o.children.clone()).unwrap_or_default();
                                rpr.children = old;
                            }
                            if rpr.children.is_empty() {
                                r.rpr = None;
                            }
                        }
                    }
                    out.push(Inline::Run(r));
                }
                o => out.push(o),
            }
        }
        *items = out;
    }
    rec(&mut p.inlines, &mut nth, accept, &pick);
    let mut merge = false;
    for name in ["w:ins", "w:del"] {
        let has = p.ppr.as_ref().and_then(|x| x.child("w:rPr")).is_some_and(|r| r.child(name).is_some());
        if !has {
            continue;
        }
        let me = nth;
        nth += 1;
        if pick(me) {
            if let Some(r) = p.ppr.as_mut().and_then(|x| x.child_mut("w:rPr")) {
                r.remove_child(name);
            }
            // An accepted deleted mark or a rejected inserted mark joins the next paragraph.
            if (name == "w:del") == accept {
                merge = true;
            }
        }
    }
    if p.ppr.as_ref().is_some_and(|x| x.child("w:pPrChange").is_some()) && pick(nth) {
        let ppr = p.ppr.as_mut().unwrap();
        if !accept {
            let old = ppr.child("w:pPrChange").and_then(|c| c.child("w:pPr")).cloned().unwrap_or_else(|| Element::new("w:pPr"));
            let keep: Vec<Element> = ppr.elements().filter(|e| matches!(e.name.as_str(), "w:rPr" | "w:sectPr")).cloned().collect();
            ppr.children = old.children;
            for k in keep {
                ppr.set_child(k, PPR_ORDER);
            }
        }
        ppr.remove_child("w:pPrChange");
    }
    model::merge_revisions(&mut p.inlines);
    p.cleanup();
    merge
}

fn undelete(items: &mut [Inline]) {
    for i in items {
        match i {
            Inline::Run(r) => {
                for it in r.items.iter_mut() {
                    if let RunItem::DelText(t) = it {
                        *it = RunItem::Text(std::mem::take(t));
                    }
                }
            }
            Inline::Container { children, .. } => undelete(children),
            Inline::Other(_) => {}
        }
    }
}

/// Join paragraph `i` of `blocks` with the next paragraph (the later mark's properties win).
fn merge_next(blocks: &mut Vec<Block>, i: usize) {
    if !matches!(blocks.get(i + 1), Some(Block::Paragraph(_))) {
        return;
    }
    let Block::Paragraph(next) = blocks.remove(i + 1) else { return };
    if let Some(Block::Paragraph(p)) = blocks.get_mut(i) {
        p.inlines.extend(next.inlines);
        p.ppr = next.ppr;
        p.cleanup();
    }
}

/// Resolve revisions in `story`: those selected by `select(path, nth, rev)`.
fn resolve(doc: &mut Document, story: &Story, accept: bool, select: &dyn Fn(&Revision) -> bool) -> usize {
    let revs: Vec<Revision> = revisions(doc, Some(story)).into_iter().filter(|r| select(r)).collect();
    if revs.is_empty() {
        return 0;
    }
    let mut by_para: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
    for r in &revs {
        match by_para.iter_mut().find(|(p, _)| *p == r.path) {
            Some((_, v)) => v.push(r.nth),
            None => by_para.push((r.path.clone(), vec![r.nth])),
        }
    }
    // Later paragraphs first, so merges don't shift the paths still to do.
    by_para.sort_by(|a, b| b.0.cmp(&a.0));
    for (path, nths) in by_para {
        let merge = match edit::para_mut(doc, story, &path) {
            Some(p) => resolve_para(p, accept, Some(&nths)),
            None => false,
        };
        if merge
            && let Some(blocks) = edit::blocks_mut(doc, story)
                && let Some(c) = container_of(blocks, &path) {
                    merge_next(c, *path.last().unwrap());
                }
    }
    if accept_rows(doc, story, accept) {
        // Row revisions are only resolved with "all".
    }
    revs.len()
}

/// Table rows marked inserted/deleted (`w:trPr/w:ins|w:del`).
fn accept_rows(doc: &mut Document, story: &Story, accept: bool) -> bool {
    fn rec(blocks: &mut Vec<Block>, accept: bool) -> bool {
        let mut any = false;
        for b in blocks.iter_mut() {
            match b {
                Block::Table(t) => {
                    t.rows.retain_mut(|r| {
                        let model::RowItem::Row(row) = r else { return true };
                        for c in row.cells_mut() {
                            any |= rec(&mut c.blocks, accept);
                        }
                        let Some(trpr) = row.trpr.as_mut() else { return true };
                        for (name, removes) in [("w:ins", !accept), ("w:del", accept)] {
                            if trpr.child(name).is_some() {
                                any = true;
                                trpr.remove_child(name);
                                if removes {
                                    return false;
                                }
                            }
                        }
                        true
                    });
                }
                Block::Sdt { content, .. } => any |= rec(content, accept),
                _ => {}
            }
        }
        blocks.retain(|b| !matches!(b, Block::Table(t) if t.rows.is_empty()));
        any
    }
    match edit::blocks_mut(doc, story) {
        Some(b) => rec(b, accept),
        None => false,
    }
}

fn container_of<'a>(blocks: &'a mut Vec<Block>, path: &[usize]) -> Option<&'a mut Vec<Block>> {
    if path.len() <= 1 {
        return Some(blocks);
    }
    match blocks.get_mut(path[0])? {
        Block::Table(t) if path.len() >= 4 => {
            let model::RowItem::Row(r) = t.rows.get_mut(path[1])? else { return None };
            let model::CellItem::Cell(c) = r.cells.get_mut(path[2])? else { return None };
            container_of(&mut c.blocks, &path[3..])
        }
        Block::Sdt { content, .. } => container_of(content, &path[1..]),
        _ => None,
    }
}

impl Document {
    /// Turn change tracking on or off (`w:trackRevisions`).
    pub fn set_track_revisions(&mut self, on: bool) {
        let mut root = self.aux_root(opc::REL_SETTINGS);
        if on {
            root.set_child(Element::new("w:trackRevisions"), SETTINGS_ORDER);
        } else {
            root.remove_child("w:trackRevisions");
        }
        self.set_aux_root(opc::REL_SETTINGS, &root);
    }

    /// Accept or reject every tracked change in the document. Returns how many there were.
    pub fn resolve_all(&mut self, accept: bool) -> usize {
        let mut n = 0;
        for s in stories(self) {
            n += resolve(self, &s, accept, &|_| true);
        }
        n
    }

    /// Accept or reject one revision (as listed by [`revisions`]).
    pub fn resolve_one(&mut self, rev: &Revision, accept: bool) {
        resolve(self, &rev.story.clone(), accept, &|r| r.path == rev.path && r.nth == rev.nth);
    }

    /// Accept or reject the changes inside a selection.
    pub fn resolve_range(&mut self, a: &Pos, b: &Pos, accept: bool) -> usize {
        let (a, b) = if a.cmp_doc(b) == std::cmp::Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        let inside = |r: &Revision| {
            let after_a = r.path > a.path || (r.path == a.path && r.off >= a.off);
            let before_b = r.path < b.path || (r.path == b.path && r.off <= b.off);
            after_a && before_b
        };
        resolve(self, &a.story.clone(), accept, &inside)
    }
}

/// The revision at or after `pos` (wrapping to the start), for Next / Accept and Move to Next.
pub fn next_revision(doc: &Document, pos: &Pos, forward: bool) -> Option<Revision> {
    let revs = revisions(doc, Some(&pos.story));
    let key = |r: &Revision| (r.path.clone(), r.off);
    let here = (pos.path.clone(), pos.off);
    if forward {
        revs.iter().find(|r| key(r) > here).or(revs.first()).cloned()
    } else {
        revs.iter().rev().find(|r| key(r) < here).or(revs.last()).cloned()
    }
}

/// The revision the caret is on (or right after), if any.
pub fn revision_at(doc: &Document, pos: &Pos) -> Option<Revision> {
    let revs = revisions(doc, Some(&pos.story));
    revs.into_iter().rfind(|r| r.path == pos.path && r.off <= pos.off)
}

// ---------------------------------------------------------------------------
// Comments

const COMMENTS_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";

impl Document {
    fn ensure_comments_part(&mut self) {
        if self.comments.part.is_some() {
            return;
        }
        let path = "word/comments.xml".to_string();
        let root = Element::new("w:comments")
            .with_attr("xmlns:w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main")
            .with_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
        self.package.set(&path, xml::serialize_document(&root, None));
        self.package.ensure_override_content_type(&path, COMMENTS_CT);
        let main = self.main_part.clone();
        let rid = self.package.add_rel(&main, REL_COMMENTS, "comments.xml", false);
        self.rel_targets.insert((main, rid), (path.clone(), false));
        self.comments = Comments { part: Some(path), root: Some(root), decl: None, items: Vec::new(), dirty: true };
        crate::references::ensure_styles(self, &["CommentText", "CommentReference"]);
    }

    /// Comment on the range `a`..`b` (body text, one story). Returns the new comment's id.
    pub fn add_comment(&mut self, a: &Pos, b: &Pos, text: &str, initials: &str) -> String {
        self.ensure_comments_part();
        let (a, b) = if a.cmp_doc(b) == std::cmp::Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        let id = self.new_id().to_string();
        let mark = |name: &str| Inline::Other(Element::new(name).with_attr("w:id", id.as_str()));
        // End first, so the start offset stays valid when both are in one paragraph.
        if let Some(p) = edit::para_mut(self, &b.story, &b.path) {
            let reference = Run {
                rpr: Some(Element::new("w:rPr").with_child(Element::new("w:rStyle").with_attr("w:val", "CommentReference"))),
                items: vec![RunItem::Other(Element::new("w:commentReference").with_attr("w:id", id.as_str()))],
                attrs: Vec::new(),
            };
            p.insert_inline(b.off, Inline::Run(reference));
            p.insert_inline(b.off, mark("w:commentRangeEnd"));
        }
        if let Some(p) = edit::para_mut(self, &a.story, &a.path) {
            p.insert_inline(a.off, mark("w:commentRangeStart"));
        }
        let date = crate::document::now_iso();
        let shell = Element::new("w:comment")
            .with_attr("w:id", id.as_str())
            .with_attr("w:author", self.author.as_str())
            .with_attr("w:date", date.as_str())
            .with_attr("w:initials", initials);
        self.comments.items.push(Comment { id: id.clone(), author: self.author.clone(), initials: initials.to_string(), date, blocks: comment_blocks(text), shell });
        self.comments.dirty = true;
        id
    }

    /// Replace a comment's text.
    pub fn set_comment_text(&mut self, id: &str, text: &str) {
        if let Some(c) = self.comments.items.iter_mut().find(|c| c.id == id) {
            c.blocks = comment_blocks(text);
            self.comments.dirty = true;
        }
    }

    /// Delete a comment and its marks in the text.
    pub fn delete_comment(&mut self, id: &str) {
        for s in stories(self) {
            if let Some(blocks) = edit::blocks_mut(self, &s) {
                strip_comment_marks(blocks, Some(id));
            }
        }
        self.comments.items.retain(|c| c.id != id);
        self.comments.dirty = true;
    }

    pub fn delete_all_comments(&mut self) {
        for s in stories(self) {
            if let Some(blocks) = edit::blocks_mut(self, &s) {
                strip_comment_marks(blocks, None);
            }
        }
        self.comments.items.clear();
        self.comments.dirty = true;
    }
}

fn comment_blocks(text: &str) -> Vec<Block> {
    text.split('\n')
        .enumerate()
        .map(|(i, line)| {
            let mut p = Paragraph::with_style("CommentText");
            if i == 0 {
                p.inlines.push(Inline::Run(Run {
                    rpr: Some(Element::new("w:rPr").with_child(Element::new("w:rStyle").with_attr("w:val", "CommentReference"))),
                    items: vec![RunItem::Other(Element::new("w:annotationRef"))],
                    attrs: Vec::new(),
                }));
            }
            if !line.is_empty() {
                p.inlines.push(Inline::Run(Run { rpr: None, items: vec![RunItem::Text(line.to_string())], attrs: Vec::new() }));
            }
            Block::Paragraph(p)
        })
        .collect()
}

fn strip_comment_marks(blocks: &mut [Block], id: Option<&str>) {
    let hit = |e: &Element| matches!(e.name.as_str(), "w:commentRangeStart" | "w:commentRangeEnd" | "w:commentReference") && id.is_none_or(|i| e.attr("w:id") == Some(i));
    fn inl(items: &mut Vec<Inline>, hit: &dyn Fn(&Element) -> bool) {
        items.retain_mut(|i| match i {
            Inline::Other(e) => !hit(e),
            Inline::Run(r) => {
                r.items.retain(|it| !matches!(it, RunItem::Other(e) if hit(e)));
                !r.items.is_empty()
            }
            Inline::Container { children, .. } => {
                inl(children, hit);
                true
            }
        });
    }
    for b in blocks {
        match b {
            Block::Paragraph(p) => inl(&mut p.inlines, &hit),
            Block::Table(t) => {
                for r in t.rows_mut() {
                    for c in r.cells_mut() {
                        strip_comment_marks(&mut c.blocks, id);
                    }
                }
            }
            Block::Sdt { content, .. } => strip_comment_marks(content, id),
            Block::Other(_) => {}
        }
    }
}

/// Where each comment is: (id, start of its range, position of its reference mark).
pub fn comment_anchors(doc: &Document) -> Vec<(String, Pos, Pos)> {
    let mut starts: Vec<(String, Pos)> = Vec::new();
    let mut refs: Vec<(String, Pos)> = Vec::new();
    for s in stories(doc).into_iter().filter(|s| !matches!(s, Story::Footnote(_) | Story::Endnote(_))) {
        let Some(blocks) = edit::blocks_ref(doc, &s) else { continue };
        for path in edit::para_paths(blocks) {
            let Some(p) = edit::para_in(blocks, &path) else { continue };
            fn rec(items: &[Inline], acc: &mut usize, del: bool, f: &mut dyn FnMut(&Element, usize)) {
                for i in items {
                    match i {
                        Inline::Other(e) => f(e, *acc),
                        Inline::Run(r) => {
                            for it in &r.items {
                                if let RunItem::Other(e) = it {
                                    f(e, *acc);
                                }
                                if !del {
                                    *acc += model::item_len(it);
                                }
                            }
                        }
                        Inline::Container { shell, children } => rec(children, acc, del || shell.name == "w:del", f),
                    }
                }
            }
            let mut acc = 0;
            rec(&p.inlines, &mut acc, false, &mut |e, off| {
                let pos = Pos { story: s.clone(), path: path.clone(), off };
                match e.name.as_str() {
                    "w:commentRangeStart" => starts.push((e.attr("w:id").unwrap_or("").to_string(), pos)),
                    "w:commentReference" => refs.push((e.attr("w:id").unwrap_or("").to_string(), pos)),
                    _ => {}
                }
            });
        }
    }
    refs.into_iter()
        .map(|(id, r)| {
            let start = starts.iter().find(|(i, _)| *i == id).map(|(_, p)| p.clone()).unwrap_or_else(|| r.clone());
            (id, start, r)
        })
        .collect()
}

/// Drop entries for deleted comments from the Word 2013+ comment extension parts.
pub fn prune_comment_extensions(pkg: &mut Package, main: &str, comments: &Comments) {
    let mut ids: Vec<String> = Vec::new();
    for c in &comments.items {
        for b in &c.blocks {
            if let Block::Paragraph(p) = b
                && let Some((_, v)) = p.attrs.iter().find(|(k, _)| k == "w14:paraId") {
                    ids.push(v.clone());
                }
        }
    }
    for r in pkg.rels(main) {
        if !(r.rel_type.ends_with("/commentsExtended") || r.rel_type.ends_with("/commentsIds") || r.rel_type.ends_with("/commentsExtensible")) {
            continue;
        }
        let path = Package::resolve_target(main, &r.target);
        let Some(x) = pkg.get_xml(&path) else { continue };
        let mut root = x.root;
        let n = root.children.len();
        root.children.retain(|n| match n {
            Node::Element(e) => match e.attr_local("paraId") {
                Some(pid) => ids.iter().any(|i| i == pid),
                None => true,
            },
            _ => true,
        });
        if root.children.len() != n {
            pkg.set(&path, xml::serialize_document(&root, x.decl.as_deref()));
        }
    }
}

// ---------------------------------------------------------------------------
// Compare

/// Longest-common-subsequence alignment of two sequences: (Some(i), Some(j)) = equal,
/// (Some(i), None) = only in `a`, (None, Some(j)) = only in `b`.
fn align<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(Option<usize>, Option<usize>)> {
    let (mut pre, mut suf) = (0, 0);
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut out: Vec<(Option<usize>, Option<usize>)> = (0..pre).map(|i| (Some(i), Some(i))).collect();
    let (n, m) = (am.len(), bm.len());
    if n * m <= 4_000_000 {
        let mut dp = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * (m + 1) + j] = if am[i] == bm[j] { dp[(i + 1) * (m + 1) + j + 1] + 1 } else { dp[(i + 1) * (m + 1) + j].max(dp[i * (m + 1) + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && am[i] == bm[j] {
                out.push((Some(pre + i), Some(pre + j)));
                i += 1;
                j += 1;
            } else if j < m && (i == n || dp[i * (m + 1) + j + 1] >= dp[(i + 1) * (m + 1) + j]) {
                out.push((None, Some(pre + j)));
                j += 1;
            } else {
                out.push((Some(pre + i), None));
                i += 1;
            }
        }
    } else {
        out.extend((0..n).map(|i| (Some(pre + i), None)));
        out.extend((0..m).map(|j| (None, Some(pre + j))));
    }
    out.extend((0..suf).map(|k| (Some(a.len() - suf + k), Some(b.len() - suf + k))));
    out
}

fn block_key(b: &Block) -> String {
    match b {
        Block::Paragraph(p) => format!("p:{}", p.plain_text()),
        other => format!("x:{}", model::block_to_xml(other).to_xml()),
    }
}

/// Words, spaces and punctuation as separate tokens.
fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(c.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A copy of `p` with all its content and its mark marked as a tracked insertion or deletion.
fn whole(p: &Paragraph, rev: &Element, insert: bool) -> Paragraph {
    let mut p = p.clone();
    let len = p.char_len();
    if insert {
        p.wrap_inserted(0, len, rev);
    } else {
        p.mark_deleted(0, len, rev);
    }
    edit::mark_paragraph(&mut p, rev.clone());
    p
}

/// Word-level diff of two versions of a paragraph, as one paragraph with tracked changes.
fn diff_para(old: &Paragraph, new: &Paragraph, ins: &Element, del: &Element) -> Paragraph {
    let (to, tn) = (tokens(&old.plain_text()), tokens(&new.plain_text()));
    let mut p = Paragraph { ppr: new.ppr.clone(), inlines: Vec::new(), attrs: Vec::new() };
    let (mut oo, mut no) = (0usize, 0usize);
    let push = |p: &mut Paragraph, text: &str, rpr: Option<Element>, kind: u8| {
        let mut items = Vec::new();
        for (k, part) in text.split('\t').enumerate() {
            if k > 0 {
                items.push(RunItem::Tab);
            }
            if !part.is_empty() {
                items.push(if kind == 2 { RunItem::DelText(part.to_string()) } else { RunItem::Text(part.to_string()) });
            }
        }
        let run = Inline::Run(Run { rpr: rpr.map(|mut r| {
            r.remove_child("w:rPrChange");
            r
        }), items, attrs: Vec::new() });
        match kind {
            0 => p.inlines.push(run),
            1 => p.inlines.push(Inline::Container { shell: ins.clone(), children: vec![run] }),
            _ => p.inlines.push(Inline::Container { shell: del.clone(), children: vec![run] }),
        }
    };
    for (i, j) in align(&to, &tn) {
        match (i, j) {
            (Some(i), Some(_)) => {
                let t = &to[i];
                push(&mut p, t, new.rpr_at(no + 1), 0);
                oo += t.chars().count();
                no += t.chars().count();
            }
            (None, Some(j)) => {
                let t = &tn[j];
                push(&mut p, t, new.rpr_at(no + 1), 1);
                no += t.chars().count();
            }
            (Some(i), None) => {
                let t = &to[i];
                push(&mut p, t, old.rpr_at(oo + 1), 2);
                oo += t.chars().count();
            }
            _ => {}
        }
    }
    model::merge_revisions(&mut p.inlines);
    p.cleanup();
    p
}

/// Compare two documents: the result is the revised document with the differences from
/// the original shown as tracked changes by `author`.
pub fn compare(original: &Document, revised: &Document, author: &str) -> Document {
    let mut out = revised.clone();
    out.author = author.to_string();
    out.next_id = 0;
    let ins = out.revision("w:ins");
    let del = out.revision("w:del");
    let (ka, kb): (Vec<String>, Vec<String>) = (original.body.iter().map(block_key).collect(), revised.body.iter().map(block_key).collect());
    let ops = align(&ka, &kb);
    let mut body = Vec::new();
    let mut k = 0;
    while k < ops.len() {
        if let (Some(_), Some(j)) = ops[k] {
            body.push(revised.body[j].clone());
            k += 1;
            continue;
        }
        // A stretch of changes: pair removed paragraphs with added ones (modified
        // paragraphs get a word-level diff); the rest are whole deletions/insertions.
        let mut dels = Vec::new();
        let mut adds = Vec::new();
        while k < ops.len() && !matches!(ops[k], (Some(_), Some(_))) {
            match ops[k] {
                (Some(i), None) => dels.push(i),
                (None, Some(j)) => adds.push(j),
                _ => {}
            }
            k += 1;
        }
        let plain = |b: &Block| matches!(b, Block::Paragraph(p) if !p.plain_text().contains('\u{FFFC}'));
        let pairs = dels.len().min(adds.len());
        for n in 0..dels.len().max(adds.len()) {
            match (dels.get(n), adds.get(n)) {
                (Some(&i), Some(&j)) if n < pairs && plain(&original.body[i]) && plain(&revised.body[j]) => {
                    if let (Block::Paragraph(op), Block::Paragraph(np)) = (&original.body[i], &revised.body[j]) {
                        body.push(Block::Paragraph(diff_para(op, np, &ins, &del)));
                    }
                }
                (d, a) => {
                    if let Some(Block::Paragraph(p)) = d.map(|&i| &original.body[i]) {
                        body.push(Block::Paragraph(whole(p, &del, false)));
                    }
                    match a.map(|&j| &revised.body[j]) {
                        Some(Block::Paragraph(p)) => body.push(Block::Paragraph(whole(p, &ins, true))),
                        Some(other) => body.push(other.clone()),
                        None => {}
                    }
                }
            }
        }
    }
    if body.is_empty() {
        body.push(Block::Paragraph(Paragraph::new()));
    }
    out.body = body;
    out.path = None;
    out.name_hint = Some("Compare Result".into());
    out
}

// ---------------------------------------------------------------------------
// Restrict editing

fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The ISO/IEC 29500 password hash: SHA-512 over salt + UTF-16LE password, then
/// `spin` rounds of SHA-512 over (hash + round number).
fn password_hash(password: &str, salt: &[u8], spin: u32) -> Vec<u8> {
    use sha2::{Digest, Sha512};
    let pw: Vec<u8> = password.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut h = Sha512::new();
    h.update(salt);
    h.update(&pw);
    let mut hash = h.finalize().to_vec();
    for i in 0..spin {
        let mut h = Sha512::new();
        h.update(&hash);
        h.update(i.to_le_bytes());
        hash = h.finalize().to_vec();
    }
    hash
}

impl Document {
    /// Restrict editing (`edit` = readOnly, comments, trackedChanges or forms), optionally
    /// with a password; `None` stops the protection.
    pub fn set_protection(&mut self, edit: Option<(&str, &str)>) {
        let mut root = self.aux_root(opc::REL_SETTINGS);
        match edit {
            None => root.remove_child("w:documentProtection"),
            Some((mode, password)) => {
                let mut e = Element::new("w:documentProtection").with_attr("w:edit", mode).with_attr("w:enforcement", "1");
                if !password.is_empty() {
                    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
                    let salt: Vec<u8> = {
                        use sha2::{Digest, Sha512};
                        Sha512::digest(seed.to_le_bytes())[..16].to_vec()
                    };
                    let spin = 100_000;
                    e.set_attr("w:algorithmName", "SHA-512");
                    e.set_attr("w:hashValue", b64(&password_hash(password, &salt, spin)));
                    e.set_attr("w:saltValue", b64(&salt));
                    e.set_attr("w:spinCount", spin.to_string());
                }
                root.set_child(e, SETTINGS_ORDER);
                // Tracked-changes protection means tracking is on.
                if mode == "trackedChanges" {
                    root.set_child(Element::new("w:trackRevisions"), SETTINGS_ORDER);
                }
            }
        }
        self.set_aux_root(opc::REL_SETTINGS, &root);
    }

    /// Does `password` unlock the current protection? (True when it has no password.)
    pub fn protection_password_ok(&self, password: &str) -> bool {
        let root = self.aux_root(opc::REL_SETTINGS);
        let Some(p) = root.child("w:documentProtection") else { return true };
        let (Some(hash), Some(salt)) = (p.attr("w:hashValue").or(p.attr("w:hash")), p.attr("w:saltValue").or(p.attr("w:salt"))) else { return true };
        use base64::Engine;
        let (Ok(hash), Ok(salt)) = (base64::engine::general_purpose::STANDARD.decode(hash), base64::engine::general_purpose::STANDARD.decode(salt)) else { return false };
        let spin = p.attr("w:spinCount").or(p.attr("w:cryptSpinCount")).and_then(|v| v.parse().ok()).unwrap_or(100_000);
        password_hash(password, &salt, spin) == hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with(text: &str) -> Document {
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        edit::insert_text(&mut d, &at, text, None);
        d
    }

    fn text(d: &Document) -> String {
        d.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn tracked_typing_and_deleting() {
        let mut d = doc_with("Hello world");
        d.set_track_revisions(true);
        d.author = "Tester".into();
        let p = Pos::body(vec![0], 5);
        edit::insert_text(&mut d, &p, " big", None);
        assert_eq!(text(&d), "Hello big world");
        let revs = revisions(&d, None);
        assert_eq!(revs.len(), 1);
        assert_eq!((revs[0].kind, revs[0].text.as_str(), revs[0].author.as_str()), (RevKind::Insert, " big", "Tester"));
        // Deleting "world" hides it (a tracked deletion); deleting own insertion removes it.
        edit::delete_range(&mut d, &Pos::body(vec![0], 10), &Pos::body(vec![0], 15));
        assert_eq!(text(&d), "Hello big ");
        edit::delete_range(&mut d, &Pos::body(vec![0], 6), &Pos::body(vec![0], 9));
        assert_eq!(text(&d), "Hello  ");
        let kinds: Vec<RevKind> = revisions(&d, None).iter().map(|r| r.kind).collect();
        assert_eq!(kinds, vec![RevKind::Insert, RevKind::Delete]);
        // Reject all brings back the original.
        let mut r = d.clone();
        r.resolve_all(false);
        assert_eq!(text(&r), "Hello world");
        d.resolve_all(true);
        assert_eq!(text(&d), "Hello  ");
        assert!(revisions(&d, None).is_empty());
    }

    #[test]
    fn tracked_paragraph_marks() {
        let mut d = doc_with("OneTwo");
        d.set_track_revisions(true);
        let next = edit::split_paragraph(&mut d, &Pos::body(vec![0], 3));
        assert_eq!(text(&d), "One|Two");
        assert_eq!(revisions(&d, None)[0].kind, RevKind::ParagraphInsert);
        let mut r = d.clone();
        r.resolve_all(false);
        assert_eq!(text(&r), "OneTwo");
        // Backspace right after a tracked Enter just takes it back.
        edit::backspace(&mut d, &next);
        assert_eq!(text(&d), "OneTwo");
        assert!(revisions(&d, None).is_empty());
        // Deleting a real paragraph mark is tracked, and accepting joins the paragraphs.
        let mut d = doc_with("A\nB");
        d.set_track_revisions(true);
        edit::backspace(&mut d, &Pos::body(vec![1], 0));
        assert_eq!(text(&d), "A|B");
        assert_eq!(revisions(&d, None)[0].kind, RevKind::ParagraphDelete);
        d.resolve_all(true);
        assert_eq!(text(&d), "AB");
    }

    #[test]
    fn tracked_formatting_and_single_resolve() {
        let mut d = doc_with("Bold me");
        d.set_track_revisions(true);
        edit::format_runs(&mut d, &Pos::body(vec![0], 0), &Pos::body(vec![0], 4), &|r| edit::set_toggle(r, "w:b", true));
        let revs = revisions(&d, None);
        assert_eq!(revs.len(), 1);
        assert_eq!(revs[0].kind, RevKind::Format);
        d.resolve_one(&revs[0], false);
        let rp = d.resolver().run("Normal", edit::para(&d, &Pos::body(vec![0], 1)).unwrap().rpr_at(1).as_ref(), None);
        assert!(!rp.bold);
        // The saved file keeps tracked changes in Word's form.
        edit::insert_text(&mut d, &Pos::body(vec![0], 0), "X", None);
        let x = model::block_to_xml(&d.body[0]).to_xml();
        assert!(x.contains("<w:ins ") && x.contains("w:author=\"Author\""), "{x}");
    }

    #[test]
    fn comments_round_trip() {
        let mut d = doc_with("Comment on this word");
        let id = d.add_comment(&Pos::body(vec![0], 11), &Pos::body(vec![0], 15), "Check this", "AB");
        assert_eq!(text(&d), "Comment on this word");
        let anchors = comment_anchors(&d);
        assert_eq!(anchors.len(), 1);
        assert_eq!((anchors[0].1.off, anchors[0].2.off), (11, 15));
        let pkg = d.to_package();
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write(&mut buf).unwrap();
        let mut d2 = Document::from_package(Package::from_bytes(buf.into_inner()).unwrap()).unwrap();
        assert_eq!(d2.comments.items.len(), 1);
        assert_eq!(d2.comments.items[0].text(), "Check this");
        d2.set_comment_text(&id, "Changed\nTwo lines");
        assert_eq!(d2.comments.items[0].text(), "Changed\nTwo lines");
        d2.delete_comment(&id);
        assert!(comment_anchors(&d2).is_empty() && d2.comments.items.is_empty());
    }

    #[test]
    fn compare_marks_differences() {
        let a = doc_with("The quick brown fox\nSame line\nRemoved line");
        let b = doc_with("The slow brown fox jumps\nSame line\nNew line");
        let c = compare(&a, &b, "Comparer");
        assert_eq!(text(&c), "The slow brown fox jumps|Same line|New line");
        let revs = revisions(&c, None);
        assert!(revs.iter().any(|r| r.kind == RevKind::Delete && r.text == "quick"));
        assert!(revs.iter().any(|r| r.kind == RevKind::Insert && r.text == "slow"));
        let mut acc = c.clone();
        acc.resolve_all(true);
        assert_eq!(text(&acc), "The slow brown fox jumps|Same line|New line");
        let mut rej = c.clone();
        rej.resolve_all(false);
        assert_eq!(text(&rej), "The quick brown fox|Same line|Removed line");
    }

    #[test]
    fn protection_password() {
        let mut d = Document::new_blank();
        d.set_protection(Some(("readOnly", "secret")));
        assert_eq!(d.settings.protection.as_deref(), Some("readOnly"));
        assert!(d.protection_password_ok("secret"));
        assert!(!d.protection_password_ok("wrong"));
        d.set_protection(None);
        assert_eq!(d.settings.protection, None);
    }
}
