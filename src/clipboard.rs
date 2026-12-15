//! Copy and paste with formatting. The system clipboard only carries plain text (egui), so
//! the app keeps the formatted copy itself: `copy_fragment` stores the selection as blocks
//! (plus the pictures it shows) next to the plain text it put on the system clipboard, and a
//! paste whose text still matches that plain text uses the formatted copy. Shared by every
//! window of the app; another program's clipboard text just pastes as text.

use crate::document::Document;
use crate::edit::{self, Pos};
use crate::layout::Story;
use crate::model::{self, Block};
use crate::props::PPR_ORDER;
use crate::xml::{Element, Node};
use std::cmp::Ordering;
use std::sync::{Arc, Mutex};

/// How a paste treats the copied formatting (Home ▸ Paste ▸ Paste Options).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteMode {
    /// Everything as copied: run formatting, paragraph styles, tables, pictures.
    KeepSource,
    /// The text takes the formatting where it lands; bold, italic and underline stay.
    Merge,
    /// Plain text.
    TextOnly,
}

/// A formatted copy of a selection.
#[derive(Clone, Debug)]
pub struct Fragment {
    /// The copied blocks; the first and last paragraphs may be partial.
    pub blocks: Vec<Block>,
    /// Pictures the blocks point at: (relationship id in `blocks`, bytes, file extension).
    pub images: Vec<(String, Arc<Vec<u8>>, String)>,
    /// What went on the system clipboard.
    pub text: String,
    /// The first paragraph was copied from its start and the selection went past its end
    /// (or to it): pasting into an empty paragraph then brings its style along.
    pub whole_first: bool,
    /// Links the blocks point at: (relationship id in `blocks`, URL). Like pictures, they get
    /// a relationship of the target part when pasted (another document, a header...).
    pub links: Vec<(String, String)>,
    /// A fingerprint of the source's list definitions: list numbering stays only when the
    /// target has the same ones (same document), as numbering ids mean nothing elsewhere.
    numbering_key: u64,
    /// From another program's HTML: lists use the placeholder ids of `html_import`.
    html_lists: bool,
}

impl Fragment {
    /// Another program's clipboard HTML (browser, Word, LibreOffice) as a fragment.
    pub fn from_html(html: &str) -> Option<Fragment> {
        let c = crate::html_import::convert(html);
        if c.blocks.is_empty() {
            return None;
        }
        let images = c.images.into_iter().map(|(r, b, e)| (r, Arc::new(b), e)).collect();
        Some(Fragment { blocks: c.blocks, images, text: String::new(), whole_first: true, links: c.links, numbering_key: 0, html_lists: true })
    }
}

static CLIP: Mutex<Option<Fragment>> = Mutex::new(None);

/// What goes on the system clipboard for a copy of objects only (the object replacement character).
pub const OBJECT_TEXT: &str = "\u{FFFC}";

/// Remember a copy (the caller puts `f.text` on the system clipboard).
pub fn set(f: Fragment) {
    if let Ok(mut c) = CLIP.lock() {
        *c = Some(f);
    }
}

/// The formatted copy that goes with `text` from the system clipboard, if it is still ours.
pub fn matching(text: &str) -> Option<Fragment> {
    let norm = |s: &str| s.replace("\r\n", "\n").replace('\r', "\n");
    let c = CLIP.lock().ok()?;
    let f = c.as_ref()?;
    (norm(&f.text) == norm(text)).then(|| f.clone())
}

/// The last formatted copy, whatever the system clipboard holds now.
pub fn last() -> Option<Fragment> {
    CLIP.lock().ok()?.clone()
}

fn numbering_key(doc: &Document) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", doc.numbering).hash(&mut h);
    h.finish()
}

