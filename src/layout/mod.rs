//! Faithful DOCX page layout.
//!
//! Produces a display list per page plus line geometry for caret placement
//! and hit testing. The algorithms follow the reference layout rules:
//! GDI line metrics, no collapsing of paragraph spacing, space-before
//! suppression after natural page breaks, widow/orphan and keep rules,
//! default tab stops measured from the column edge, table grids taken from
//! w:tblGrid as saved in the file, etc.

mod drawing;
pub(crate) mod para;
mod reuse;
mod table;
pub mod warp;

pub use drawing::{alternate_drawing as alternate_drawing_pub, dml_color, geom_path, DrawingObj, DrawKind};

use crate::document::Document;
use crate::fonts::{FontDb, LoadedFont};
use crate::model::Block;
use crate::props::{Color, Resolver, SectionProps, TableCtx};
use crate::xml::Element;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub use para::{RStyle, MATH_OFF};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Story {
    Body,
    HeaderFooter(String),
    Footnote(String),
    Endnote(String),
}

/// Character effects drawn by the rasterizer around each glyph run:
/// `w:outline` (hollow), `w:shadow`, `w:emboss` and `w:imprint` (engrave).
/// They never change advance widths, so line breaks are unaffected.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFx {
    pub outline: bool,
    pub shadow: bool,
    pub emboss: bool,
    pub imprint: bool,
    /// Word 2010+ effects (WordArt): when present they replace the legacy ones above.
    pub rich: Option<Arc<crate::props::RichFx>>,
    /// Warped text (WordArt Transform, `a:prstTxWarp`): one affine matrix per glyph, mapping
    /// glyph space (points: x right from the glyph's origin, y down from the baseline) to the
    /// page, as `(m[0]*x + m[2]*y + m[4], m[1]*x + m[3]*y + m[5])`. Set by `warp::apply`.
    pub warp: Option<Arc<Vec<[f32; 6]>>>,
    /// Degrees the text was turned clockwise with its shape (`Item::rotate_about`). Effects that
    /// have a direction (reflection, shadow, gradient, extrusion, bevel light) follow it, as in Word,
    /// which draws the effects in the shape's frame and turns the result.
    pub rot: f32,
}

impl TextFx {
    pub fn of(rp: &crate::props::RunProps) -> TextFx {
        // Emboss and engrave replace outline/shadow, as in the reference.
        let relief = rp.emboss || rp.imprint;
        TextFx { outline: rp.outline && !relief, shadow: rp.shadow && !relief, emboss: rp.emboss, imprint: rp.imprint && !rp.emboss, rich: rp.fx14.clone(), warp: None, rot: 0.0 }
    }
}

#[derive(Clone)]
pub enum Item {
    Glyphs {
        font: Arc<LoadedFont>,
        size: f32,
        color: Color,
        y: f32,
        glyphs: Vec<(ab_glyph::GlyphId, f32)>,
        /// The character each glyph shows (same length as `glyphs`), so exports
        /// such as PDF can keep the text searchable and copyable.
        chars: Vec<char>,
        synth_bold: bool,
        synth_italic: bool,
        scale_x: f32,
        fx: TextFx,
    },
    Rect { x: f32, y: f32, w: f32, h: f32, color: Color },
    /// A picture in the box (x, y, w, h), turned `rot` degrees clockwise about its centre
    /// and mirrored first when flipped.
    Image { key: String, data: Arc<Vec<u8>>, x: f32, y: f32, w: f32, h: f32, crop: [f32; 4], rot: f32, flip: (bool, bool) },
    /// A polygon (closed) or polyline in page points, filled and/or stroked.
    Path { pts: Vec<(f32, f32)>, closed: bool, fill: Option<Color>, stroke: Option<(Color, f32)> },
    /// A placeholder frame for content we can't draw yet (charts, SmartArt...).
    Placeholder { x: f32, y: f32, w: f32, h: f32, label: String },
    /// Text drawn through an affine transform (rotated/stretched VML text paths such as
    /// watermarks). Glyph x positions are in points along the baseline at `size`; `m` maps
    /// that glyph space (x right, y down from the baseline) to the page:
    /// `(m[0]*x + m[2]*y + m[4], m[1]*x + m[3]*y + m[5])`.
    TextArt { font: Arc<LoadedFont>, size: f32, color: Color, alpha: f32, glyphs: Vec<(ab_glyph::GlyphId, f32)>, chars: Vec<char>, m: [f32; 6] },
}

impl std::fmt::Debug for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (t, b) = self.top_bottom();
        write!(f, "Item({t:.1}..{b:.1})")
    }
}

