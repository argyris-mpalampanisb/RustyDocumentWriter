//! Incremental layout: what a layout keeps so the next one of the same document only lays out
//! the part an edit changed.
//!
//! While the body flows, a `Mark` records the complete flow state at the first block that starts
//! on each page. The next layout hashes every body block, finds the changed range, resumes from the
//! last mark before it (the pages before it are reused as they are), and after the changed blocks
//! compares its state with the old marks: once it matches one, the rest of the old pages is
//! reused too (block indices shifted by the number of blocks inserted or removed).
//!
//! The old pages are moved, never copied (copying every page costs a third of a full layout), and
//! are first stripped back to what the body flow put on them: the final pass (headers, footers,
//! page borders, line numbers, floating objects, endnotes) runs again on every page.

use super::{Ctx, Exclusion, Flow, Layout, LayoutOptions, Page, PageCtx, PendingFloat};
use crate::document::Document;
use crate::fonts::FontDb;
use crate::model::Block;
use crate::props::{ListCounters, SectionProps};
use std::collections::HashMap;
use std::hash::Hasher;

/// The flow state between two blocks (everything `Flow` carries except its pages).
#[derive(Clone, PartialEq)]
pub(crate) struct FlowState {
    sect: SectionProps,
    sect_idx: usize,
    cols: Vec<(f32, f32)>,
    col: usize,
    y: f32,
    col_top: f32,
    body_top: f32,
    body_bottom: f32,
    at_top: bool,
    natural_break: bool,
    pending_after: f32,
    prev_style: Option<(String, bool)>,
    exclusions: Vec<Exclusion>,
    counters: ListCounters,
    page_in_section: usize,
    page_number: i32,
    footnote_height: f32,
    page_footnotes: Vec<String>,
    hf: PageCtx,
    last_border_group: Option<super::para::BorderKey>,
    section_carry: f32,
    /// Section index of the layout loop.
    sec_i: usize,
    /// Areas of floats anchored further down this page were already applied.
    pre: bool,
    // Layout context state that carries from block to block.
    footnote_numbers: HashMap<String, usize>,
    endnote_order: Vec<String>,
    cur_sect: SectionProps,
}

impl FlowState {
    pub(crate) fn pre(&self) -> bool {
        self.pre
    }

    pub(crate) fn take(flow: &Flow, sec_i: usize) -> FlowState {
        let ctx = flow.ctx;
        FlowState {
            sect: flow.sect.clone(),
            sect_idx: flow.sect_idx,
            cols: flow.cols.clone(),
            col: flow.col,
            y: flow.y,
            col_top: flow.col_top,
            body_top: flow.body_top,
            body_bottom: flow.body_bottom,
            at_top: flow.at_top,
            natural_break: flow.natural_break,
            pending_after: flow.pending_after,
            prev_style: flow.prev_style.clone(),
            exclusions: flow.exclusions.clone(),
            counters: flow.counters.clone(),
            page_in_section: flow.page_in_section,
            page_number: flow.page_number,
            footnote_height: flow.footnote_height,
            page_footnotes: flow.page_footnotes.clone(),
            hf: flow.hf.clone(),
            last_border_group: flow.last_border_group.clone(),
            section_carry: flow.section_carry,
            sec_i,
            pre: flow.pre_exclusions.contains_key(&(flow.pages.len() - 1)),
            footnote_numbers: ctx.footnote_numbers.borrow().clone(),
            endnote_order: ctx.endnote_order.borrow().clone(),
            cur_sect: ctx.cur_sect.borrow().clone(),
        }
    }

    /// Put the state back; returns the section index of the layout loop.
    pub(crate) fn restore(self, flow: &mut Flow) -> usize {
        let ctx = flow.ctx;
        flow.sect = self.sect;
        flow.sect_idx = self.sect_idx;
        flow.cols = self.cols;
        flow.col = self.col;
        flow.y = self.y;
        flow.col_top = self.col_top;
        flow.body_top = self.body_top;
        flow.body_bottom = self.body_bottom;
        flow.at_top = self.at_top;
        flow.natural_break = self.natural_break;
        flow.pending_after = self.pending_after;
        flow.prev_style = self.prev_style;
        flow.exclusions = self.exclusions;
        flow.counters = self.counters;
        flow.page_in_section = self.page_in_section;
        flow.page_number = self.page_number;
        flow.footnote_height = self.footnote_height;
        flow.page_footnotes = self.page_footnotes;
        flow.hf = self.hf;
        flow.last_border_group = self.last_border_group;
        flow.section_carry = self.section_carry;
        flow.pending_drop = None;
        *ctx.footnote_numbers.borrow_mut() = self.footnote_numbers;
        *ctx.endnote_order.borrow_mut() = self.endnote_order;
        *ctx.cur_sect.borrow_mut() = self.cur_sect;
        self.sec_i
    }
}