fn container_ref<'a>(blocks: &'a [Block], path: &[usize]) -> Option<&'a [Block]> {
    if path.len() <= 1 {
        return Some(blocks);
    }
    match blocks.get(path[0])? {
        Block::Table(t) if path.len() >= 4 => {
            let model::RowItem::Row(r) = t.rows.get(path[1])? else { return None };
            let model::CellItem::Cell(c) = r.cells.get(path[2])? else { return None };
            container_ref(&c.blocks, &path[3..])
        }
        Block::Sdt { content, .. } => container_ref(content, &path[1..]),
        _ => None,
    }
}

fn container_mut<'a>(blocks: &'a mut Vec<Block>, path: &[usize]) -> Option<&'a mut Vec<Block>> {
    if path.len() <= 1 {
        return Some(blocks);
    }
    match blocks.get_mut(path[0])? {
        Block::Table(t) if path.len() >= 4 => {
            let model::RowItem::Row(r) = t.rows.get_mut(path[1])? else { return None };
            let model::CellItem::Cell(c) = r.cells.get_mut(path[2])? else { return None };
            container_mut(&mut c.blocks, &path[3..])
        }
        Block::Sdt { content, .. } => container_mut(content, &path[1..]),
        _ => None,
    }
}

/// Relationship ids of pictures inside `e` (DrawingML `r:embed`, VML `v:imagedata r:id`).
fn image_rids(e: &Element, out: &mut Vec<String>) {
    for (k, v) in &e.attrs {
        if k == "r:embed" || (k == "r:id" && e.local() == "imagedata") {
            out.push(v.clone());
        }
    }
    for c in e.elements() {
        image_rids(c, out);
    }
}

/// Relationship ids of hyperlinks inside `e`.
fn link_rids_of(e: &Element, out: &mut Vec<String>) {
    if e.name == "w:hyperlink"
        && let Some(r) = e.attr("r:id")
    {
        out.push(r.to_string());
    }
    for c in e.elements() {
        link_rids_of(c, out);
    }
}

/// What a copy leaves behind: marks that only make sense once in a document (bookmarks,
/// comment anchors, note references), tracked-change markup (deleted text goes, inserted
/// text stays as plain text), section breaks and paragraph ids.
fn tidy_copy(e: &mut Element) {
    const DROP: &[&str] = &[
        "w:bookmarkStart", "w:bookmarkEnd", "w:commentRangeStart", "w:commentRangeEnd", "w:commentReference",
        "w:footnoteReference", "w:endnoteReference", "w:proofErr", "w:permStart", "w:permEnd", "w:del", "w:moveFrom",
        "w:moveFromRangeStart", "w:moveFromRangeEnd", "w:moveToRangeStart", "w:moveToRangeEnd", "w:sectPr",
        "w:pPrChange", "w:rPrChange", "w:tblPrChange", "w:trPrChange", "w:tcPrChange", "w:sectPrChange",
    ];
    // Paragraph-mark revisions sit in w:pPr/w:rPr as empty w:ins/w:del.
    let in_mark = e.name == "w:rPr";
    let mut out = Vec::with_capacity(e.children.len());
    for n in std::mem::take(&mut e.children) {
        match n {
            Node::Element(c) if DROP.contains(&c.name.as_str()) => {}
            Node::Element(c) if in_mark && c.name == "w:ins" => {}
            Node::Element(mut c) if c.name == "w:ins" || c.name == "w:moveTo" => {
                // Accept the insertion: its content stays, the wrapper goes.
                tidy_copy(&mut c);
                out.extend(c.children);
            }
            Node::Element(mut c) => {
                tidy_copy(&mut c);
                // A run that held only a removed reference is empty now.
                if c.name == "w:r" && c.elements().all(|x| x.name == "w:rPr") {
                    continue;
                }
                out.push(Node::Element(c));
            }
            other => out.push(other),
        }
    }
    e.children = out;
    if e.name == "w:p" {
        e.attrs.retain(|(k, _)| !k.starts_with("w14:") && !k.starts_with("w:rsid"));
    }
}