impl Item {
    pub fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            Item::Glyphs { y, glyphs, fx, .. } => {
                *y += dy;
                for g in glyphs {
                    g.1 += dx;
                }
                if let Some(w) = &mut fx.warp {
                    for m in Arc::make_mut(w) {
                        m[4] += dx;
                        m[5] += dy;
                    }
                }
            }
            Item::Rect { x, y, .. } | Item::Image { x, y, .. } | Item::Placeholder { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Item::TextArt { m, .. } => {
                m[4] += dx;
                m[5] += dy;
            }
            Item::Path { pts, .. } => {
                for p in pts {
                    p.0 += dx;
                    p.1 += dy;
                }
            }
        }
    }

    /// Turn the item `deg` degrees clockwise about (cx, cy): the text of a rotated shape
    /// (text box, WordArt). Glyphs go through per-glyph matrices (`TextFx::warp`), rectangles
    /// become polygons.
    pub fn rotate_about(&mut self, cx: f32, cy: f32, deg: f32) {
        if deg.rem_euclid(360.0).abs() < 0.01 {
            return;
        }
        let (sn, cs) = deg.to_radians().sin_cos();
        let turn = |(px, py): (f32, f32)| {
            let (dx, dy) = (px - cx, py - cy);
            (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
        };
        // R ∘ m for an affine matrix (a, b, c, d, e, f).
        let compose = |m: &[f32; 6]| {
            let (e, f) = turn((m[4], m[5]));
            [m[0] * cs - m[1] * sn, m[0] * sn + m[1] * cs, m[2] * cs - m[3] * sn, m[2] * sn + m[3] * cs, e, f]
        };
        match self {
            Item::Glyphs { y, glyphs, scale_x, synth_italic, fx, .. } => {
                let mats: Vec<[f32; 6]> = match &fx.warp {
                    Some(w) => w.iter().map(compose).collect(),
                    None => {
                        // Glyph space (lx, ly) -> (gx + sx*(lx - k*ly), y + ly), as warp::apply.
                        let k = if *synth_italic { 0.2 } else { 0.0 };
                        glyphs.iter().map(|(_, gx)| compose(&[*scale_x, 0.0, -k * *scale_x, 1.0, *gx, *y])).collect()
                    }
                };
                fx.warp = Some(Arc::new(mats));
                fx.rot += deg;
            }
            Item::Rect { x, y, w, h, color } => {
                let pts = [(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)].into_iter().map(turn).collect();
                *self = Item::Path { pts, closed: true, fill: Some(*color), stroke: None };
            }
            Item::Path { pts, .. } => {
                for p in pts.iter_mut() {
                    *p = turn(*p);
                }
            }
            Item::Image { x, y, w, h, rot, .. } => {
                let (nx, ny) = turn((*x + *w / 2.0, *y + *h / 2.0));
                (*x, *y) = (nx - *w / 2.0, ny - *h / 2.0);
                *rot += deg;
            }
            Item::Placeholder { x, y, w, h, .. } => {
                let (nx, ny) = turn((*x + *w / 2.0, *y + *h / 2.0));
                (*x, *y) = (nx - *w / 2.0, ny - *h / 2.0);
            }
            Item::TextArt { m, .. } => *m = compose(m),
        }
    }

    /// Page-space bounding box (x0, y0, x1, y1) of a text-art item.
    pub fn text_art_bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let Item::TextArt { size, glyphs, m, .. } = self else { return None };
        let end = glyphs.last().map(|g| g.1 + size).unwrap_or(0.0);
        let corners = [(0.0, -size), (end, -size), (0.0, size * 0.4), (end, size * 0.4)];
        let pts: Vec<(f32, f32)> = corners.iter().map(|&(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])).collect();
        let f = |sel: fn(&(f32, f32)) -> f32, max: bool| pts.iter().map(sel).fold(if max { f32::MIN } else { f32::MAX }, |a, b| if max { a.max(b) } else { a.min(b) });
        Some((f(|p| p.0, false), f(|p| p.1, false), f(|p| p.0, true), f(|p| p.1, true)))
    }
    /// Page-space bounding box (x0, y0, x1, y1) of warped glyphs (`TextFx::warp`).
    pub fn warped_bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let Item::Glyphs { size, fx, .. } = self else { return None };
        let w = fx.warp.as_ref()?;
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for m in w.iter() {
            for (x, y) in [(-0.1 * size, -size), (size * 1.1, -size), (-0.1 * size, size * 0.4), (size * 1.1, size * 0.4)] {
                let (px, py) = (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
                b = (b.0.min(px), b.1.min(py), b.2.max(px), b.3.max(py));
            }
        }
        (b.0 <= b.2).then_some(b)
    }

    fn top_bottom(&self) -> (f32, f32) {
        if let Some(b) = self.warped_bounds() {
            return (b.1, b.3);
        }
        match self {
            Item::Glyphs { y, size, .. } => (*y - size, *y + size * 0.3),
            Item::Rect { y, h, .. } | Item::Image { y, h, .. } | Item::Placeholder { y, h, .. } => (*y, *y + *h),
            Item::TextArt { .. } => self.text_art_bounds().map(|b| (b.1, b.3)).unwrap_or((0.0, 0.0)),
            Item::Path { pts, .. } => (pts.iter().map(|p| p.1).fold(f32::MAX, f32::min), pts.iter().map(|p| p.1).fold(f32::MIN, f32::max)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LineInfo {
    pub story: Story,
    pub path: Vec<usize>,
    pub start: usize,
    pub end: usize,
    pub para_len: usize,
    pub top: f32,
    pub bottom: f32,
    pub baseline: f32,
    pub carets: Vec<(usize, f32)>,
    pub left: f32,
    pub right: f32,
}

impl LineInfo {
    fn translate(&mut self, dx: f32, dy: f32) {
        self.top += dy;
        self.bottom += dy;
        self.baseline += dy;
        self.left += dx;
        self.right += dx;
        for c in &mut self.carets {
            c.1 += dx;
        }
    }

    pub fn caret_x(&self, pos: usize) -> f32 {
        let mut best = self.carets.first().map(|c| c.1).unwrap_or(self.left);
        for (o, x) in &self.carets {
            if *o <= pos {
                best = *x;
            }
        }
        best
    }

    pub fn pos_at_x(&self, x: f32) -> usize {
        let mut best = (f32::MAX, self.start);
        for (i, (o, cx)) in self.carets.iter().enumerate() {
            // Don't place caret after the last position of a wrapped line (it belongs to the next line).
            if *o == self.end && self.end < self.para_len && i + 1 == self.carets.len() && self.carets.len() > 1 {
                continue;
            }
            let d = (cx - x).abs();
            if d < best.0 {
                best = (d, *o);
            }
        }
        best.1
    }
}

#[derive(Clone)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
    pub lines: Vec<LineInfo>,
    pub number: i32,
    pub section: usize,
    pub background: Option<Color>,
    pub margins: (f32, f32, f32, f32), // top, right, bottom, left
    pub header_area: (f32, f32),
    pub footer_area: (f32, f32),
    /// Floating objects anchored in body paragraphs, in drawing order, for hit-testing.
    pub objects: Vec<PageObject>,
    /// Where behind-text objects go in `items` (after the header/footer items).
    pub behind_at: usize,
    /// Floating objects of the header and footer (their story, paragraph path in it and offset),
    /// for double-click editing. Body objects are in `objects`.
    pub hf_objects: Vec<(Story, PageObject)>,
}

/// A floating object on a page (page coordinates, points) and where its drawing lives:
/// the body paragraph `path` and the drawing's character offset `off` in it.
/// A floating object waiting for its place in the stacking order: (page, z, behind text, items).
pub type PendingFloat = (usize, u32, bool, Vec<Item>);

#[derive(Clone, Debug)]
pub struct PageObject {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub path: Vec<usize>,
    pub off: usize,
    /// In line with text (else floating).
    pub inline: bool,
    pub rot: f32,
}

#[derive(Clone, Debug, Default)]
pub struct LayoutOptions {
    pub show_marks: bool,
    /// How tracked changes are shown.
    pub markup: Markup,
    /// Highlight commented text.
    pub show_comments: bool,
    /// Lay the text out on screen-sized pages instead of the document's own (Web Layout,
    /// Read Mode, Outline): every section gets this geometry, without headers, footers,
    /// columns, page borders or line numbers.
    pub view: Option<ViewGeom>,
    /// Outline view: indent by outline level, hide collapsed or filtered paragraphs.
    pub outline: Option<OutlineView>,
    /// Shade merge fields (Mailings ▸ Highlight Merge Fields).
    pub highlight_merge: bool,
}

/// Page geometry of a screen view (points).
#[derive(Clone, Debug, PartialEq)]
pub struct ViewGeom {
    pub width: f32,
    pub height: f32,
    /// top, right, bottom, left
    pub margins: (f32, f32, f32, f32),
}

impl ViewGeom {
    pub fn apply(&self, sp: &mut SectionProps) {
        sp.page_w = self.width;
        sp.page_h = self.height;
        (sp.margin_top, sp.margin_right, sp.margin_bottom, sp.margin_left) = self.margins;
        sp.margin_header = 0.0;
        sp.margin_footer = 0.0;
        sp.gutter = 0.0;
        sp.top_fixed = true;
        sp.bottom_fixed = true;
        sp.cols = 1;
        sp.col_widths.clear();
        sp.col_sep = false;
        sp.kind = "continuous".into();
        sp.title_pg = false;
        sp.headers = [None, None, None];
        sp.footers = [None, None, None];
        sp.page_borders.clear();
        sp.line_numbers = None;
        sp.v_align = "top".into();
    }
}

/// View ▸ Outline state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutlineView {
    /// Show headings up to this level (1–9); 0 shows all text.
    pub level: u8,
    /// Body indices of collapsed headings.
    pub collapsed: std::collections::HashSet<usize>,
    /// Only the first line of each body paragraph.
    pub first_line_only: bool,
}

/// The outline level (0 = Heading 1) of a body block, if it's a heading.
pub fn block_outline_level(res: &Resolver, b: &Block) -> Option<u8> {
    match b {
        Block::Paragraph(p) => res.para(p.ppr.as_ref(), None).outline_lvl.filter(|l| *l < 9),
        _ => None,
    }
}

/// Review ▸ Display for Review.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Markup {
    /// The final text with a change bar next to changed lines.
    #[default]
    Simple,
    /// Insertions underlined and deletions struck through, in the author's colour.
    All,
    /// The final text, no marks.
    None,
    /// The text before the changes.
    Original,
}

/// The colour used for an author's changes.
pub fn author_color(author: &str) -> Color {
    const C: [(u8, u8, u8); 8] = [(0xB5, 0x08, 0x2E), (0x2E, 0x74, 0xB5), (0x54, 0x82, 0x35), (0x70, 0x30, 0xA0), (0xC5, 0x5A, 0x11), (0x1F, 0x7A, 0x7A), (0x8E, 0x4C, 0xA3), (0x9C, 0x6A, 0x00)];
    let h = author.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = C[(h % 8) as usize];
    Color(r, g, b)
}

pub struct Layout {
    pub pages: Vec<Page>,
    /// Outline entries (heading text, level, page index, y) for the navigation pane.
    pub outline: Vec<(String, u8, usize, f32, Vec<usize>)>,
    /// What the next layout of the same document can reuse (see `layout_document_reusing`).
    pub(crate) reuse: Option<Box<reuse::Reuse>>,
    /// Body blocks this layout laid out itself (the rest was reused).
    laid_out: usize,
}

impl Layout {
    /// A layout of just these pages (no outline, nothing to reuse).
    pub fn from_pages(pages: Vec<Page>) -> Layout {
        Layout { pages, outline: Vec::new(), reuse: None, laid_out: 0 }
    }

    /// How many body blocks this layout laid out itself (the others were reused from the previous one).
    pub fn laid_out_blocks(&self) -> usize {
        self.laid_out
    }

    /// Everything on every page as text, for comparing two layouts exactly (tests).
    #[doc(hidden)]
    pub fn dump(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        for (i, p) in self.pages.iter().enumerate() {
            let _ = writeln!(s, "page {i}: {}x{} n{} s{} bg{:?} m{:?} h{:?} f{:?} behind{}", p.width, p.height, p.number, p.section, p.background, p.margins, p.header_area, p.footer_area, p.behind_at);
            for it in &p.items {
                let _ = match it {
                    Item::Glyphs { font, size, color, y, glyphs, chars, synth_bold, synth_italic, scale_x, fx } => writeln!(
                        s,
                        "  G {:p} {size} {color:?} {y} {:?} {chars:?} {synth_bold} {synth_italic} {scale_x} {fx:?}",
                        Arc::as_ptr(font),
                        glyphs.iter().map(|g| (g.0.0, g.1)).collect::<Vec<_>>()
                    ),
                    Item::Rect { x, y, w, h, color } => writeln!(s, "  R {x} {y} {w} {h} {color:?}"),
                    Item::Image { key, x, y, w, h, crop, rot, flip, .. } => writeln!(s, "  I {key} {x} {y} {w} {h} {crop:?} {rot} {flip:?}"),
                    Item::Path { pts, closed, fill, stroke } => writeln!(s, "  P {pts:?} {closed} {fill:?} {stroke:?}"),
                    Item::Placeholder { x, y, w, h, label } => writeln!(s, "  H {x} {y} {w} {h} {label}"),
                    Item::TextArt { font, size, color, alpha, glyphs, chars, m } => writeln!(
                        s,
                        "  T {:p} {size} {color:?} {alpha} {:?} {chars:?} {m:?}",
                        Arc::as_ptr(font),
                        glyphs.iter().map(|g| (g.0.0, g.1)).collect::<Vec<_>>()
                    ),
                };
            }
            for l in &p.lines {
                let _ = writeln!(s, "  L {l:?}");
            }
            for o in &p.objects {
                let _ = writeln!(s, "  O {o:?}");
            }
            for o in &p.hf_objects {
                let _ = writeln!(s, "  HO {o:?}");
            }
        }
        for o in &self.outline {
            let _ = writeln!(s, "outline {o:?}");
        }
        s
    }
}