/// The flow at the start of a block: the first block that starts on its page.
pub(crate) struct Mark {
    pub block: usize,
    /// Page index, and how much the body flow had put on that page so far.
    pub page: usize,
    pub items: usize,
    pub lines: usize,
    pub objects: usize,
    /// Outline entries and pending floating objects before this block.
    pub outline: usize,
    pub floats: usize,
    pub state: FlowState,
}

pub(crate) struct Reuse {
    /// Hash of everything except the body blocks (styles, numbering, notes, options…).
    pub global: u64,
    pub blocks: Vec<u64>,
    /// Sections: (last block, properties); the final one has `usize::MAX`.
    pub sections: Vec<(usize, SectionProps)>,
    pub marks: Vec<Mark>,
    /// Per page: how many items, lines and objects the body flow put on it (the final pass adds
    /// `behind_at` items in front and more after them). Only the body flow's pages are listed.
    pub raw: Vec<(usize, usize, usize)>,
    /// State after the last block, and the floating objects and outline entries of the body flow.
    pub end: FlowState,
    pub floats: Vec<PendingFloat>,
    pub outline: Vec<(String, u8, usize, f32, Vec<usize>)>,
}

/// A `Hasher` fed by `Debug` formatting, so model types are hashed without building strings.
struct HashWriter<'a>(&'a mut std::collections::hash_map::DefaultHasher);

impl std::fmt::Write for HashWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

fn hash_debug(h: &mut std::collections::hash_map::DefaultHasher, v: &dyn std::fmt::Debug) {
    use std::fmt::Write;
    let _ = write!(HashWriter(h), "{v:?}");
}

pub(crate) fn block_hash(b: &Block) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_debug(&mut h, b);
    h.finish()
}

/// Everything the body layout reads besides the body blocks.
pub(crate) fn global_hash(doc: &Document, fonts: &FontDb, opts: &LayoutOptions) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    h.write_usize(fonts as *const FontDb as usize);
    hash_debug(&mut h, opts);
    hash_debug(&mut h, &doc.main_part);
    hash_debug(&mut h, &doc.shell);
    hash_debug(&mut h, &doc.final_sectpr);
    hash_debug(&mut h, &doc.styles);
    hash_debug(&mut h, &doc.numbering);
    hash_debug(&mut h, &doc.theme);
    hash_debug(&mut h, &doc.settings);
    hash_debug(&mut h, &doc.footnotes);
    hash_debug(&mut h, &doc.endnotes);
    hash_debug(&mut h, &doc.comments);
    hash_debug(&mut h, &doc.author);
    // Map order depends on each map's hasher seed: hash them sorted.
    let mut rels: Vec<_> = doc.rel_targets.iter().collect();
    rels.sort();
    hash_debug(&mut h, &rels);
    let mut hf: Vec<_> = doc.header_footers.iter().collect();
    hf.sort_by(|a, b| a.0.cmp(b.0));
    hash_debug(&mut h, &hf);
    let mut images: Vec<_> = doc.images.iter().map(|(k, v)| (k, std::sync::Arc::as_ptr(v) as usize, v.len())).collect();
    images.sort();
    hash_debug(&mut h, &images);
    h.finish()
}

/// Strip a page of an earlier layout back to what the body flow put on it.
pub(crate) fn to_raw(page: &mut Page, raw: (usize, usize, usize)) {
    let pre = page.behind_at.min(page.items.len());
    page.items.drain(..pre);
    page.items.truncate(raw.0);
    page.lines.truncate(raw.1);
    page.objects.truncate(raw.2);
    page.behind_at = 0;
    page.hf_objects.clear();
}