fn map_blocks(blocks: &mut [Block], f: &mut dyn FnMut(&mut Element)) {
    for b in blocks.iter_mut() {
        let mut x = model::block_to_xml(b);
        f(&mut x);
        *b = model::parse_block(&x);
    }
}

fn walk_mut(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    f(e);
    for c in e.elements_mut() {
        walk_mut(c, f);
    }
}

/// Run properties Merge Formatting keeps: emphasis only.
const MERGE_KEEP: &[&str] = &["w:b", "w:bCs", "w:i", "w:iCs", "w:u", "w:strike", "w:dstrike", "w:vertAlign"];

impl Document {
    /// The package part a story's relationships live in.
    pub fn story_part_name(&self, story: &Story) -> String {
        match story {
            Story::Body => self.main_part.clone(),
            Story::HeaderFooter(rid) => self.header_footers.get(rid).map(|h| h.part.clone()).unwrap_or_default(),
            Story::Footnote(_) => self.footnotes.part.clone().unwrap_or_default(),
            Story::Endnote(_) => self.endnotes.part.clone().unwrap_or_default(),
        }
    }

    /// A formatted copy of the selection a..b.
    pub fn copy_fragment(&self, a: &Pos, b: &Pos) -> Fragment {
        let (a, b) = if a.cmp_doc(b) == Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        let mut text = edit::selected_text(self, &a, &b);
        let same_container = a.story == b.story && a.path.len() == b.path.len() && a.path[..a.path.len() - 1] == b.path[..b.path.len() - 1];
        let mut blocks = Vec::new();
        let mut whole_first = false;
        let story_blocks = edit::blocks_ref(self, &a.story);
        match (same_container, story_blocks.and_then(|bl| container_ref(bl, &a.path))) {
            (true, Some(c)) => {
                let (ia, ib) = (*a.path.last().unwrap(), *b.path.last().unwrap());
                for (i, blk) in c.iter().enumerate().take(ib + 1).skip(ia) {
                    match blk {
                        Block::Paragraph(p) => {
                            let len = p.char_len();
                            let s = if i == ia { a.off.min(len) } else { 0 };
                            let e = if i == ib { b.off.min(len) } else { len };
                            if i == ia {
                                whole_first = s == 0 && (ib > ia || e >= len);
                            }
                            blocks.push(Block::Paragraph(p.slice(s, e)));
                        }
                        other => blocks.push(other.clone()),
                    }
                }
            }
            // Across containers (from the body into a table, between cells): paragraph by paragraph.
            _ => {
                blocks = self.selection_blocks(&a, &b);
                whole_first = a.off == 0;
            }
        }
        // Only pictures or shapes selected: their plain text is empty, and an empty text never
        // reaches the system clipboard, so the paste couldn't be matched with this copy.
        if text.is_empty() && a != b {
            text = OBJECT_TEXT.into();
        }
        self.fragment_of(blocks, &a.story, text, whole_first)
    }

    /// A copy of the object (picture, shape, WordArt...) at `off` of the paragraph at `path`.
    pub fn copy_object(&self, story: &Story, path: &[usize], off: usize) -> Option<Fragment> {
        let p = edit::blocks_ref(self, story).and_then(|bl| edit::para_in(bl, path))?;
        let mut one = p.slice(off, off + 1);
        one.ppr = None;
        Some(self.fragment_of(vec![Block::Paragraph(one)], story, OBJECT_TEXT.into(), false))
    }