/// A laid-out region that is not paginated (table cell, header, text box).
#[derive(Clone, Default)]
pub struct Frag {
    pub items: Vec<Item>,
    pub lines: Vec<LineInfo>,
    pub height: f32,
    /// y positions (relative) where the fragment may be split across pages.
    pub breaks: Vec<f32>,
    pub floats: Vec<(Item, bool)>,
    /// Floating objects of header/footer text (story, object, positioned relative to the page).
    pub objects: Vec<(Story, PageObject, bool)>,
}

impl Frag {
    pub fn translate(&mut self, dx: f32, dy: f32) {
        for i in &mut self.items {
            i.translate(dx, dy);
        }
        for l in &mut self.lines {
            l.translate(dx, dy);
        }
        for b in &mut self.breaks {
            *b += dy;
        }
        for (_, o, page_rel) in &mut self.objects {
            if !*page_rel {
                o.x += dx;
                o.y += dy;
            }
        }
        for (f, page_rel) in &mut self.floats {
            if !*page_rel {
                f.translate(dx, dy);
            }
        }
    }

    /// Split at relative y: returns the part below `y` (shifted up to start at 0).
    pub fn split_off(&mut self, y: f32) -> Frag {
        let mut rest = Frag::default();
        let items = std::mem::take(&mut self.items);
        for it in items {
            let (t, b) = it.top_bottom();
            if t >= y - 0.01 || (b > y + 0.5 && matches!(it, Item::Glyphs { .. })) {
                rest.items.push(it);
            } else {
                self.items.push(it);
            }
        }
        let lines = std::mem::take(&mut self.lines);
        for l in lines {
            if l.top >= y - 0.01 || l.bottom > y + 0.5 {
                rest.lines.push(l);
            } else {
                self.lines.push(l);
            }
        }
        rest.breaks = self.breaks.iter().filter(|b| **b > y + 0.01).map(|b| b - y).collect();
        self.breaks.retain(|b| *b <= y + 0.01);
        rest.height = (self.height - y).max(0.0);
        self.height = y;
        // Shift remaining content up so it starts at the top.
        let min_top = rest.lines.iter().map(|l| l.top).fold(f32::MAX, f32::min);
        let shift = if min_top < f32::MAX { min_top.min(y) } else { y };
        rest.translate(0.0, -shift);
        rest.height = (rest.height + y - shift).max(0.0);
        rest
    }
}

/// Floating object exclusion zone (page coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct Exclusion {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// Top-and-bottom wrapping: no text beside it at all.
    pub full: bool,
}

pub struct Ctx<'a> {
    pub doc: &'a Document,
    pub res: Resolver<'a>,
    pub fonts: &'a FontDb,
    pub opts: &'a LayoutOptions,
    /// Run styles keyed by the rPr element's address (see `para::rstyle`).
    style_cache: RefCell<HashMap<(String, usize, String, bool), Rc<RStyle>>>,
    /// Drawings parsed during this pass, kept alive so the rPr addresses inside text boxes
    /// stay unique: a freed text box's address could otherwise be reused by the next one
    /// and hit a stale `style_cache` entry.
    pub(crate) keep_alive: RefCell<Vec<Rc<DrawingObj>>>,
    pub footnotes: HashMap<String, Vec<Block>>,
    pub footnote_numbers: RefCell<HashMap<String, usize>>,
    /// Endnotes in order of first reference.
    pub endnote_order: RefCell<Vec<String>>,
    /// The tracked change being laid out: (deletion?, author).
    pub rev: RefCell<Option<(bool, String)>>,
    /// Comments open at the start of each paragraph (keyed by its address) and while laying one out.
    pub comment_open: HashMap<usize, Vec<String>>,
    pub comment_active: RefCell<Vec<String>>,
    /// Inline objects of the lines just emitted (moved to the page by the body flow).
    pub inline_objects: RefCell<Vec<PageObject>>,
    /// Floating objects waiting to be stacked by `relativeHeight`: (page, z, behind, items).
    pub floats: RefCell<Vec<PendingFloat>>,
    pub current_footnote: RefCell<Option<String>>,
    pub cur_sect: RefCell<SectionProps>,
    pub cell_bg: RefCell<Option<Color>>,
    /// The page colour: "automatic" text on a dark page is drawn light, as in Word.
    pub page_bg: Option<Color>,
    /// The numbers of the page being laid out (text boxes evaluate PAGE fields with them).
    pub page_nums: RefCell<Option<para::PageNums>>,
}