/// Shift the body block index of everything on a reused page.
pub(crate) fn shift_page(page: &mut Page, from_lines: usize, from_objects: usize, delta: isize) {
    if delta == 0 {
        return;
    }
    for l in &mut page.lines[from_lines..] {
        if l.story == super::Story::Body
            && let Some(b) = l.path.first_mut()
        {
            *b = (*b as isize + delta) as usize;
        }
    }
    for o in &mut page.objects[from_objects..] {
        if let Some(b) = o.path.first_mut() {
            *b = (*b as isize + delta) as usize;
        }
    }
}

/// Does block `i` keep with the next one (so a keep-with-next chain could look past it)?
pub(crate) fn keeps_next(ctx: &Ctx, b: &Block) -> bool {
    match b {
        Block::Paragraph(p) => ctx.res.para(p.ppr.as_ref(), None).keep_next,
        _ => false,
    }
}

/// What the previous layout lets this one skip: computed by `plan`.
pub(crate) struct Plan {
    /// Resume at this mark (index into the old marks).
    pub mark: usize,
    /// First changed block, and the first block of the unchanged tail, in the new body.
    pub changed: usize,
    pub tail: usize,
    /// New block count minus old block count.
    pub delta: isize,
}

/// Work out where to resume, or `None` for a full layout.
pub(crate) fn plan(old: &Reuse, ctx: &Ctx, global: u64, blocks: &[u64], sections: &[(usize, SectionProps)]) -> Option<Plan> {
    if old.global != global || old.marks.is_empty() || sections.len() != old.sections.len() {
        return None;
    }
    let (n_old, n_new) = (old.blocks.len(), blocks.len());
    let p = old.blocks.iter().zip(blocks).take_while(|(a, b)| a == b).count();
    let max_s = n_old.min(n_new) - p;
    let s = old.blocks.iter().rev().zip(blocks.iter().rev()).take(max_s).take_while(|(a, b)| a == b).count();
    let delta = n_new as isize - n_old as isize;
    // Sections: same properties; boundaries in the unchanged parts must line up.
    for ((ob, op), (nb, np)) in old.sections.iter().zip(sections) {
        if op != np {
            return None;
        }
        // (The final section's index is usize::MAX in both.)
        let ok = if *ob == usize::MAX || *nb == usize::MAX || *ob < p {
            nb == ob
        } else if *ob >= n_old - s {
            *nb as isize == *ob as isize + delta
        } else {
            *nb >= p && *nb < n_new - s
        };
        if !ok {
            return None;
        }
    }
    // The last mark before the first changed block from which no keep-with-next chain reaches it.
    let body = &ctx.doc.body;
    let mut k = old.marks.iter().rposition(|m| m.block < p.max(1) && !m.state.pre)?;
    loop {
        let m = &old.marks[k];
        let from = m.block.saturating_sub(1);
        if m.block == 0 || (from..p).any(|j| body.get(j).is_none_or(|b| !keeps_next(ctx, b))) {
            break;
        }
        loop {
            if k == 0 {
                return None;
            }
            k -= 1;
            if !old.marks[k].state.pre {
                break;
            }
        }
    }
    if old.marks[k].page >= old.raw.len() {
        return None;
    }
    Some(Plan { mark: k, changed: p, tail: n_new - s, delta })
}

/// The old layout after the resume point, for converging: its marks, pages, pending floats,
/// outline entries, end state and body-flow page lengths.
pub(crate) struct Tail {
    pub marks: Vec<Mark>,
    pub pages: Vec<Page>,
    pub floats: Vec<PendingFloat>,
    pub outline: Vec<(String, u8, usize, f32, Vec<usize>)>,
    pub end: FlowState,
    pub raw: Vec<(usize, usize, usize)>,
}

/// The previous layout's pieces, taken apart for reuse.
pub(crate) struct Old {
    pub reuse: Reuse,
    pub pages: Vec<Page>,
}

impl Old {
    pub(crate) fn take(prev: Option<Layout>) -> Option<Old> {
        let mut l = prev?;
        let reuse = *l.reuse.take()?;
        let mut pages = l.pages;
        pages.truncate(reuse.raw.len());
        if pages.len() != reuse.raw.len() {
            return None;
        }
        for (p, raw) in pages.iter_mut().zip(&reuse.raw) {
            to_raw(p, *raw);
        }
        Some(Old { reuse, pages })
    }
}