    fn fragment_of(&self, mut blocks: Vec<Block>, story: &Story, text: String, whole_first: bool) -> Fragment {
        map_blocks(&mut blocks, &mut tidy_copy);
        let mut rids = Vec::new();
        for b in &blocks {
            image_rids(&model::block_to_xml(b), &mut rids);
        }
        rids.sort();
        rids.dedup();
        let part = self.story_part_name(story);
        let mut link_rids = Vec::new();
        for b in &blocks {
            link_rids_of(&model::block_to_xml(b), &mut link_rids);
        }
        link_rids.sort();
        link_rids.dedup();
        let links = link_rids.into_iter().filter_map(|rid| self.hyperlink_target(&part, &rid).map(|u| (rid, u))).collect();
        let images = rids
            .into_iter()
            .filter_map(|rid| {
                let (key, data) = self.image_for(&part, &rid)?;
                let ext = key.rsplit('.').next().unwrap_or("png").to_string();
                Some((rid, data, ext))
            })
            .collect();
        Fragment { blocks, images, text, whole_first, links, numbering_key: numbering_key(self), html_lists: false }
    }

    /// Paste `f` at `pos` (the selection is already gone). Returns the position after it.
    /// `TextOnly` is the editor's plain typing path and isn't handled here.
    pub fn paste_fragment(&mut self, pos: &Pos, f: &Fragment, mode: PasteMode) -> Pos {
        let mut blocks = f.blocks.clone();
        if blocks.is_empty() {
            return pos.clone();
        }
        // Pictures: copied into this document's story part, the drawings pointed at them.
        let part = self.story_part_name(&pos.story);
        let mut rid_map: Vec<(String, String)> = Vec::new();
        for (rid, data, ext) in &f.images {
            let new = self.add_image_to(&part, data.to_vec(), ext);
            rid_map.push((rid.clone(), new));
        }
        // Links: an external relationship of this part each, as Insert ▸ Link makes them.
        let mut link_map: Vec<(String, String)> = Vec::new();
        if !f.links.is_empty() {
            crate::references::ensure_styles(self, &["Hyperlink"]);
            if self.shell.attr("xmlns:r").is_none() {
                self.shell.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
            }
        }
        for (rid, url) in &f.links {
            let new = self.package.add_rel(&part, crate::opc::REL_HYPERLINK, url, true);
            self.rel_targets.insert((part.clone(), new.clone()), (url.clone(), true));
            link_map.push((rid.clone(), new));
        }
        // HTML lists: one new bullet list and one numbered list per paste, as needed.
        let mut list_ids: Vec<(&str, String)> = Vec::new();
        if f.html_lists {
            let xml: String = f.blocks.iter().map(|b| model::block_to_xml(b).to_xml()).collect();
            for (ph, bullet) in [(crate::html_import::BULLET_LIST, true), (crate::html_import::NUMBER_LIST, false)] {
                if xml.contains(ph) {
                    list_ids.push((ph, self.add_list(bullet)));
                }
            }
        }
        let same_lists = f.html_lists || f.numbering_key == numbering_key(self);
        let mut next_id = self.next_drawing_id();
        map_blocks(&mut blocks, &mut |x| {
            walk_mut(x, &mut |e| {
                for (k, v) in e.attrs.iter_mut() {
                    if (k == "r:embed" || (k == "r:id" && e.name.ends_with("imagedata")))
                        && let Some((_, n)) = rid_map.iter().find(|m| m.0 == *v)
                    {
                        *v = n.clone();
                    }
                }
                if e.name == "w:hyperlink"
                    && let Some(r) = e.attr("r:id").map(str::to_string)
                    && let Some((_, n)) = link_map.iter().find(|m| m.0 == r)
                {
                    e.set_attr("r:id", n.as_str());
                }
                if e.name == "w:numId"
                    && let Some(v) = e.attr("w:val").map(str::to_string)
                    && let Some((_, id)) = list_ids.iter().find(|(ph, _)| *ph == v)
                {
                    e.set_attr("w:val", id.as_str());
                }
                // Every pasted drawing gets its own id (Word rejects duplicates).
                if e.local() == "docPr" && e.attr("id").is_some() {
                    e.set_attr("id", &next_id.to_string());
                    next_id += 1;
                }
                if !same_lists {
                    e.children.retain(|n| !matches!(n, Node::Element(c) if c.name == "w:numPr"));
                }
                if mode == PasteMode::Merge {
                    if e.name == "w:rPr" {
                        e.children.retain(|n| !matches!(n, Node::Element(c) if !MERGE_KEEP.contains(&c.name.as_str())));
                    }
                    if e.name == "w:p" {
                        e.children.retain(|n| !matches!(n, Node::Element(c) if c.name == "w:pPr"));
                    }
                }
            });
        });
        let ins = edit::tracked(self, "w:ins");
        let Some(container) = edit::blocks_mut(self, &pos.story).and_then(|b| container_mut(b, &pos.path)) else { return pos.clone() };
        let idx = *pos.path.last().unwrap();
        let Some(Block::Paragraph(head)) = container.get_mut(idx) else { return pos.clone() };
        let take_style = mode == PasteMode::KeepSource;

        // One paragraph (or part of one): its content goes in where the caret is.
        if blocks.len() == 1
            && let Block::Paragraph(p) = &blocks[0]
        {
            let n = p.char_len();
            if take_style && f.whole_first && head.char_len() == 0 && p.ppr.is_some() {
                let sect = head.ppr.as_ref().and_then(|x| x.child("w:sectPr")).cloned();
                head.ppr = p.ppr.clone();
                if let Some(s) = sect {
                    head.ppr_mut().set_child(s, PPR_ORDER);
                }
            }
            head.insert_inlines(pos.off, p.inlines.clone());
            head.cleanup();
            if let Some(ins) = &ins {
                head.wrap_inserted(pos.off, pos.off + n, ins);
            }
            return Pos { off: pos.off + n, ..pos.clone() };
        }

        // Several blocks: the first joins the text before the caret, the last the text after it.
        let mut tail = head.split_off(pos.off);
        if let Some(s) = head.ppr.as_mut().and_then(|x| {
            let s = x.child("w:sectPr").cloned();
            x.remove_child("w:sectPr");
            s
        }) {
            tail.ppr_mut().set_child(s, PPR_ORDER);
        }
        let head_start = pos.off;
        let mut rest: Vec<Block> = Vec::new();
        let mut it = blocks.into_iter();
        let first = it.next().unwrap();
        match first {
            Block::Paragraph(p) => {
                if take_style && f.whole_first && head.char_len() == 0 && p.ppr.is_some() {
                    head.ppr = p.ppr.clone();
                }
                head.inlines.extend(p.inlines);
                head.cleanup();
                if let Some(ins) = &ins {
                    let n = head.char_len();
                    head.wrap_inserted(head_start, n, ins);
                }
            }
            other => rest.push(other),
        }
        let mut middle: Vec<Block> = it.collect();
        let last = middle.pop();
        rest.extend(middle);
        let mut end_off = 0;
        match last {
            Some(Block::Paragraph(p)) => {
                end_off = p.char_len();
                if take_style && tail.char_len() == 0 && p.ppr.is_some() {
                    let sect = tail.ppr.as_ref().and_then(|x| x.child("w:sectPr")).cloned();
                    tail.ppr = p.ppr.clone();
                    if let Some(s) = sect {
                        tail.ppr_mut().set_child(s, PPR_ORDER);
                    }
                }
                tail.insert_inlines(0, p.inlines);
                tail.cleanup();
            }
            Some(other) => rest.push(other),
            None => {}
        }
        if let Some(ins) = &ins {
            for b in rest.iter_mut() {
                if let Block::Paragraph(p) = b {
                    let n = p.char_len();
                    p.wrap_inserted(0, n, ins);
                }
            }
            if end_off > 0 {
                tail.wrap_inserted(0, end_off, ins);
            }
        }
        let n = rest.len();
        for (k, b) in rest.into_iter().enumerate() {
            container.insert(idx + 1 + k, b);
        }
        container.insert(idx + 1 + n, Block::Paragraph(tail));
        let mut path = pos.path.clone();
        *path.last_mut().unwrap() = idx + 1 + n;
        Pos { story: pos.story.clone(), path, off: end_off }
    }
}