impl<'a> Ctx<'a> {
    pub fn new(doc: &'a Document, fonts: &'a FontDb, opts: &'a LayoutOptions) -> Ctx<'a> {
        let mut footnotes = HashMap::new();
        for n in doc.footnotes.notes.iter().filter(|n| !n.special) {
            footnotes.insert(n.id.clone(), n.blocks.clone());
        }
        Ctx {
            doc,
            res: doc.resolver(),
            fonts,
            opts,
            style_cache: RefCell::new(HashMap::new()),
            keep_alive: RefCell::new(Vec::new()),
            footnotes,
            footnote_numbers: RefCell::new(HashMap::new()),
            endnote_order: RefCell::new(Vec::new()),
            rev: RefCell::new(None),
            comment_open: if opts.show_comments { comment_ranges(doc) } else { HashMap::new() },
            comment_active: RefCell::new(Vec::new()),
            inline_objects: RefCell::new(Vec::new()),
            floats: RefCell::new(Vec::new()),
            current_footnote: RefCell::new(None),
            cur_sect: RefCell::new(SectionProps::default()),
            cell_bg: RefCell::new(None),
            page_nums: RefCell::new(None),
            page_bg: doc.shell.child("w:background").and_then(|b| doc.theme_ctx().color_of(b, "w:color", "w:themeColor", "w:themeTint", "w:themeShade")).flatten(),
        }
    }

    /// The number shown for footnote/endnote `id` (numbered in order of first reference;
    /// endnotes use their own sequence, lower-case roman unless the settings say otherwise).
    pub fn note_number(&self, id: &str, endnote: bool) -> String {
        let prefix = if endnote { "e:" } else { "f:" };
        let key = format!("{prefix}{id}");
        let n = {
            let mut m = self.footnote_numbers.borrow_mut();
            let next = m.keys().filter(|k| k.starts_with(prefix)).count() + 1;
            *m.entry(key).or_insert(next)
        };
        if endnote && !self.endnote_order.borrow().iter().any(|e| e == id) {
            self.endnote_order.borrow_mut().push(id.to_string());
        }
        let fmt = if endnote { &self.doc.settings.endnote_fmt } else { &self.doc.settings.footnote_fmt };
        crate::props::format_number(n as i32, fmt)
    }

    /// The number of the note whose text is being laid out (for `w:footnoteRef`/`w:endnoteRef`).
    pub fn current_footnote_number(&self) -> String {
        let id = self.current_footnote.borrow().clone();
        match id {
            Some(id) => match id.strip_prefix("e:") {
                Some(e) => self.note_number(e, true),
                None => self.note_number(&id, false),
            },
            None => String::new(),
        }
    }

    pub fn tctx_key(t: Option<&TableCtx>) -> String {
        match t {
            None => String::new(),
            Some(t) => format!("{}:{}", t.style_id.as_deref().unwrap_or(""), t.cond.types.join(",")),
        }
    }

    pub fn story_part(&self, story: &Story) -> String {
        match story {
            Story::Body => self.doc.main_part.clone(),
            Story::HeaderFooter(rid) => self.doc.header_footers.get(rid).map(|h| h.part.clone()).unwrap_or_default(),
            Story::Footnote(_) => self.doc.footnotes.part.clone().unwrap_or_default(),
            Story::Endnote(_) => self.doc.endnotes.part.clone().unwrap_or_default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Page fill picture

/// Word's page fill picture (`w:background/v:background/v:fill`, Design ▸ Page Color ▸ Fill Effects):
/// its data and whether it is tiled (`type="tile"`; otherwise stretched over the page).
fn background_picture(doc: &Document) -> Option<(String, std::sync::Arc<Vec<u8>>, bool)> {
    let fill = doc.shell.child("w:background")?.find_local("fill")?;
    let rid = fill.attr("r:id")?;
    let (key, data) = doc.image_for(&doc.main_part, rid)?;
    Some((key, data, fill.attr("type") == Some("tile")))
}

/// The items drawing the fill picture on a `w`×`h` page: one stretched picture, or tiles at the
/// picture's own size (96 dpi, as Word).
fn background_items(pic: Option<&(String, std::sync::Arc<Vec<u8>>, bool)>, w: f32, h: f32) -> Vec<Item> {
    let Some((key, data, tile)) = pic else { return Vec::new() };
    let item = |x: f32, y: f32, iw: f32, ih: f32| Item::Image { key: key.clone(), data: data.clone(), x, y, w: iw, h: ih, crop: [0.0; 4], rot: 0.0, flip: (false, false) };
    if !*tile {
        return vec![item(0.0, 0.0, w, h)];
    }
    let dims = image::ImageReader::new(std::io::Cursor::new(&data[..])).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    let Some((pw, ph)) = dims else { return vec![item(0.0, 0.0, w, h)] };
    let (tw, th) = ((pw as f32 * 0.75).max(4.0), (ph as f32 * 0.75).max(4.0));
    let mut out = Vec::new();
    let mut y = 0.0;
    while y < h && out.len() < 4000 {
        let mut x = 0.0;
        while x < w {
            out.push(item(x, y, tw, th));
            x += tw;
        }
        y += th;
    }
    out
}

// ---------------------------------------------------------------------------
// STYLEREF in headers and footers

/// The STYLEREF fields of the headers and footers: the styles they ask for and, per style, the text
/// of the last paragraph seen so far (a page without one shows the last one before it, as in Word).
struct StyleRefs {
    /// (lower-case key as written in the field, style ids it matches)
    wanted: Vec<(String, Vec<String>)>,
    carry: HashMap<String, String>,
}

impl StyleRefs {
    fn new(doc: &Document) -> StyleRefs {
        let mut keys: Vec<String> = Vec::new();
        for hf in doc.header_footers.values() {
            for b in &hf.blocks {
                let x = crate::model::block_to_xml(b);
                let mut instr = Vec::new();
                x.find_all_local("instrText", &mut instr);
                let mut simple = Vec::new();
                x.find_all_local("fldSimple", &mut simple);
                let texts = instr.iter().map(|e| e.text()).chain(simple.iter().filter_map(|e| e.attr("w:instr").map(str::to_string)));
                for t in texts {
                    if t.split_whitespace().next().is_some_and(|k| k.eq_ignore_ascii_case("STYLEREF")) {
                        let k = crate::references::field_arg(&t).to_lowercase();
                        if !k.is_empty() && !keys.contains(&k) {
                            keys.push(k);
                        }
                    }
                }
            }
        }
        let wanted = keys
            .into_iter()
            .map(|k| {
                // STYLEREF 1 = Heading 1.
                let key = if k.chars().all(|c| c.is_ascii_digit()) { format!("heading {k}") } else { k.clone() };
                let ids = doc.styles.map.values().filter(|s| s.id.to_lowercase() == key || s.name.to_lowercase() == key).map(|s| s.id.clone()).collect();
                (k, ids)
            })
            .collect();
        StyleRefs { wanted, carry: HashMap::new() }
    }

    /// The results for one page (body lines only; called before the header lines are added).
    fn page(&mut self, doc: &Document, page: &Page) -> HashMap<String, (String, String)> {
        let mut out = HashMap::new();
        if self.wanted.is_empty() {
            return out;
        }
        let mut found: Vec<(Option<String>, Option<String>)> = vec![(None, None); self.wanted.len()];
        let mut prev: Option<&Vec<usize>> = None;
        for li in page.lines.iter().filter(|l| l.story == Story::Body) {
            if prev == Some(&li.path) {
                continue;
            }
            prev = Some(&li.path);
            let Some(p) = crate::edit::para(doc, &crate::edit::Pos::body(li.path.clone(), 0)) else { continue };
            let Some(sid) = p.style_id() else { continue };
            for (k, (_, ids)) in self.wanted.iter().enumerate() {
                if ids.iter().any(|i| i == sid) {
                    let t = p.plain_text().replace('\u{FFFC}', "").trim().to_string();
                    if found[k].0.is_none() {
                        found[k].0 = Some(t.clone());
                    }
                    found[k].1 = Some(t);
                }
            }
        }
        for (k, (key, _)) in self.wanted.iter().enumerate() {
            let carry = self.carry.get(key).cloned();
            let (first, last) = std::mem::take(&mut found[k]);
            if let Some(l) = &last {
                self.carry.insert(key.clone(), l.clone());
            }
            if let (Some(f), Some(l)) = (first.or(carry.clone()), last.or(carry)) {
                out.insert(key.clone(), (f, l));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Pagination

#[derive(Clone, PartialEq)]
struct PageCtx {
    hdr: [Option<String>; 3],
    ftr: [Option<String>; 3],
}

pub(crate) struct Flow<'c, 'a> {
    pub ctx: &'c Ctx<'a>,
    pub pages: Vec<Page>,
    pub sect: SectionProps,
    pub sect_idx: usize,
    pub cols: Vec<(f32, f32)>,
    pub col: usize,
    pub y: f32,
    pub col_top: f32,
    pub body_top: f32,
    pub body_bottom: f32,
    pub at_top: bool,
    pub natural_break: bool,
    pub pending_after: f32,
    pub prev_style: Option<(String, bool)>,
    pub exclusions: Vec<Exclusion>,
    pub counters: crate::props::ListCounters,
    pub page_in_section: usize,
    pub page_number: i32,
    pub footnote_height: f32,
    pub page_footnotes: Vec<String>,
    hf: PageCtx,
    pub outline: Vec<(String, u8, usize, f32, Vec<usize>)>,
    pub last_border_group: Option<para::BorderKey>,
    /// Space-after carried across a next-page section break (subtracted from the
    /// first paragraph's space-before on the new page).
    pub section_carry: f32,
    /// A drop-cap paragraph waiting to be placed beside the next paragraph.
    pub pending_drop: Option<para::DropCap>,
    /// Wrap areas of floats anchored further down a page whose text above them was already
    /// laid out (by page index): applied from the top of the page when it is laid out again.
    pub pre_exclusions: HashMap<usize, Vec<Exclusion>>,
    /// A page that has to be laid out again for a new `pre_exclusions` area.
    pub retry: Option<usize>,
}

impl<'c, 'a> Flow<'c, 'a> {
    pub fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }

    pub fn col_x(&self) -> f32 {
        self.sect.margin_left + self.sect.gutter + self.cols[self.col.min(self.cols.len() - 1)].0
    }

    pub fn col_w(&self) -> f32 {
        self.cols[self.col.min(self.cols.len() - 1)].1
    }

    pub fn avail(&self) -> f32 {
        self.body_bottom - self.footnote_height - self.y
    }

    fn header_frag(&self, rid: &Option<String>, page_no: i32, (total, sect_total): (i32, i32), refs: &std::rc::Rc<HashMap<String, (String, String)>>) -> Option<Frag> {
        let rid = rid.as_ref()?;
        let hf = self.ctx.doc.header_footers.get(rid)?;
        let w = self.sect.page_w - self.sect.margin_left - self.sect.margin_right - self.sect.gutter;
        let mut counters = crate::props::ListCounters::default();
        let pc = para::PageNums { page: page_no, total, sect_total, fmt: self.sect.pg_num_fmt.clone(), refs: refs.clone() };
        Some(para::layout_blocks(self.ctx, &hf.blocks, w, &Story::HeaderFooter(rid.clone()), &[], None, &mut counters, Some(&pc)))
    }

    fn hf_choice(&self, page_no: i32, first_of_section: bool) -> (Option<String>, Option<String>) {
        let idx = if first_of_section && self.sect.title_pg {
            1
        } else if self.ctx.doc.settings.even_and_odd_headers && page_no % 2 == 0 {
            2
        } else {
            0
        };
        (self.hf.hdr[idx].clone(), self.hf.ftr[idx].clone())
    }

    pub fn new_page(&mut self) {
        self.page_in_section += 1;
        self.page_number += 1;
        let first = self.page_in_section == 1;
        let (h, f) = self.hf_choice(self.page_number, first);
        let s = &self.sect;
        let mut body_top = s.margin_top;
        let mut body_bottom = s.page_h - s.margin_bottom;
        let none = Default::default();
        if let Some(fr) = self.header_frag(&h, self.page_number, (0, 0), &none) {
            if !s.top_fixed {
                body_top = body_top.max(s.margin_header + fr.height);
            }
        }
        if let Some(fr) = self.header_frag(&f, self.page_number, (0, 0), &none) {
            if !s.bottom_fixed {
                body_bottom = body_bottom.min(s.page_h - s.margin_footer - fr.height);
            }
        }
        let bg = self
            .ctx
            .doc
            .shell
            .child("w:background")
            .and_then(|b| self.ctx.doc.theme_ctx().color_of(b, "w:color", "w:themeColor", "w:themeTint", "w:themeShade"))
            .flatten();
        self.pages.push(Page {
            width: s.page_w,
            height: s.page_h,
            items: Vec::new(),
            lines: Vec::new(),
            number: self.page_number,
            section: self.sect_idx,
            background: bg,
            margins: (s.margin_top, s.margin_right, s.margin_bottom, s.margin_left),
            header_area: (s.margin_header, body_top),
            footer_area: (body_bottom, s.page_h - s.margin_footer),
            objects: Vec::new(),
            behind_at: 0,
            hf_objects: Vec::new(),
        });
        self.body_top = body_top;
        self.body_bottom = body_bottom;
        self.y = body_top;
        self.col_top = body_top;
        self.col = 0;
        self.at_top = true;
        self.pending_after = 0.0;
        self.exclusions.clear();
        if let Some(v) = self.pre_exclusions.get(&(self.pages.len() - 1)) {
            self.exclusions.extend(v.iter().cloned());
        }
        self.footnote_height = 0.0;
        self.page_footnotes.clear();
    }

    /// Advance to the next column or page. `natural` = caused by overflow.
    pub fn next_column(&mut self, natural: bool) {
        self.draw_footnotes();
        if self.col + 1 < self.cols.len() {
            self.col += 1;
            self.y = self.col_top;
        } else {
            self.draw_col_separators();
            self.new_page();
        }
        self.at_top = true;
        self.natural_break = natural;
        self.pending_after = 0.0;
        self.last_border_group = None;
    }

    pub fn page_break(&mut self) {
        self.draw_footnotes();
        self.draw_col_separators();
        self.new_page();
        self.natural_break = false;
        self.last_border_group = None;
    }

    /// Place a laid-out fragment in the flow, splitting it across columns/pages at its breaks.
    fn place_frag(&mut self, mut fr: Frag) {
        let mut guard = 0;
        loop {
            guard += 1;
            let avail = self.avail();
            if fr.height <= avail + 0.01 || guard > 200 {
                let (x, y) = (self.col_x(), self.y);
                self.y += fr.height;
                fr.translate(x, y);
                let p = self.page();
                p.items.extend(fr.items);
                p.lines.extend(fr.lines);
                self.at_top = false;
                return;
            }
            match fr.breaks.iter().copied().rfind(|b| *b > 0.01 && *b <= avail + 0.01) {
                Some(cut) => {
                    let rest = fr.split_off(cut);
                    let (x, y) = (self.col_x(), self.y);
                    fr.translate(x, y);
                    let p = self.page();
                    p.items.extend(fr.items);
                    p.lines.extend(fr.lines);
                    fr = rest;
                    self.next_column(true);
                }
                None if self.at_top => {
                    // Taller than a page and unbreakable: place it anyway.
                    fr.breaks.clear();
                    fr.height = 0.0;
                }
                None => self.next_column(true),
            }
        }
    }

    /// Endnotes, after the last paragraph: a short rule, then each note in order of reference.
    fn place_endnotes(&mut self) {
        let ids = self.ctx.endnote_order.borrow().clone();
        if ids.is_empty() {
            return;
        }
        if self.avail() < 24.0 {
            self.next_column(true);
        }
        let (x, y) = (self.col_x(), self.y + self.pending_after.min(12.0));
        self.page().items.push(Item::Rect { x, y: y + 6.0, w: 144.0, h: 0.5, color: Color::BLACK });
        self.y = y + 12.0;
        let w = self.col_w();
        for id in ids {
            let Some(note) = self.ctx.doc.endnotes.get(&id) else { continue };
            *self.ctx.current_footnote.borrow_mut() = Some(format!("e:{id}"));
            let mut counters = crate::props::ListCounters::default();
            let fr = para::layout_blocks(self.ctx, &note.blocks, w, &Story::Endnote(id.clone()), &[], None, &mut counters, None);
            *self.ctx.current_footnote.borrow_mut() = None;
            self.place_frag(fr);
        }
    }

    fn draw_col_separators(&mut self) {
        if self.sect.col_sep && self.cols.len() > 1 {
            let (top, bottom) = (self.col_top, self.body_bottom);
            let xs: Vec<f32> = self.cols.windows(2).map(|w| self.sect.margin_left + self.sect.gutter + (w[0].0 + w[0].1 + w[1].0) / 2.0).collect();
            for x in xs {
                self.page().items.push(Item::Rect { x: x - 0.25, y: top, w: 0.5, h: bottom - top, color: Color::BLACK });
            }
        }
    }

    fn draw_footnotes(&mut self) {
        if self.page_footnotes.is_empty() {
            return;
        }
        let ids = std::mem::take(&mut self.page_footnotes);
        let w = self.sect.page_w - self.sect.margin_left - self.sect.margin_right - self.sect.gutter;
        let x = self.sect.margin_left + self.sect.gutter;
        let mut y = self.body_bottom - self.footnote_height;
        // Separator: 144pt rule (the default).
        self.page().items.push(Item::Rect { x, y: y + 6.0, w: 144.0, h: 0.5, color: Color::BLACK });
        y += 12.0;
        for id in ids {
            if let Some(mut fr) = para::footnote_frag(self.ctx, &id, w) {
                fr.translate(x, y);
                y += fr.height;
                let p = self.page();
                p.items.extend(fr.items);
                p.lines.extend(fr.lines);
            }
        }
        self.footnote_height = 0.0;
    }

    pub fn reserve_footnote(&mut self, id: &str) -> bool {
        if self.page_footnotes.iter().any(|f| f == id) {
            return true;
        }
        let w = self.sect.page_w - self.sect.margin_left - self.sect.margin_right - self.sect.gutter;
        let h = para::footnote_frag(self.ctx, id, w).map(|f| f.height).unwrap_or(0.0);
        let extra = if self.page_footnotes.is_empty() { 12.0 } else { 0.0 };
        self.footnote_height += h + extra;
        self.page_footnotes.push(id.to_string());
        true
    }

    fn begin_section(&mut self, idx: usize, sp: SectionProps, first: bool) {
        let prev_size = (self.sect.page_w, self.sect.page_h);
        let kind = sp.kind.clone();
        // Inherit header/footer references not specified by this section.
        for i in 0..3 {
            if sp.headers[i].is_some() {
                self.hf.hdr[i] = sp.headers[i].clone();
            }
            if sp.footers[i].is_some() {
                self.hf.ftr[i] = sp.footers[i].clone();
            }
        }
        self.sect = sp;
        self.sect_idx = idx;
        self.cols = self.sect.columns();
        *self.ctx.cur_sect.borrow_mut() = self.sect.clone();
        let restart = self.sect.pg_num_start;
        let same_size = (prev_size.0 - self.sect.page_w).abs() < 0.5 && (prev_size.1 - self.sect.page_h).abs() < 0.5;
        if first {
            self.page_in_section = 0;
            if let Some(s) = restart {
                self.page_number = s - 1;
            }
            self.new_page();
            return;
        }
        if kind == "continuous" && same_size && !self.pages.is_empty() {
            // New columns start below the content so far on this page.
            self.page_in_section = self.page_in_section.max(1);
            if self.col > 0 {
                // Use the furthest content as start.
                let cur = self.y;
                self.y = self.page().lines.iter().map(|l| l.bottom).fold(cur, f32::max);
            }
            self.col = 0;
            // New columns start below the previous paragraph's space-after.
            self.col_top = self.y + self.pending_after;
            return;
        }
        let carry = self.pending_after;
        self.draw_footnotes();
        self.draw_col_separators();
        self.page_in_section = 0;
        if let Some(s) = restart {
            self.page_number = s - 1;
        }
        self.new_page();
        let n = self.page_number;
        let need_blank = (kind == "evenPage" && n % 2 == 1) || (kind == "oddPage" && n % 2 == 0);
        if need_blank {
            self.page_in_section = 0;
            self.new_page();
        }
        self.natural_break = false;
        self.section_carry = carry;
    }
}

/// Band thickness of a page border: compound styles take several line widths.
fn border_band(b: &crate::props::Border) -> f32 {
    match b.style.as_str() {
        "triple" => b.width * 5.0,
        s if s.starts_with("thinThick") || s.starts_with("thickThin") => b.width * 3.0,
        _ => b.width,
    }
}

/// Draw one border side as the band `(x, y, w, h)`; `horizontal` = top/bottom,
/// `outer_first` = the band's first edge (top or left) faces away from the text.
fn border_side(items: &mut Vec<Item>, b: &crate::props::Border, (x, y, w, h): (f32, f32, f32, f32), horizontal: bool, outer_first: bool) {
    let c = b.color.unwrap_or(Color::BLACK);
    let t = if horizontal { h } else { w };
    let len = if horizontal { w } else { h };
    // A line across the band at offset `o` (from the band's first edge) with thickness `th`.
    let mut line = |o: f32, th: f32| {
        if horizontal {
            items.push(Item::Rect { x, y: y + o, w, h: th, color: c });
        } else {
            items.push(Item::Rect { x: x + o, y, w: th, h, color: c });
        }
    };
    // Lines listed from the outer edge inwards as (offset, thickness) fractions of the band.
    let style = b.style.as_str();
    let parts: Vec<(f32, f32)> = match style {
        "double" => vec![(0.0, 1.0 / 3.0), (2.0 / 3.0, 1.0 / 3.0)],
        "triple" => vec![(0.0, 0.2), (0.4, 0.2), (0.8, 0.2)],
        s if s.starts_with("thickThin") => vec![(0.0, 0.5), (5.0 / 6.0, 1.0 / 6.0)],
        s if s.starts_with("thinThick") => vec![(0.0, 1.0 / 6.0), (0.5, 0.5)],
        "dotted" | "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => {
            let (on, off) = match style {
                "dotted" => (t, t),
                "dashSmallGap" => (t * 3.0, t),
                _ => (t * 3.0, t * 2.0),
            };
            let mut p = 0.0;
            while p < len - 0.01 {
                let seg = on.min(len - p);
                if horizontal {
                    items.push(Item::Rect { x: x + p, y, w: seg, h: t, color: c });
                } else {
                    items.push(Item::Rect { x, y: y + p, w: t, h: seg, color: c });
                }
                p += on + off;
            }
            return;
        }
        _ => vec![(0.0, 1.0)],
    };
    for (o, th) in parts {
        let off = if outer_first { o * t } else { t - (o + th) * t };
        line(off, th * t);
    }
}

/// Page borders of a section (`w:pgBorders`), measured from the text or from the page edge.
fn page_borders(sp: &SectionProps, items: &mut Vec<Item>) {
    let get = |side: &str| sp.page_borders.iter().find(|(s, b)| s == side && b.is_visible()).map(|(_, b)| b);
    let (top, left, bottom, right) = (get("top"), get("left"), get("bottom"), get("right"));
    let band = |b: Option<&crate::props::Border>| b.map(border_band).unwrap_or(0.0);
    let space = |b: Option<&crate::props::Border>| b.map(|b| b.space).unwrap_or(0.0);
    // Outer edges of the frame.
    let (l, t, r, btm) = if sp.page_border_from_page {
        (space(left), space(top), sp.page_w - space(right), sp.page_h - space(bottom))
    } else {
        (
            sp.margin_left + sp.gutter - space(left) - band(left),
            sp.margin_top - space(top) - band(top),
            sp.page_w - sp.margin_right + space(right) + band(right),
            sp.page_h - sp.margin_bottom + space(bottom) + band(bottom),
        )
    };
    if let Some(b) = top {
        border_side(items, b, (l, t, r - l, band(Some(b))), true, true);
    }
    if let Some(b) = bottom {
        border_side(items, b, (l, btm - band(Some(b)), r - l, band(Some(b))), true, false);
    }
    if let Some(b) = left {
        border_side(items, b, (l, t, band(Some(b)), btm - t), false, true);
    }
    if let Some(b) = right {
        border_side(items, b, (r - band(Some(b)), t, band(Some(b)), btm - t), false, false);
    }
    // Shadow: a second band of the same weight outside the bottom and right edges.
    if let (Some(b), Some(rb)) = (bottom, right)
        && (b.shadow || rb.shadow)
    {
        let w = band(Some(b)).max(band(Some(rb)));
        let c = b.color.unwrap_or(Color::BLACK);
        items.push(Item::Rect { x: l + w, y: btm, w: r - l, h: w, color: c });
        items.push(Item::Rect { x: r, y: t + w, w, h: btm - t, color: c });
    }
}

pub fn layout_document(doc: &Document, fonts: &FontDb, opts: &LayoutOptions) -> Layout {
    layout_document_reusing(doc, fonts, opts, None)
}

/// Lay out `doc`, reusing what is unchanged from `prev`, an earlier layout of the same document
/// (the editor passes its last one after every edit). The result is the same as `layout_document`.
pub fn layout_document_reusing(doc: &Document, fonts: &FontDb, opts: &LayoutOptions, prev: Option<Layout>) -> Layout {
    let ctx = Ctx::new(doc, fonts, opts);
    let mut sections = doc.sections();
    if let Some(g) = &opts.view {
        for (_, sp) in &mut sections {
            g.apply(sp);
        }
    }
    // Incremental layout (not in the Outline view, which edits earlier lines while it flows).
    let incremental = opts.outline.is_none();
    let global = if incremental { reuse::global_hash(doc, fonts, opts) } else { 0 };
    let hashes: Vec<u64> = if incremental { doc.body.iter().map(reuse::block_hash).collect() } else { Vec::new() };
    let mut old = if incremental { reuse::Old::take(prev) } else { None };
    let plan = old.as_ref().and_then(|o| reuse::plan(&o.reuse, &ctx, global, &hashes, &sections));
    if plan.is_none() {
        old = None;
    }
    let mut flow = Flow {
        ctx: &ctx,
        pages: Vec::new(),
        sect: sections[0].1.clone(),
        sect_idx: 0,
        cols: sections[0].1.columns(),
        col: 0,
        y: 0.0,
        col_top: 0.0,
        body_top: 0.0,
        body_bottom: 0.0,
        at_top: true,
        natural_break: false,
        pending_after: 0.0,
        prev_style: None,
        exclusions: Vec::new(),
        counters: crate::props::ListCounters::default(),
        page_in_section: 0,
        page_number: 0,
        footnote_height: 0.0,
        page_footnotes: Vec::new(),
        hf: PageCtx { hdr: [None, None, None], ftr: [None, None, None] },
        outline: Vec::new(),
        last_border_group: None,
        section_carry: 0.0,
        pending_drop: None,
        pre_exclusions: HashMap::new(),
        retry: None,
    };
    flow.begin_section(0, sections[0].1.clone(), true);

    let mut sec_i = 0usize;
    let n = doc.body.len();
    let mut i = 0usize;
    let mut marks: Vec<reuse::Mark> = Vec::new();
    let mut last_mark_page = usize::MAX;
    // The old layout's marks, pages, floats and outline after the resume point (for converging).
    let mut tail: Option<reuse::Tail> = None;
    let mut raw_tail: Vec<(usize, usize, usize)> = Vec::new();
    if let (Some(o), Some(pl)) = (old.take(), plan.as_ref()) {
        let reuse::Old { reuse: r, mut pages } = o;
        let reuse::Reuse { marks: mut om, raw, end, floats: mut of, outline: mut oo, .. } = r;
        let tail_marks = om.split_off(pl.mark);
        let m = &tail_marks[0];
        let tail_pages = pages.split_off(m.page + 1);
        let cur = pages.last_mut().unwrap();
        cur.items.truncate(m.items);
        cur.lines.truncate(m.lines);
        cur.objects.truncate(m.objects);
        let tail_floats = of.split_off(m.floats.min(of.len()));
        let tail_outline = oo.split_off(m.outline.min(oo.len()));
        flow.pages = pages;
        *ctx.floats.borrow_mut() = of;
        flow.outline = oo;
        sec_i = m.state.clone().restore(&mut flow);
        i = m.block;
        marks = om;
        tail = Some(reuse::Tail { marks: tail_marks, pages: tail_pages, floats: tail_floats, outline: tail_outline, end, raw });
    }
    let mut laid_out = 0usize;
    let mut retries: HashMap<usize, u32> = HashMap::new();
    // Outline view: (collapsed heading level hiding what follows, current heading level).
    let mut hide_below: Option<u8> = None;
    let mut cur_heading: Option<u8> = None;
    while i < n {
        // A mark at the first block starting on each page; past the changed blocks, check whether
        // the flow is back where the old layout was, and reuse the rest of it.
        if incremental && flow.pages.len() - 1 != last_mark_page && flow.pending_drop.is_none() {
            let state = reuse::FlowState::take(&flow, sec_i);
            let page = flow.pages.len() - 1;
            let mark = reuse::Mark {
                block: i,
                page,
                items: flow.page().items.len(),
                lines: flow.page().lines.len(),
                objects: flow.page().objects.len(),
                outline: flow.outline.len(),
                floats: ctx.floats.borrow().len(),
                state,
            };
            last_mark_page = page;
            if let (Some(pl), Some(reuse::Tail { marks: tm, .. })) = (plan.as_ref(), tail.as_ref())
                && i >= pl.tail
                && i > pl.changed
            {
                let oi = (i as isize - pl.delta) as usize;
                if let Ok(k) = tm.binary_search_by_key(&oi, |m| m.block)
                    && tm[k].page == page
                    && tm[k].state == mark.state
                {
                    let reuse::Tail { marks: tm, pages: tp, floats: tf, outline: to, end, raw } = tail.take().unwrap();
                    let om = &tm[k];
                    let first = tm[0].page + 1;
                    // The rest of the converging page, then the old pages after it.
                    let mut old_pages = tp.into_iter().skip(om.page - first);
                    let Some(mut old_page) = old_pages.next() else { unreachable!() };
                    reuse::shift_page(&mut old_page, om.lines, om.objects, pl.delta);
                    let cur = flow.page();
                    cur.items.extend(old_page.items.drain(om.items..));
                    cur.lines.extend(old_page.lines.drain(om.lines..));
                    cur.objects.extend(old_page.objects.drain(om.objects..));
                    let d_outline = flow.outline.len() as isize - om.outline as isize;
                    let d_floats = ctx.floats.borrow().len() as isize - om.floats as isize;
                    let d_items = mark.items as isize - om.items as isize;
                    let d_lines = mark.lines as isize - om.lines as isize;
                    let d_objects = mark.objects as isize - om.objects as isize;
                    for mut p in old_pages {
                        reuse::shift_page(&mut p, 0, 0, pl.delta);
                        flow.pages.push(p);
                    }
                    ctx.floats.borrow_mut().extend(tf.into_iter().skip(om.floats - tm[0].floats));
                    for mut e in to.into_iter().skip(om.outline - tm[0].outline) {
                        if let Some(b) = e.4.first_mut() {
                            *b = (*b as isize + pl.delta) as usize;
                        }
                        flow.outline.push(e);
                    }
                    // The old body-flow lengths of the reused pages (the converging page grows by
                    // what the new layout put before the mark).
                    raw_tail = raw[om.page..].to_vec();
                    if let Some(r) = raw_tail.first_mut() {
                        *r = ((r.0 as isize + d_items) as usize, (r.1 as isize + d_lines) as usize, (r.2 as isize + d_objects) as usize);
                    }
                    marks.push(mark);
                    for m in tm.into_iter().skip(k + 1) {
                        marks.push(reuse::Mark {
                            block: (m.block as isize + pl.delta) as usize,
                            outline: (m.outline as isize + d_outline) as usize,
                            floats: (m.floats as isize + d_floats) as usize,
                            ..m
                        });
                    }
                    end.restore(&mut flow);
                    break;
                }
            }
            marks.push(mark);
        }
        laid_out += 1;
        let block = &doc.body[i];
        let mut outline_ind: Option<(f32, u8)> = None;
        if let Some(ov) = &opts.outline {
            let lvl = block_outline_level(&ctx.res, block);
            if let (Some(h), Some(l)) = (hide_below, lvl)
                && l <= h
            {
                hide_below = None;
            }
            if lvl.is_some() {
                cur_heading = lvl;
            }
            let shown = hide_below.is_none() && matches!(block, Block::Paragraph(_) | Block::Table(_) | Block::Sdt { .. }) && match lvl {
                Some(l) => ov.level == 0 || l < ov.level,
                None => ov.level == 0,
            };
            if shown && lvl.is_some() && ov.collapsed.contains(&i) {
                hide_below = lvl;
            }
            if !shown {
                if sec_i < sections.len() - 1 && sections[sec_i].0 == i {
                    sec_i += 1;
                    flow.begin_section(sec_i, sections[sec_i].1.clone(), false);
                }
                i += 1;
                continue;
            }
            // Symbol: 0 = body text, 1 = heading with text under it, 2 = heading alone.
            let sym = match lvl {
                None => 0,
                Some(l) => match doc.body.get(i + 1) {
                    Some(b) if block_outline_level(&ctx.res, b).is_none_or(|m| m > l) => 1,
                    _ => 2,
                },
            };
            let ind = match lvl {
                Some(l) => l as f32 * 36.0,
                None => cur_heading.map(|h| (h + 1) as f32 * 36.0).unwrap_or(0.0),
            };
            outline_ind = Some((ind, sym));
        }
        let outline_base = flow.sect.margin_left;
        let outline_mark = (flow.pages.len() - 1, flow.page().lines.len());
        if let Some((ind, _)) = outline_ind {
            flow.sect.margin_left = outline_base + 22.0 + ind;
            flow.cols = flow.sect.columns();
        }
        match block {
            Block::Paragraph(p) => {
                para::place_paragraph(&mut flow, p, vec![i], &doc.body, i);
            }
            Block::Table(t) => {
                table::place_table(&mut flow, t, vec![i]);
                flow.pending_after = 0.0;
                flow.prev_style = None;
            }
            Block::Sdt { content, .. } => {
                for (j, b) in content.iter().enumerate() {
                    match b {
                        Block::Paragraph(p) => para::place_paragraph(&mut flow, p, vec![i, j], content, j),
                        Block::Table(t) => {
                            table::place_table(&mut flow, t, vec![i, j]);
                            flow.pending_after = 0.0;
                        }
                        _ => {}
                    }
                }
            }
            Block::Other(_) => {}
        }
        if let Some((ind, sym)) = outline_ind {
            flow.sect.margin_left = outline_base;
            flow.cols = flow.sect.columns();
            outline_symbol(&mut flow, outline_mark, i, outline_base + ind + 10.0, sym);
            if opts.outline.as_ref().is_some_and(|o| o.first_line_only) && sym == 0 {
                outline_first_line(&mut flow, outline_mark, i);
            }
        }
        // Section boundary after this block?
        if sec_i < sections.len() - 1 && sections[sec_i].0 == i {
            sec_i += 1;
            flow.begin_section(sec_i, sections[sec_i].1.clone(), false);
        }
        // A float wraps text that earlier blocks already put on its page: lay the page out again
        // from its start, with the float's area known from the top.
        // (At most three times per page: a float placed relative to its paragraph moves with the text.)
        if let Some(pi) = flow.retry.take()
            && incremental
            && retries.get(&pi).is_none_or(|n| *n < 3)
            && let Some(k) = rewind_mark(&marks, &flow.pages, pi)
        {
            *retries.entry(pi).or_insert(0) += 1;
            let m = marks.swap_remove(k);
            marks.truncate(k);
            flow.pages.truncate(m.page + 1);
            let cur = flow.pages.last_mut().unwrap();
            cur.items.truncate(m.items);
            cur.lines.truncate(m.lines);
            cur.objects.truncate(m.objects);
            ctx.floats.borrow_mut().truncate(m.floats);
            flow.outline.truncate(m.outline);
            sec_i = m.state.restore(&mut flow);
            if m.page == pi {
                // The page was already begun when the area was found.
                let pre = flow.pre_exclusions.get(&pi).cloned().unwrap_or_default();
                flow.exclusions.extend(pre);
            }
            i = m.block;
            last_mark_page = usize::MAX;
            continue;
        }
        i += 1;
    }
    // What the next layout can reuse: the body flow's state and page contents, before the final pass.
    let end = if incremental { Some(reuse::FlowState::take(&flow, sections.len() - 1)) } else { None };
    let mut raw: Vec<(usize, usize, usize)> = flow.pages.iter().map(|p| (p.items.len(), p.lines.len(), p.objects.len())).collect();
    if !raw_tail.is_empty() {
        let at = raw.len() - raw_tail.len();
        raw.truncate(at);
        raw.extend(raw_tail);
    }
    let body_floats: Vec<PendingFloat> = if incremental { ctx.floats.borrow().clone() } else { Vec::new() };
    let body_outline = if incremental { flow.outline.clone() } else { Vec::new() };
    flow.place_endnotes();
    flow.draw_footnotes();
    flow.draw_col_separators();

    // Headers & footers with final page numbers.
    let total = flow.pages.len() as i32;
    let mut hf_state = PageCtx { hdr: [None, None, None], ftr: [None, None, None] };
    let mut last_sec = usize::MAX;
    let mut page_in_sec = 0;
    let mut pages = std::mem::take(&mut flow.pages);
    let mut stylerefs = StyleRefs::new(ctx.doc);
    let bg_pic = background_picture(ctx.doc);
    let mut sect_pages: HashMap<usize, i32> = HashMap::new();
    for p in &pages {
        *sect_pages.entry(p.section).or_default() += 1;
    }
    for page in pages.iter_mut() {
        let refs = std::rc::Rc::new(stylerefs.page(ctx.doc, page));
        if page.section != last_sec {
            let sp = &sections[page.section.min(sections.len() - 1)].1;
            for k in 0..3 {
                if sp.headers[k].is_some() {
                    hf_state.hdr[k] = sp.headers[k].clone();
                }
                if sp.footers[k].is_some() {
                    hf_state.ftr[k] = sp.footers[k].clone();
                }
            }
            last_sec = page.section;
            page_in_sec = 0;
        }
        page_in_sec += 1;
        let sp = sections[page.section.min(sections.len() - 1)].1.clone();
        flow.sect = sp.clone();
        *ctx.cur_sect.borrow_mut() = sp.clone();
        flow.hf = PageCtx { hdr: hf_state.hdr.clone(), ftr: hf_state.ftr.clone() };
        let (h, f) = flow.hf_choice(page.number, page_in_sec == 1);
        let x = sp.margin_left + sp.gutter;
        // The page's fill picture lies under everything, headers included.
        let mut extra_items = background_items(bg_pic.as_ref(), page.width, page.height);
        let mut extra_lines = Vec::new();
        let mut hf_objects = Vec::new();
        if let Some(mut fr) = flow.header_frag(&h, page.number, (total, sect_pages[&page.section]), &refs) {
            fr.translate(x, sp.margin_header);
            hf_objects.extend(fr.objects.drain(..).map(|(s, o, _)| (s, o)));
            for (it, _) in fr.floats.drain(..) {
                extra_items.push(it);
            }
            extra_items.extend(fr.items);
            extra_lines.extend(fr.lines);
        }
        if let Some(mut fr) = flow.header_frag(&f, page.number, (total, sect_pages[&page.section]), &refs) {
            let y = sp.page_h - sp.margin_footer - fr.height;
            fr.translate(x, y);
            hf_objects.extend(fr.objects.drain(..).map(|(s, o, _)| (s, o)));
            for (it, _) in fr.floats.drain(..) {
                extra_items.push(it);
            }
            extra_items.extend(fr.items);
            extra_lines.extend(fr.lines);
        }
        // Headers/footers are drawn beneath body text (and behind-text objects above them).
        page.behind_at = extra_items.len();
        page.hf_objects = hf_objects;
        extra_items.append(&mut page.items);
        page.items = extra_items;
        page.lines.extend(extra_lines);
        // Page borders.
        let show = match sp.page_border_display.as_str() {
            "firstPage" => page_in_sec == 1,
            "notFirstPage" => page_in_sec != 1,
            _ => true,
        };
        if show {
            page_borders(&sp, &mut page.items);
        }
    }
    line_numbers(&ctx, &sections, &mut pages);
    // Floating objects in stacking order: behind the text first (above headers), the
    // others on top of everything.
    let mut floats = std::mem::take(&mut *ctx.floats.borrow_mut());
    floats.sort_by_key(|f| (f.0, f.1));
    for (pi, _, behind, items) in floats {
        let Some(page) = pages.get_mut(pi) else { continue };
        if behind {
            let at = page.behind_at.min(page.items.len());
            let n = items.len();
            page.items.splice(at..at, items);
            page.behind_at = at + n;
        } else {
            page.items.extend(items);
        }
    }
    let reuse = end.map(|end| {
        Box::new(reuse::Reuse { global, blocks: hashes, sections: sections.clone(), marks, raw, end, floats: body_floats, outline: body_outline })
    });
    Layout { pages, outline: flow.outline, reuse, laid_out }
}

/// The mark to lay page `pi` out again from: the one at the top of that page when no paragraph
/// runs onto it from the page before, else the last one before it. Marks taken while an area was
/// already applied (`FlowState::pre`) are skipped.
fn rewind_mark(marks: &[reuse::Mark], pages: &[Page], pi: usize) -> Option<usize> {
    let first_block = pages.get(pi)?.lines.iter().find(|l| l.story == Story::Body).and_then(|l| l.path.first().copied());
    marks.iter().rposition(|m| !m.state.pre() && (m.page < pi || (m.page == pi && first_block.is_none_or(|b| b >= m.block))))
}

/// Comments still open at the start of each paragraph that is inside a comment's range
/// (ranges can span paragraphs), keyed by the paragraph's address.
fn comment_ranges(doc: &Document) -> HashMap<usize, Vec<String>> {
    let mut map = HashMap::new();
    let mut open: Vec<String> = Vec::new();
    fn inl(items: &[crate::model::Inline], open: &mut Vec<String>) {
        for i in items {
            match i {
                crate::model::Inline::Other(e) if e.name == "w:commentRangeStart" => open.push(e.attr("w:id").unwrap_or("").to_string()),
                crate::model::Inline::Other(e) if e.name == "w:commentRangeEnd" => {
                    let id = e.attr("w:id").unwrap_or("");
                    open.retain(|x| x != id);
                }
                crate::model::Inline::Container { children, .. } => inl(children, open),
                _ => {}
            }
        }
    }
    fn walk(blocks: &[Block], open: &mut Vec<String>, map: &mut HashMap<usize, Vec<String>>) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    if !open.is_empty() {
                        map.insert(p as *const _ as usize, open.clone());
                    }
                    inl(&p.inlines, open);
                }
                Block::Table(t) => {
                    for r in t.rows() {
                        for c in r.cells() {
                            walk(&c.blocks, open, map);
                        }
                    }
                }
                Block::Sdt { content, .. } => walk(content, open, map),
                Block::Other(_) => {}
            }
        }
    }
    walk(&doc.body, &mut open, &mut map);
    map
}

/// Is the paragraph at `path` inside a table?
fn in_table(blocks: &[Block], path: &[usize]) -> bool {
    match path.split_first().and_then(|(&i, rest)| blocks.get(i).map(|b| (b, rest))) {
        Some((Block::Table(_), _)) => true,
        Some((Block::Sdt { content, .. }, rest)) => in_table(content, rest),
        _ => false,
    }
}

/// Line numbers (`w:lnNumType`) in the left margin of each column, for body text
/// outside tables, skipping paragraphs with `w:suppressLineNumbers`.
fn line_numbers(ctx: &Ctx, sections: &[(usize, SectionProps)], pages: &mut [Page]) {
    if sections.iter().all(|s| s.1.line_numbers.is_none()) {
        return;
    }
    // Numbers use the "Line Number" character style over the default paragraph style.
    let ln_rpr = Element::new("w:rPr").with_child(Element::new("w:rStyle").with_attr("w:val", "LineNumber"));
    let pstyle = ctx.doc.styles.default_para.clone().unwrap_or_else(|| "Normal".into());
    let st = para::rstyle(ctx, &pstyle, Some(&ln_rpr), None, false);
    let fm = &st.fm[0];
    let color = st.rp.color.unwrap_or(Color::BLACK);
    let mut suppressed: HashMap<Vec<usize>, bool> = HashMap::new();
    let mut n = 0u32;
    let mut last_sec = usize::MAX;
    for page in pages.iter_mut() {
        let sp = &sections[page.section.min(sections.len() - 1)].1;
        let Some(ln) = &sp.line_numbers else {
            last_sec = page.section;
            continue;
        };
        let new_sec = page.section != last_sec;
        if ln.restart == "newPage" || (new_sec && (ln.restart == "newSection" || last_sec == usize::MAX)) {
            n = ln.start - 1;
        }
        last_sec = page.section;
        let cols = sp.columns();
        let dist = ln.distance.unwrap_or(if cols.len() > 1 { 9.35 } else { 18.0 });
        let mut out = Vec::new();
        let mut last_line: Option<(Vec<usize>, f32)> = None;
        for l in &page.lines {
            if l.story != Story::Body || l.path.first() == Some(&usize::MAX) || in_table(&ctx.doc.body, &l.path) {
                continue;
            }
            // A line is listed once even if its paragraph was split (same path and baseline).
            if last_line.as_ref().is_some_and(|(p, b)| *p == l.path && (*b - l.baseline).abs() < 0.01) {
                continue;
            }
            last_line = Some((l.path.clone(), l.baseline));
            let sup = *suppressed.entry(l.path.clone()).or_insert_with(|| {
                crate::edit::para_in(&ctx.doc.body, &l.path).is_some_and(|p| {
                    // Frames (drop caps included) aren't numbered.
                    let pp = ctx.res.para(p.ppr.as_ref(), None);
                    pp.suppress_line_numbers || pp.frame
                })
            });
            if sup {
                continue;
            }
            n += 1;
            if !n.is_multiple_of(ln.count_by) {
                continue;
            }
            // The column the line sits in.
            let base_x = sp.margin_left + sp.gutter;
            let col_x = cols.iter().rev().map(|c| base_x + c.0).find(|&x| x <= l.left + 0.5).unwrap_or(base_x);
            let text = n.to_string();
            let mut glyphs = Vec::new();
            let mut chars = Vec::new();
            let w: f32 = text.chars().map(|c| fm.font.glyph(c).1 * st.size / fm.font.upm).sum();
            let mut x = col_x - dist - w;
            for c in text.chars() {
                let (g, adv) = fm.font.glyph(c);
                glyphs.push((g, x));
                chars.push(c);
                x += adv * st.size / fm.font.upm;
            }
            out.push(Item::Glyphs {
                font: fm.font.clone(),
                size: st.size,
                color,
                y: l.baseline,
                glyphs,
                chars,
                synth_bold: fm.synth_bold,
                synth_italic: fm.synth_italic,
                scale_x: 1.0,
                fx: TextFx::default(),
            });
        }
        page.items.extend(out);
    }
}

/// Outline view: the ⊕ / ⊖ / ◦ symbol in front of a block's first line.
fn outline_symbol(flow: &mut Flow, from: (usize, usize), block: usize, x: f32, sym: u8) {
    let mut at = None;
    for (pi, page) in flow.pages.iter().enumerate().skip(from.0) {
        let start = if pi == from.0 { from.1 } else { 0 };
        if let Some(l) = page.lines.iter().skip(start).find(|l| l.story == Story::Body && l.path.first() == Some(&block)) {
            at = Some((pi, l.top, l.baseline));
            break;
        }
    }
    let Some((pi, top, base)) = at else { return };
    let grey = Color(0x59, 0x59, 0x59);
    let r = if sym == 0 { 2.5 } else { 5.0 };
    let cy = if sym == 0 { base - 4.0 } else { (base - 4.5).max(top + r) };
    let pts: Vec<(f32, f32)> = (0..24).map(|k| {
        let a = k as f32 / 24.0 * std::f32::consts::TAU;
        (x + r * a.cos(), cy + r * a.sin())
    }).collect();
    let items = &mut flow.pages[pi].items;
    items.push(Item::Path { pts, closed: true, fill: Some(Color::WHITE), stroke: Some((grey, 0.9)) });
    if sym != 0 {
        items.push(Item::Rect { x: x - 3.0, y: cy - 0.45, w: 6.0, h: 0.9, color: grey });
    }
    if sym == 1 {
        items.push(Item::Rect { x: x - 0.45, y: cy - 3.0, w: 0.9, h: 6.0, color: grey });
    }
}

/// Outline view ▸ Show First Line Only: drop the later lines of a body paragraph and pull
/// what follows up.
fn outline_first_line(flow: &mut Flow, from: (usize, usize), block: usize) {
    if from.0 + 1 != flow.pages.len() {
        return;
    }
    let page = &mut flow.pages[from.0];
    let mine: Vec<usize> = (from.1..page.lines.len()).filter(|&k| page.lines[k].story == Story::Body && page.lines[k].path.first() == Some(&block)).collect();
    if mine.len() < 2 {
        return;
    }
    let first_bottom = page.lines[mine[0]].bottom;
    let cut = page.lines[mine[1]].top;
    let last_bottom = page.lines[*mine.last().unwrap()].bottom;
    for k in mine.iter().skip(1).rev() {
        page.lines.remove(*k);
    }
    // Nothing after this paragraph is on the page yet, so everything from the second line down is its own.
    page.items.retain(|it| it.top_bottom().0 < cut - 0.5);
    // Keep the caret able to reach the end: the first line stands for the whole paragraph.
    if let Some(l) = page.lines.iter_mut().find(|l| l.story == Story::Body && l.path.first() == Some(&block)) {
        let len = l.para_len;
        l.end = len;
    }
    flow.y -= last_bottom - first_bottom;
}
