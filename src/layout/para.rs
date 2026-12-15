//! Paragraph layout: atoms → lines → positioned items.

use super::drawing::{self, DrawKind, DrawingObj};
use super::{Ctx, Exclusion, Flow, Frag, Item, LineInfo, Story, TextFx};
use crate::fonts::FontMatch;
use crate::model::{item_len, Block, Inline, Paragraph, RunItem};
use crate::props::{Align, Border, Color, LineRule, ListCounters, ParaProps, RunProps, TableCtx, VertAlign};
use crate::xml::Element;
use std::rc::Rc;

#[derive(Clone)]
pub struct RStyle {
    pub rp: RunProps,
    pub fm: [FontMatch; 4],
    pub size: f32,
    pub size_cs: f32,
    pub raise: f32,
}

#[derive(Clone)]
pub struct PageNums {
    pub page: i32,
    pub total: i32,
    /// Pages in this page's section (SECTIONPAGES); 0 = not known yet.
    pub sect_total: i32,
    pub fmt: String,
    /// STYLEREF results for this page: lower-case style name or id → (first, last) text of a
    /// paragraph in that style on the page (or the last one before it).
    pub refs: std::rc::Rc<std::collections::HashMap<String, (String, String)>>,
}

#[derive(Clone)]
pub enum AK {
    Char(char),
    Space(char),
    Tab,
    LineBreak,
    PageBreak,
    ColumnBreak,
    Obj(Rc<DrawingObj>),
    /// Marks where a floating object is anchored; the objects themselves are in `Measured::floats`.
    Float,
    FootnoteRef(String),
}

#[derive(Clone)]
pub struct Atom {
    pub kind: AK,
    pub off: Option<usize>,
    pub st: Rc<RStyle>,
    pub font: Option<FontMatch>,
    pub size: f32,
    pub glyph: Option<char>,
    pub w: f32,
    pub asc: f32,
    pub desc: f32,
    pub is_obj: bool,
    /// Part of a tracked change (gets a change bar).
    pub rev: bool,
}

pub struct Line {
    pub start: usize,
    pub end: usize,
    pub xs: Vec<f32>,
    pub widths: Vec<f32>,
    pub height: f32,
    pub baseline: f32,
    pub y_skip: f32,
    pub left: f32,
    pub right: f32,
    pub forced: Option<AKBreak>,
    pub last: bool,
    pub label: Vec<(Atom, f32)>,
    pub tab_leaders: Vec<(f32, f32, String, Rc<RStyle>)>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum AKBreak {
    Line,
    Page,
    Column,
}

pub struct Measured {
    pub pp: ParaProps,
    pub atoms: Vec<Atom>,
    pub lines: Vec<Line>,
    pub mark: Rc<RStyle>,
    pub para_len: usize,
    pub floats: Vec<Rc<DrawingObj>>,
    pub footnotes: Vec<Vec<String>>,
}

impl Measured {
    pub fn height(&self) -> f32 {
        self.lines.iter().map(|l| l.height + l.y_skip).sum()
    }
}

// ---------------------------------------------------------------------------
// Style resolution with per-pass caching

pub fn rstyle(ctx: &Ctx, pstyle: &str, rpr: Option<&Element>, tctx: Option<&TableCtx>, is_mark: bool) -> Rc<RStyle> {
    let key = (pstyle.to_string(), rpr.map(|r| r as *const Element as usize).unwrap_or(0), Ctx::tctx_key(tctx), is_mark);
    if let Some(s) = ctx.style_cache.borrow().get(&key) {
        return s.clone();
    }
    let rp = ctx.res.run(pstyle, rpr, tctx);
    let f = |fam: &str, cs: bool| {
        let (b, i) = if cs { (rp.bold_cs, rp.italic_cs) } else { (rp.bold, rp.italic) };
        ctx.fonts.resolve(fam, b, i)
    };
    let fm = [f(&rp.font_ascii, false), f(&rp.font_hansi, false), f(&rp.font_ea, false), f(&rp.font_cs, true)];
    let (mut size, mut size_cs, mut raise) = (rp.size, rp.size_cs, rp.position);
    match rp.vert_align {
        VertAlign::Super => {
            raise += rp.size * 0.33;
            size *= 0.65;
            size_cs *= 0.65;
        }
        VertAlign::Sub => {
            raise -= rp.size * 0.14;
            size *= 0.65;
            size_cs *= 0.65;
        }
        VertAlign::Baseline => {}
    }
    let s = Rc::new(RStyle { rp, fm, size, size_cs, raise });
    ctx.style_cache.borrow_mut().insert(key, s.clone());
    s
}

fn is_cjk(c: u32) -> bool {
    matches!(c, 0x1100..=0x11FF | 0x2E80..=0x2FDF | 0x2FF0..=0x303F | 0x3040..=0x31FF | 0x3200..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

fn is_complex(c: u32) -> bool {
    matches!(c, 0x0590..=0x08FF | 0x0900..=0x0DFF | 0x0E00..=0x0EFF | 0x0F00..=0x0FFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

fn slot(c: char, rp: &RunProps) -> usize {
    let cp = c as u32;
    if rp.cs || rp.rtl || is_complex(cp) {
        return 3;
    }
    if is_cjk(cp) {
        return 2;
    }
    if cp < 0x80 {
        return 0;
    }
    if rp.hint.as_deref() == Some("eastAsia") && matches!(cp, 0x2018..=0x201F | 0x2026 | 0x00B7 | 0x2014 | 0x2015) {
        return 2;
    }
    1
}

/// The capital shown for `c` under All Caps / Small Caps. Greek capitals drop the tonos (as Word
/// and Greek typesetting do) but keep the dialytika: "ΡΕΎΜΑ" → "ΡΕΥΜΑ", "ΐ" → "Ϊ".
fn caps_char(c: char) -> char {
    match c {
        'ά' | 'Ά' => 'Α',
        'έ' | 'Έ' => 'Ε',
        'ή' | 'Ή' => 'Η',
        'ί' | 'Ί' => 'Ι',
        'ό' | 'Ό' => 'Ο',
        'ύ' | 'Ύ' => 'Υ',
        'ώ' | 'Ώ' => 'Ω',
        'ΐ' | 'ϊ' => 'Ϊ',
        'ΰ' | 'ϋ' => 'Ϋ',
        _ => c.to_uppercase().next().unwrap_or(c),
    }
}

fn make_char_atom(ctx: &Ctx, c: char, st: &Rc<RStyle>, off: Option<usize>) -> Atom {
    let rp = &st.rp;
    let s = slot(c, rp);
    let mut size = if s == 3 { st.size_cs } else { st.size };
    let mut ch = c;
    if rp.caps || rp.small_caps {
        let up = caps_char(c);
        if rp.small_caps && !rp.caps && up != c {
            size *= 0.8;
        }
        ch = up;
    }
    let mut fm = st.fm[s].clone();
    // One cache lookup gives both "is it in this font" and the advance.
    let mut glyph = fm.font.glyph(ch);
    if glyph.0.0 == 0 && !matches!(ch, ' ' | '\u{00A0}' | '\u{200B}') {
        if let Some(f) = ctx.fonts.fallback_for(ch, rp.bold, rp.italic) {
            fm = f;
            glyph = fm.font.glyph(ch);
        }
    }
    let base = glyph.1 * size / fm.font.upm;
    let w = base * rp.scale / 100.0 + rp.spacing + if fm.synth_bold { size * 0.02 } else { 0.0 };
    let f = &fm.font;
    let asc = f.ascent(size) + f.leading(size) + st.raise.max(0.0);
    let desc = f.descent(size) - st.raise.min(0.0);
    let kind = if matches!(c, ' ' | '\u{00A0}' | '\u{3000}') { AK::Space(c) } else { AK::Char(ch) };
    Atom { kind, off, st: st.clone(), font: Some(fm), size, glyph: Some(ch), w, asc, desc, is_obj: false, rev: false }
}

fn simple_atom(kind: AK, st: &Rc<RStyle>, off: Option<usize>) -> Atom {
    let f = &st.fm[0].font;
    Atom {
        kind,
        off,
        st: st.clone(),
        font: Some(st.fm[0].clone()),
        size: st.size,
        glyph: None,
        w: 0.0,
        asc: f.ascent(st.size) + f.leading(st.size),
        desc: f.descent(st.size),
        is_obj: false,
        rev: false,
    }
}

/// Run style as shown for review: tracked insertions/deletions in the author's colour
/// (All Markup) and commented text shaded.
fn review_style(ctx: &Ctx, st: Rc<RStyle>, format_change: bool) -> (Rc<RStyle>, bool) {
    use super::Markup;
    let rev = ctx.rev.borrow().clone();
    let commented = ctx.opts.show_comments && !ctx.comment_active.borrow().is_empty();
    let changed = rev.is_some() || format_change;
    let markup = ctx.opts.markup;
    let recolor = markup == Markup::All && rev.is_some();
    if !recolor && !commented {
        return (st, changed);
    }
    let mut s = (*st).clone();
    if let (true, Some((del, author))) = (recolor, &rev) {
        let c = super::author_color(author);
        s.rp.color = Some(c);
        if *del {
            s.rp.strike = true;
        } else {
            s.rp.underline = Some("single".into());
            s.rp.underline_color = Some(c);
        }
    }
    if commented && s.rp.highlight.is_none() {
        s.rp.shading = Some(Color(0xFB, 0xE4, 0xD5));
    }
    (Rc::new(s), changed)
}

// ---------------------------------------------------------------------------
// Atom building

/// Mail merge fields (shaded by Highlight Merge Fields).
pub fn is_merge_instr(instr: &str) -> bool {
    let kw = instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
    matches!(kw.as_str(), "MERGEFIELD" | "ADDRESSBLOCK" | "GREETINGLINE" | "NEXT" | "NEXTIF" | "SKIPIF" | "MERGEREC" | "MERGESEQ")
}

struct FieldState {
    stack: Vec<(String, bool)>, // (instr, in_result)
}

/// A number field's result (PAGE, NUMPAGES…) with its switches applied: `\* roman`, `\* ROMAN`,
/// `\* alphabetic`, `\* Arabic`, `\* ArabicDash`, `\* Ordinal`, `\* CardText`, `\* OrdText`, `\* Hex`,
/// the case switches (`Upper`, `Lower`, `Caps`, `FirstCap`) and a numeric picture (`\# "00"`).
/// Without a format switch the number uses `default_fmt` (the section's page-number format).
pub fn field_number(n: i32, instr: &str, default_fmt: &str) -> String {
    use crate::props::format_number;
    let toks: Vec<&str> = instr.split_whitespace().collect();
    let mut text: Option<String> = None;
    let mut case: Option<String> = None;
    for w in toks.windows(2) {
        if w[0] != "\\*" {
            continue;
        }
        let sw = w[1].trim_matches('"');
        let lower = sw.chars().all(|c| !c.is_uppercase());
        let t = match sw.to_ascii_lowercase().as_str() {
            "arabic" => format_number(n, "decimal"),
            "arabicdash" => format_number(n, "numberInDash"),
            "roman" => format_number(n, if lower { "lowerRoman" } else { "upperRoman" }),
            "alphabetic" => format_number(n, if lower { "lowerLetter" } else { "upperLetter" }),
            "ordinal" => format_number(n, "ordinal"),
            "cardtext" => format_number(n, "cardinalText").to_lowercase(),
            "ordtext" => format_number(n, "ordinalText").to_lowercase(),
            "hex" => format!("{n:X}"),
            "upper" | "lower" | "caps" | "firstcap" => {
                case = Some(sw.to_ascii_lowercase());
                continue;
            }
            _ => continue,
        };
        text = Some(t);
    }
    let mut out = match (text, crate::references::field_switch(instr, "\\#")) {
        (Some(t), _) => t,
        (None, Some(pic)) => {
            // Digits placeholders: 0 = always shown (zero padded), # = shown when needed.
            match (pic.find(['0', '#']), pic.rfind(['0', '#'])) {
                (Some(a), Some(b)) => {
                    let zeros = pic[a..=b].chars().filter(|c| *c == '0').count();
                    format!("{}{:0zeros$}{}", &pic[..a], n, &pic[b + 1..])
                }
                _ => pic,
            }
        }
        (None, None) => format_number(n, default_fmt),
    };
    match case.as_deref() {
        Some("upper") => out = out.to_uppercase(),
        Some("lower") => out = out.to_lowercase(),
        Some("caps") => {
            out = out.split(' ').map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }).collect::<Vec<_>>().join(" ")
        }
        Some("firstcap") => {
            let mut c = out.chars();
            out = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
        }
        _ => {}
    }
    out
}

pub fn build_atoms(
    ctx: &Ctx,
    p: &Paragraph,
    pp: &ParaProps,
    story: &Story,
    tctx: Option<&TableCtx>,
    pn: Option<&PageNums>,
) -> (Vec<Atom>, usize, Vec<Rc<DrawingObj>>) {
    let mut atoms = Vec::new();
    let mut floats = Vec::new();
    let mut off = 0usize;
    let part = ctx.story_part(story);
    let mut fs = FieldState { stack: Vec::new() };
    let pstyle = pp.style_id.clone();
    *ctx.comment_active.borrow_mut() = ctx.comment_open.get(&(p as *const Paragraph as usize)).cloned().unwrap_or_default();
    *ctx.rev.borrow_mut() = None;

    fn hidden_by_field(fs: &FieldState) -> bool {
        fs.stack.iter().any(|(_, in_result)| !*in_result)
    }
    fn field_override(fs: &FieldState, pn: Option<&PageNums>) -> Option<String> {
        let (instr, in_result) = fs.stack.last()?;
        if !*in_result {
            return None;
        }
        let kw = instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
        let pn = pn?;
        match kw.as_str() {
            "PAGE" => Some(field_number(pn.page, instr, &pn.fmt)),
            "NUMPAGES" if pn.total > 0 => Some(field_number(pn.total, instr, "decimal")),
            "SECTIONPAGES" if pn.sect_total > 0 => Some(field_number(pn.sect_total, instr, "decimal")),
            "STYLEREF" => {
                let (first, last) = pn.refs.get(&crate::references::field_arg(instr).to_lowercase())?;
                Some(if instr.contains("\\l") { last.clone() } else { first.clone() })
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rec(
        ctx: &Ctx,
        items: &[Inline],
        deleted: bool,
        atoms: &mut Vec<Atom>,
        floats: &mut Vec<Rc<DrawingObj>>,
        off: &mut usize,
        fs: &mut FieldState,
        pstyle: &str,
        tctx: Option<&TableCtx>,
        part: &str,
        pn: Option<&PageNums>,
    ) {
        for it in items {
            match it {
                Inline::Run(r) => {
                    let st = rstyle(ctx, pstyle, r.rpr.as_ref(), tctx, false);
                    let format_change = r.rpr.as_ref().is_some_and(|x| x.child("w:rPrChange").is_some());
                    let (st, in_rev) = review_style(ctx, st, format_change);
                    let markup = ctx.opts.markup;
                    let in_ins = ctx.rev.borrow().as_ref().is_some_and(|(d, _)| !d);
                    // The original view hides insertions (they keep their caret offsets).
                    let hidden = st.rp.vanish || (markup == super::Markup::Original && in_ins);
                    let first_atom = atoms.len();
                    for item in &r.items {
                        let len = item_len(item);
                        if deleted {
                            // Deleted text takes no caret positions; shown struck through in All
                            // Markup and as normal text in the original view.
                            if matches!(markup, super::Markup::All | super::Markup::Original)
                                && let RunItem::DelText(t) = item {
                                    for c in t.chars() {
                                        atoms.push(make_char_atom(ctx, c, &st, None));
                                    }
                                }
                            continue;
                        }
                        let o = *off;
                        *off += len;
                        match item {
                            RunItem::FldChar { kind, .. } => match kind.as_str() {
                                "begin" => fs.stack.push((String::new(), false)),
                                "separate" => {
                                    let ov = field_override(&FieldState { stack: fs.stack.iter().map(|(i, _)| (i.clone(), true)).collect() }, pn);
                                    if let Some(top) = fs.stack.last_mut() {
                                        top.1 = true;
                                    }
                                    if let Some(text) = ov {
                                        for c in text.chars() {
                                            atoms.push(make_char_atom(ctx, c, &st, None));
                                        }
                                        // Mark that cached result must be skipped.
                                        if let Some(top) = fs.stack.last_mut() {
                                            top.0.push_str("\u{1}SKIP");
                                        }
                                    }
                                }
                                "end" => {
                                    if let Some((instr, in_result)) = fs.stack.pop() {
                                        if !in_result {
                                            // Field without a cached result.
                                            let tmp = FieldState { stack: vec![(instr, true)] };
                                            if let Some(text) = field_override(&tmp, pn) {
                                                for c in text.chars() {
                                                    atoms.push(make_char_atom(ctx, c, &st, None));
                                                }
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            },
                            RunItem::InstrText(t) => {
                                if let Some(top) = fs.stack.last_mut() {
                                    if !top.1 {
                                        top.0.push_str(t);
                                    }
                                }
                            }
                            _ if hidden_by_field(fs) => {}
                            _ if fs.stack.last().is_some_and(|(i, r)| *r && i.ends_with("\u{1}SKIP")) => {}
                            _ if hidden => {}
                            RunItem::Text(t) => {
                                // Mailings ▸ Highlight Merge Fields: grey behind merge field results.
                                let shaded;
                                let st = if ctx.opts.highlight_merge && fs.stack.iter().any(|(i, r)| *r && is_merge_instr(i)) {
                                    let mut s2 = (*st).clone();
                                    s2.rp.shading = Some(Color(0xD9, 0xD9, 0xD9));
                                    shaded = Rc::new(s2);
                                    &shaded
                                } else {
                                    &st
                                };
                                for (k, c) in t.chars().enumerate() {
                                    atoms.push(make_char_atom(ctx, c, st, Some(o + k)));
                                }
                            }
                            RunItem::Tab => atoms.push(simple_atom(AK::Tab, &st, Some(o))),
                            RunItem::Break { kind, .. } => {
                                let k = match kind.as_deref() {
                                    Some("page") => AK::PageBreak,
                                    Some("column") => AK::ColumnBreak,
                                    _ => AK::LineBreak,
                                };
                                atoms.push(simple_atom(k, &st, Some(o)));
                            }
                            RunItem::CarriageReturn => atoms.push(simple_atom(AK::LineBreak, &st, Some(o))),
                            RunItem::NoBreakHyphen => atoms.push(make_char_atom(ctx, '\u{2011}', &st, Some(o))),
                            RunItem::SoftHyphen => {
                                let mut a = make_char_atom(ctx, '\u{00AD}', &st, Some(o));
                                a.w = 0.0;
                                a.glyph = None;
                                atoms.push(a);
                            }
                            RunItem::Sym { font, ch } => {
                                let mut rp2 = st.rp.clone();
                                rp2.font_ascii = font.clone();
                                rp2.font_hansi = font.clone();
                                let fm = ctx.fonts.resolve(font, rp2.bold, rp2.italic);
                                let s2 = Rc::new(RStyle { rp: rp2, fm: [fm.clone(), fm.clone(), fm.clone(), fm], size: st.size, size_cs: st.size_cs, raise: st.raise });
                                let mut a = make_char_atom(ctx, *ch, &s2, Some(o));
                                if let Some(f) = &a.font {
                                    if !f.font.has_glyph(*ch) && f.font.symbol {
                                        a.w = f.font.advance(*ch, st.size);
                                    }
                                }
                                atoms.push(a);
                            }
                            RunItem::Drawing(d) => push_drawing(ctx, d, &st, Some(o), part, atoms, floats),
                            RunItem::Other(e) if crate::math::is_math(e) => {
                                // An equation: one object on the baseline, one caret position.
                                let color = st.rp.color.unwrap_or(Color::BLACK);
                                let (items, w, h, desc) = crate::math::layout(e, ctx.fonts, st.size, color);
                                let mut obj = DrawingObj::new(w, h, DrawKind::Items(items));
                                obj.desc = desc;
                                obj.name = "\u{1}eq".into();
                                push_obj(ctx, obj, &st, Some(o), atoms, floats);
                            }
                            RunItem::Other(e) => {
                                if e.name == "mc:AlternateContent" {
                                    if let Some(d) = drawing::alternate_drawing(e) {
                                        push_drawing(ctx, d, &st, Some(o), part, atoms, floats);
                                    } else if let Some(pict) = e.find_local("pict") {
                                        if let Some(obj) = drawing::parse_vml(pict, ctx, part) {
                                            push_obj(ctx, obj, &st, if len > 0 { Some(o) } else { None }, atoms, floats);
                                        }
                                    }
                                } else if e.name == "w:pict" || e.name == "w:object" {
                                    // One character in the text (model::item_len): it always gets its
                                    // caret stop, as an empty object when the VML isn't drawable.
                                    let obj = drawing::parse_vml(e, ctx, part).unwrap_or_else(|| DrawingObj::new(0.0, 0.0, DrawKind::Items(Vec::new())));
                                    push_obj(ctx, obj, &st, Some(o), atoms, floats);
                                } else if e.name == "w:footnoteReference" || e.name == "w:endnoteReference" {
                                    let id = e.attr("w:id").unwrap_or("").to_string();
                                    let endnote = e.name == "w:endnoteReference";
                                    let n = ctx.note_number(&id, endnote);
                                    let mut first = true;
                                    for c in n.chars() {
                                        // The reference is one caret position (its first digit).
                                        let mut a = make_char_atom(ctx, c, &st, if first { Some(o) } else { None });
                                        if first && !endnote {
                                            a.kind = AK::FootnoteRef(id.clone());
                                            a.glyph = Some(c);
                                        }
                                        first = false;
                                        atoms.push(a);
                                    }
                                } else if e.name == "w:footnoteRef" || e.name == "w:endnoteRef" {
                                    let n = ctx.current_footnote_number();
                                    for c in n.chars() {
                                        atoms.push(make_char_atom(ctx, c, &st, None));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if in_rev {
                        for a in &mut atoms[first_atom..] {
                            a.rev = true;
                        }
                    }
                }
                Inline::Container { shell, children } => {
                    let del = deleted || shell.name == "w:del" || shell.name == "w:moveFrom";
                    // Remember which tracked change we're in (for colours and change bars).
                    let rev_kind = matches!(shell.name.as_str(), "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom")
                        .then(|| (matches!(shell.name.as_str(), "w:del" | "w:moveFrom"), shell.attr("w:author").unwrap_or("").to_string()));
                    let prev_rev = rev_kind.map(|r| ctx.rev.replace(Some(r)));
                    if shell.name == "w:fldSimple" {
                        let instr = shell.attr("w:instr").unwrap_or("").to_string();
                        let tmp = FieldState { stack: vec![(instr, true)] };
                        if let Some(text) = field_override(&tmp, pn) {
                            let st = rstyle(ctx, pstyle, None, tctx, false);
                            for c in text.chars() {
                                atoms.push(make_char_atom(ctx, c, &st, None));
                            }
                            // Count (but don't show) the cached result.
                            let mut dummy_atoms = Vec::new();
                            let mut dummy_floats = Vec::new();
                            rec(ctx, children, del, &mut dummy_atoms, &mut dummy_floats, off, fs, pstyle, tctx, part, pn);
                            continue;
                        }
                    }
                    rec(ctx, children, del, atoms, floats, off, fs, pstyle, tctx, part, pn);
                    if let Some(prev) = prev_rev {
                        *ctx.rev.borrow_mut() = prev;
                    }
                }
                Inline::Other(e) if e.name == "w:commentRangeStart" || e.name == "w:commentRangeEnd" => {
                    let id = e.attr("w:id").unwrap_or("").to_string();
                    let mut open = ctx.comment_active.borrow_mut();
                    if e.name == "w:commentRangeStart" {
                        open.push(id);
                    } else {
                        open.retain(|x| *x != id);
                    }
                }
                Inline::Other(_) => {}
            }
        }
    }
    rec(ctx, &p.inlines, false, &mut atoms, &mut floats, &mut off, &mut fs, &pstyle, tctx, &part, pn);
    apply_kerning(&mut atoms);
    (atoms, off, floats)
}

/// Pair kerning between adjacent characters of the same font run, when the run's
/// w:kern threshold is met (kerning applies only when w:kern is set).
fn apply_kerning(atoms: &mut [Atom]) {
    for i in 0..atoms.len().saturating_sub(1) {
        let (left, right) = atoms.split_at_mut(i + 1);
        let a = &mut left[i];
        let b = &right[0];
        let Some(th) = a.st.rp.kern else { continue };
        if a.size < th || th <= 0.0 && a.st.rp.kern.is_none() {
            continue;
        }
        if !matches!(a.kind, AK::Char(_) | AK::Space(_)) || !matches!(b.kind, AK::Char(_) | AK::Space(_)) {
            continue;
        }
        let (Some(fa), Some(fb)) = (&a.font, &b.font) else { continue };
        if !std::sync::Arc::ptr_eq(&fa.font, &fb.font) || (a.size - b.size).abs() > 0.01 || !Rc::ptr_eq(&a.st, &b.st) {
            continue;
        }
        let (Some(ca), Some(cb)) = (a.glyph, b.glyph) else { continue };
        let ga = fa.font.glyph(ca).0;
        let gb = fa.font.glyph(cb).0;
        let k = fa.font.kern(ga, gb);
        if k != 0.0 {
            a.w += k * a.size / fa.font.upm * a.st.rp.scale / 100.0;
        }
    }
}

fn push_drawing(ctx: &Ctx, d: &Element, st: &Rc<RStyle>, off: Option<usize>, part: &str, atoms: &mut Vec<Atom>, floats: &mut Vec<Rc<DrawingObj>>) {
    match drawing::parse_drawing(d, ctx, part) {
        Some(obj) => push_obj(ctx, obj, st, off, atoms, floats),
        None => {
            // Keep the offset slot so the caret model stays consistent.
            if off.is_some() {
                atoms.push(simple_atom(AK::Float, st, off));
            }
        }
    }
}

fn push_obj(ctx: &Ctx, mut obj: DrawingObj, st: &Rc<RStyle>, off: Option<usize>, atoms: &mut Vec<Atom>, floats: &mut Vec<Rc<DrawingObj>>) {
    obj.src_off = off;
    let obj = Rc::new(obj);
    // Shapes hold paragraphs whose rPr addresses key the style cache: keep them (and
    // groups of them) alive for the whole pass.
    if matches!(obj.kind, DrawKind::Shape { .. } | DrawKind::Group(_)) {
        ctx.keep_alive.borrow_mut().push(obj.clone());
    }
    if obj.anchor.is_some() {
        floats.push(obj.clone());
        let mut a = simple_atom(AK::Float, st, off);
        a.w = 0.0;
        a.asc = 0.0;
        a.desc = 0.0;
        atoms.push(a);
    } else {
        let mut a = simple_atom(AK::Obj(obj.clone()), st, off);
        a.w = obj.w;
        a.asc = obj.h - obj.desc;
        a.desc = obj.desc;
        a.is_obj = true;
        atoms.push(a);
    }
}

// ---------------------------------------------------------------------------
// Line breaking

/// The hyphenation dictionary for a `w:lang` value (BCP 47), loaded once per language.
fn dictionary(lang: Option<&str>) -> Option<std::sync::Arc<hyphenation::Standard>> {
    use hyphenation::{Language, Load, Standard};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static DICTS: OnceLock<Mutex<HashMap<String, Option<Arc<Standard>>>>> = OnceLock::new();
    let tag = lang.unwrap_or("en-US").to_ascii_lowercase();
    let primary = tag.split('-').next().unwrap_or("en").to_string();
    let code = match (primary.as_str(), tag.as_str()) {
        (_, "en-us") => "en-us".to_string(),
        ("en", _) => "en-gb".to_string(),
        ("el", _) => "el-monoton".to_string(),
        (_, "de-ch") => "de-ch-1901".to_string(),
        ("de", _) => "de-1996".to_string(),
        ("sr", _) => "sr-cyrl".to_string(),
        ("mn", _) => "mn-cyrl".to_string(),
        ("no", _) => "nb".to_string(),
        _ => primary,
    };
    let mut map = DICTS.get_or_init(|| Mutex::new(HashMap::new())).lock().ok()?;
    map.entry(code.clone()).or_insert_with(|| Language::try_from_code(&code).and_then(|l| Standard::from_embedded(l).ok()).map(Arc::new)).clone()
}

/// Automatic hyphenation: insert invisible soft hyphens (`U+00AD`, no caret offset) at the
/// dictionary's break points; the line breaker shows a hyphen where it uses one.
fn hyphenate(ctx: &Ctx, atoms: &mut Vec<Atom>) {
    use hyphenation::Hyphenator;
    let mut out: Vec<Atom> = Vec::with_capacity(atoms.len() + atoms.len() / 8);
    let mut i = 0;
    let src = std::mem::take(atoms);
    while i < src.len() {
        let is_letter = |a: &Atom| matches!(a.kind, AK::Char(c) if c.is_alphabetic()) && a.font.is_some();
        if !is_letter(&src[i]) {
            out.push(src[i].clone());
            i += 1;
            continue;
        }
        let mut j = i;
        while j < src.len() && is_letter(&src[j]) && Rc::ptr_eq(&src[j].st, &src[i].st) {
            j += 1;
        }
        let word: String = src[i..j].iter().map(|a| if let AK::Char(c) = a.kind { c } else { ' ' }).collect();
        let n = j - i;
        let caps = word.chars().all(|c| !c.is_lowercase());
        let mut cuts: Vec<usize> = Vec::new();
        // Words of five letters or more, not after a hyphenation-blocking character.
        let lower = word.to_lowercase();
        // Lowercasing can change byte lengths; only use it when the char count is kept.
        if n >= 5
            && !(caps && ctx.doc.settings.no_hyphenate_caps)
            && !src[i].st.rp.vanish
            && lower.chars().count() == n
            && let Some(d) = dictionary(src[i].st.rp.lang.as_deref())
        {
            for b in d.hyphenate(&lower).breaks {
                let k = lower[..b].chars().count();
                if k >= 2 && n - k >= 2 {
                    cuts.push(k);
                }
            }
        }
        for (k, a) in src[i..j].iter().enumerate() {
            if cuts.contains(&k) {
                let mut h = a.clone();
                h.kind = AK::Char('\u{00AD}');
                h.off = None;
                h.w = 0.0;
                h.glyph = None;
                out.push(h);
            }
            out.push(a.clone());
        }
        i = j;
    }
    *atoms = out;
}

/// Maximum fraction by which compatibility mode 15 shrinks inter-word spaces in justified text.
/// Calibrated against the reference: 0.25 reproduces its line breaks exactly on our
/// justified-text corpus (0.20 and 0.30 both diverge).
fn shrink_ratio() -> f32 {
    static R: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *R.get_or_init(|| std::env::var("RDW_SHRINK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.25))
}

fn soft_hyphen_at(atoms: &[Atom], i: usize) -> bool {
    matches!(atoms[i].kind, AK::Char('\u{00AD}'))
}

fn can_break_after(atoms: &[Atom], i: usize) -> bool {
    let a = &atoms[i];
    let next = atoms.get(i + 1);
    match &a.kind {
        AK::Space(c) => *c != '\u{00A0}' && !matches!(next.map(|n| &n.kind), Some(AK::Space(_))),
        AK::Tab | AK::Obj(_) => true,
        AK::Char(c) => {
            let cp = *c as u32;
            if matches!(c, '-' | '\u{2013}' | '\u{2014}' | '\u{00AD}' | '\u{200B}' | '/') && *c != '/' {
                return next.is_some_and(|n| matches!(n.kind, AK::Char(nc) if nc.is_alphanumeric()));
            }
            if is_cjk(cp) {
                // Avoid breaking before closing punctuation.
                return !next.is_some_and(|n| matches!(n.kind, AK::Char(nc) if "、。，．：；？！）」』】〕〉》’”ー々".contains(nc) || matches!(nc, ',' | '.' | ')' | ':' | ';')));
            }
            next.is_some_and(|n| matches!(n.kind, AK::Char(nc) if is_cjk(nc as u32)) || matches!(n.kind, AK::Obj(_)))
        }
        _ => false,
    }
}

pub struct TabCtx<'p> {
    pub pp: &'p ParaProps,
    pub default_tab: f32,
}

impl TabCtx<'_> {
    /// Next tab stop strictly after x: (pos, kind, leader).
    fn next_stop(&self, x: f32) -> (f32, String, String) {
        let mut best: Option<(f32, String, String)> = None;
        for t in &self.pp.tabs {
            if t.kind == "bar" || t.kind == "clear" {
                continue;
            }
            if t.pos > x + 0.05 {
                best = Some((t.pos, t.kind.clone(), t.leader.clone()));
                break;
            }
        }
        // Hanging indent acts as an implicit tab stop.
        if self.pp.ind_first < 0.0 && self.pp.ind_left > x + 0.05 && best.as_ref().is_none_or(|b| b.0 > self.pp.ind_left) {
            return (self.pp.ind_left, "left".into(), "none".into());
        }
        if let Some(b) = best {
            return b;
        }
        let last_custom = self.pp.tabs.iter().filter(|t| t.kind != "bar").map(|t| t.pos).fold(0.0f32, f32::max);
        let base = x.max(last_custom);
        let dt = self.default_tab.max(1.0);
        let k = (base / dt + 1e-3).floor() + 1.0;
        (k * dt, "left".into(), "none".into())
    }
}

/// Width of content after atom `i` until the next tab/break (for right/center/decimal tabs).
fn segment_width(atoms: &[Atom], i: usize, decimal: bool) -> f32 {
    let mut w = 0.0;
    for a in &atoms[i + 1..] {
        match a.kind {
            AK::Tab | AK::LineBreak | AK::PageBreak | AK::ColumnBreak => break,
            AK::Char(c) if decimal && (c == '.' || c == ',') => break,
            _ => w += a.w,
        }
    }
    w
}

pub struct LineLimits {
    pub left: f32,
    pub right: f32,
    pub push: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn break_lines(
    ctx: &Ctx,
    atoms: &mut [Atom],
    pp: &ParaProps,
    mark: &Rc<RStyle>,
    width: f32,
    label: Vec<Atom>,
    label_jc: &str,
    label_suffix: &str,
    grid_pitch: Option<f32>,
    mut limits: impl FnMut(f32, f32, f32) -> LineLimits,
) -> Vec<Line> {
    let tabs = TabCtx { pp, default_tab: ctx.doc.settings.default_tab };
    let screen_view = ctx.opts.view.is_some();
    let mut lines = Vec::new();
    let mut i = 0usize;
    let n = atoms.len();
    let mut first = true;
    let mut y_acc = 0.0f32;
    let mut widths: Vec<f32> = atoms.iter().map(|a| a.w).collect();
    let smart_justify = matches!(pp.align, Align::Justify | Align::Distribute) && ctx.doc.settings.compat_mode >= 15;
    loop {
        let start_x_base = if first { pp.ind_left + pp.ind_first } else { pp.ind_left };
        // The line is at least as tall as an inline object that starts it; such an object
        // also needs its whole width beside any float (else the line goes below the float).
        let mut h_est = mark.fm[0].font.line_height(mark.size);
        let mut lead_w = 0.0;
        if let Some(a) = atoms[i.min(n)..].iter().find(|a| !matches!(a.kind, AK::Float))
            && matches!(a.kind, AK::Obj(_))
        {
            h_est = h_est.max(a.asc + a.desc);
            lead_w = a.w;
        }
        let lim = limits(y_acc, h_est, lead_w);
        let right = (width - pp.ind_right - lim.right).max(start_x_base + 1.0);
        let left_extra = lim.left;
        let mut x = start_x_base + left_extra;
        let mut placed_label = Vec::new();
        let mut leaders = Vec::new();
        if first && !label.is_empty() {
            let lw: f32 = label.iter().map(|a| a.w).sum();
            let mut lx = match label_jc {
                "right" | "end" => x - lw,
                "center" => x - lw / 2.0,
                _ => x,
            };
            for a in &label {
                placed_label.push((a.clone(), lx));
                lx += a.w;
            }
            x = lx;
            match label_suffix {
                "space" => {
                    x += mark.fm[0].font.advance(' ', mark.size);
                }
                "nothing" => {}
                _ => {
                    let (pos, _, _) = tabs.next_stop(x);
                    // List tab never exceeds the right indent; if past, use the next default stop.
                    x = if pos < right { pos } else { x };
                }
            }
        }
        let mut j = i;
        let mut last_break: Option<usize> = None;
        // The last break that isn't a soft hyphen, with the line's content end there.
        let mut last_word_break: Option<(usize, f32)> = None;
        let mut forced = None;
        let mut xs = Vec::new();
        // compatibilityMode 15 may shrink inter-word spaces of justified lines.
        let mut shrinkable = 0.0f32;
        while j < n {
            let a = &atoms[j];
            match &a.kind {
                AK::LineBreak | AK::PageBreak | AK::ColumnBreak => {
                    xs.push(x);
                    widths[j] = 0.0;
                    forced = Some(match a.kind {
                        AK::PageBreak => AKBreak::Page,
                        AK::ColumnBreak => AKBreak::Column,
                        _ => AKBreak::Line,
                    });
                    j += 1;
                    break;
                }
                AK::Tab => {
                    let (pos, kind, leader) = tabs.next_stop(x);
                    // Screen views (Web Layout, Read Mode, Outline) are narrower than the page:
                    // right tabs (tables of contents) end at the text edge.
                    let pos = if screen_view && matches!(kind.as_str(), "right" | "end") { pos.min(right) } else { pos };
                    let w = match kind.as_str() {
                        "right" | "end" => (pos - x - segment_width(atoms, j, false)).max(0.0),
                        "center" => (pos - x - segment_width(atoms, j, false) / 2.0).max(0.0),
                        "decimal" => (pos - x - segment_width(atoms, j, true)).max(0.0),
                        _ => pos - x,
                    };
                    let w = if x + w > right + 0.01 && kind == "left" { (right - x).max(0.0) } else { w };
                    widths[j] = w;
                    if leader != "none" && w > 0.0 {
                        leaders.push((x, w, leader, a.st.clone()));
                    }
                    xs.push(x);
                    x += w;
                    shrinkable = 0.0;
                    last_break = Some(j + 1);
                    last_word_break = Some((j + 1, x));
                    j += 1;
                    continue;
                }
                AK::Space(c) => {
                    xs.push(x);
                    x += widths[j];
                    if *c != '\u{00A0}' {
                        shrinkable += widths[j];
                    }
                    if can_break_after(atoms, j) {
                        last_break = Some(j + 1);
                        last_word_break = Some((j + 1, x - widths[j]));
                    }
                    j += 1;
                    continue;
                }
                _ => {}
            }
            let w = widths[j];
            let fits_by_shrinking = smart_justify && x + w - right <= shrinkable * shrink_ratio() + 0.01;
            if x + w > right + 0.01 && j > i && !fits_by_shrinking {
                // Overflow: break at last opportunity or before this atom.
                let mut brk = last_break.unwrap_or(j);
                if brk > i && soft_hyphen_at(atoms, brk - 1) {
                    // Hyphenation zone: don't hyphenate when breaking at the last space
                    // leaves less than the zone empty (automatic hyphens only).
                    if atoms[brk - 1].off.is_none()
                        && let Some((wb, wx)) = last_word_break
                        && wb > i
                        && right - wx < ctx.doc.settings.hyphenation_zone
                    {
                        brk = wb;
                    }
                    if soft_hyphen_at(atoms, brk - 1) {
                        // The break shows a hyphen.
                        let a = &mut atoms[brk - 1];
                        if let Some(f) = &a.font {
                            widths[brk - 1] = f.font.advance('-', a.size);
                        }
                        a.glyph = Some('-');
                    }
                }
                xs.truncate(brk - i);
                j = brk;
                // Drop trailing leaders beyond break.
                break;
            }
            xs.push(x);
            x += w;
            if can_break_after(atoms, j) {
                if soft_hyphen_at(atoms, j) {
                    // A hyphen must still fit on the line.
                    let hw = atoms[j].font.as_ref().map(|f| f.font.advance('-', atoms[j].size)).unwrap_or(0.0);
                    if x + hw <= right + 0.01 {
                        last_break = Some(j + 1);
                    }
                } else {
                    last_break = Some(j + 1);
                    last_word_break = Some((j + 1, x));
                }
            }
            j += 1;
        }
        // Prevent infinite loop: ensure progress.
        if j == i && i < n {
            xs.push(x);
            j = i + 1;
        }
        let end = j;
        let last = end >= n;
        // Metrics.
        let mut asc_t: f32 = 0.0;
        let mut desc: f32 = 0.0;
        let mut asc_o: f32 = 0.0;
        for a in &atoms[i..end] {
            if matches!(a.kind, AK::Float) {
                continue;
            }
            if a.is_obj {
                asc_o = asc_o.max(a.asc);
            } else {
                asc_t = asc_t.max(a.asc);
                desc = desc.max(a.desc);
            }
        }
        for (a, _) in &placed_label {
            asc_t = asc_t.max(a.asc);
            desc = desc.max(a.desc);
        }
        // The paragraph mark participates in the last line (and empty lines).
        if last || asc_t + asc_o == 0.0 {
            let f = &mark.fm[0].font;
            asc_t = asc_t.max(f.ascent(mark.size) + f.leading(mark.size));
            desc = desc.max(f.descent(mark.size));
        }
        let nat_t = asc_t + desc;
        let (mut height, mut baseline) = match pp.line {
            LineRule::Auto(m) => {
                let h_text = nat_t * m;
                let h = h_text.max(asc_o + desc);
                (h, (asc_t).max(asc_o))
            }
            LineRule::Exact(v) => (v, v - desc),
            LineRule::AtLeast(v) => {
                let nat = asc_t.max(asc_o) + desc;
                if v > nat { (v, v - desc) } else { (nat, asc_t.max(asc_o)) }
            }
        };
        if let Some(pitch) = grid_pitch {
            if pitch > 0.0 && pp.snap_to_grid && !matches!(pp.line, LineRule::Exact(_)) {
                let snapped = (height / pitch - 0.01).ceil().max(1.0) * pitch;
                baseline += (snapped - height) / 2.0;
                height = snapped;
            }
        }
        // Alignment.
        let mut content_end = start_x_base + left_extra;
        let mut last_nonspace = None;
        for (k, a) in atoms[i..end].iter().enumerate() {
            if !matches!(a.kind, AK::Space(_) | AK::LineBreak | AK::PageBreak | AK::ColumnBreak | AK::Float) {
                content_end = xs[k] + widths[i + k];
                last_nonspace = Some(k);
            }
        }
        if let Some((a, lx)) = placed_label.last() {
            content_end = content_end.max(lx + a.w);
        }
        let slack = right - content_end;
        let justify = match pp.align {
            Align::Justify => !last && forced != Some(AKBreak::Page) && !(forced == Some(AKBreak::Line) && ctx.doc.settings.do_not_expand_shift_return),
            Align::Distribute => true,
            _ => false,
        };
        let mut shift = 0.0;
        match pp.align {
            Align::Center => shift = slack / 2.0,
            Align::Right => shift = slack,
            _ => {}
        }
        if shift > 0.0 {
            for x in xs.iter_mut() {
                *x += shift;
            }
            for (_, lx) in placed_label.iter_mut() {
                *lx += shift;
            }
            for l in leaders.iter_mut() {
                l.0 += shift;
            }
        }
        if (justify && slack > 0.0) || (smart_justify && slack < -0.01) {
            if let Some(ln) = last_nonspace {
                // Only spaces after the last tab are stretched.
                let first_k = atoms[i..end].iter().rposition(|a| matches!(a.kind, AK::Tab)).map(|t| t + 1).unwrap_or(0);
                let spaces: Vec<usize> = (first_k..ln).filter(|k| matches!(atoms[i + k].kind, AK::Space(c) if c != '\u{00A0}')).collect();
                if !spaces.is_empty() {
                    let per = slack / spaces.len() as f32;
                    let mut add = 0.0;
                    let mut si = 0;
                    for k in 0..xs.len() {
                        xs[k] += add;
                        if si < spaces.len() && spaces[si] == k {
                            widths[i + k] += per;
                            add += per;
                            si += 1;
                        }
                    }
                }
            }
        }
        let w_line: Vec<f32> = widths[i..end].to_vec();
        lines.push(Line {
            start: i,
            end,
            xs,
            widths: w_line,
            height,
            baseline,
            y_skip: lim.push,
            left: start_x_base + left_extra,
            right,
            forced,
            last,
            label: placed_label,
            tab_leaders: leaders,
        });
        y_acc += height + lim.push;
        first = false;
        i = end;
        if i >= n {
            // A trailing text-wrapping break leaves an empty last line for the paragraph mark.
            // (In compatibility mode 15 the mark after a page/column break stays on the break's line.)
            if forced == Some(AKBreak::Line) {
                let f = &mark.fm[0].font;
                let asc = f.ascent(mark.size) + f.leading(mark.size);
                let desc = f.descent(mark.size);
                let (h, b) = match pp.line {
                    LineRule::Auto(m) => ((asc + desc) * m, asc),
                    LineRule::Exact(v) => (v, v - desc),
                    LineRule::AtLeast(v) => {
                        if v > asc + desc { (v, v - desc) } else { (asc + desc, asc) }
                    }
                };
                if let Some(l) = lines.last_mut() {
                    l.last = false;
                }
                let x0 = pp.ind_left
                    + match pp.align {
                        Align::Center => (width - pp.ind_right - pp.ind_left) / 2.0,
                        Align::Right => width - pp.ind_right - pp.ind_left,
                        _ => 0.0,
                    };
                lines.push(Line {
                    start: n,
                    end: n,
                    xs: vec![],
                    widths: vec![],
                    height: h,
                    baseline: b,
                    y_skip: 0.0,
                    left: x0,
                    right,
                    forced: None,
                    last: true,
                    label: vec![],
                    tab_leaders: vec![],
                });
            }
            break;
        }
    }
    if lines.is_empty() {
        // Empty paragraph.
        let f = &mark.fm[0].font;
        let asc = f.ascent(mark.size) + f.leading(mark.size);
        let desc = f.descent(mark.size);
        let (mut h, mut b) = match pp.line {
            LineRule::Auto(m) => ((asc + desc) * m, asc),
            LineRule::Exact(v) => (v, v - desc),
            LineRule::AtLeast(v) => {
                if v > asc + desc { (v, v - desc) } else { (asc + desc, asc) }
            }
        };
        if let Some(pitch) = grid_pitch {
            if pitch > 0.0 && pp.snap_to_grid && !matches!(pp.line, LineRule::Exact(_)) {
                let s = (h / pitch - 0.01).ceil().max(1.0) * pitch;
                b += (s - h) / 2.0;
                h = s;
            }
        }
        let mut label_placed = Vec::new();
        let mut x = pp.ind_left + pp.ind_first;
        let lw: f32 = label.iter().map(|a| a.w).sum();
        x = match label_jc {
            "right" => x - lw,
            "center" => x - lw / 2.0,
            _ => x,
        };
        for a in &label {
            label_placed.push((a.clone(), x));
            x += a.w;
        }
        let x0 = match pp.align {
            Align::Center => (pp.ind_left + width - pp.ind_right) / 2.0,
            Align::Right => width - pp.ind_right,
            _ => {
                if label.is_empty() {
                    pp.ind_left + pp.ind_first
                } else {
                    let (pos, _, _) = tabs.next_stop(x);
                    if label_suffix == "tab" { pos } else { x }
                }
            }
        };
        lines.push(Line {
            start: 0,
            end: 0,
            xs: vec![],
            widths: vec![],
            height: h,
            baseline: b,
            y_skip: 0.0,
            left: x0,
            right: width - pp.ind_right,
            forced: None,
            last: true,
            label: label_placed,
            tab_leaders: vec![],
        });
    }
    // Write back stretched/tab widths.
    for l in &lines {
        for (k, w) in l.widths.iter().enumerate() {
            if let Some(a) = atoms.get_mut(l.start + k) {
                a.w = *w;
            }
        }
    }
    lines
}

// ---------------------------------------------------------------------------
// Measure a paragraph

#[allow(clippy::too_many_arguments)]
pub fn measure(
    ctx: &Ctx,
    p: &Paragraph,
    story: &Story,
    width: f32,
    tctx: Option<&TableCtx>,
    counters: &mut ListCounters,
    pn: Option<&PageNums>,
    grid_pitch: Option<f32>,
    limits: impl FnMut(f32, f32, f32) -> LineLimits,
) -> Measured {
    let mut pp = ctx.res.para(p.ppr.as_ref(), tctx);
    // A display equation (m:oMathPara) alone in its paragraph is centred by default.
    let mut math_para = None;
    p.visit_runs(&mut |_, r, _| {
        for it in &r.items {
            if let RunItem::Other(e) = it
                && e.name == "m:oMathPara"
                && math_para.is_none()
            {
                math_para = Some(e.clone());
            }
        }
    });
    if let Some(mp) = &math_para {
        if p.plain_text().trim_matches(|c: char| c.is_whitespace() || c == '\u{FFFC}').is_empty() {
            pp.align = match mp.child_local("oMathParaPr").and_then(|x| x.child_local("jc")).and_then(|j| j.attr("m:val")) {
                Some("left") => Align::Left,
                Some("right") => Align::Right,
                _ => Align::Center,
            };
        }
    }
    let mark = rstyle(ctx, &pp.style_id, p.ppr.as_ref().and_then(|x| x.child("w:rPr")), tctx, true);
    let (mut atoms, para_len, floats) = build_atoms(ctx, p, &pp, story, tctx, pn);
    if ctx.doc.settings.auto_hyphenation && !pp.suppress_auto_hyphens {
        hyphenate(ctx, &mut atoms);
    }
    // List label.
    let mut label = Vec::new();
    let mut label_jc = "left".to_string();
    let mut suffix = "tab".to_string();
    if let Some((num_id, ilvl)) = &pp.num {
        if let Some((text, level)) = ctx.res.list_label(num_id, *ilvl, counters) {
            // Label formatting: paragraph mark rPr + level rPr.
            let mut lrpr = p.ppr.as_ref().and_then(|x| x.child("w:rPr")).cloned().unwrap_or_else(|| Element::new("w:rPr"));
            // Remove properties that shouldn't carry to labels.
            lrpr.remove_child("w:u");
            if let Some(lr) = &level.rpr {
                for c in lr.elements() {
                    lrpr.set_child(c.clone(), crate::props::RPR_ORDER);
                }
            }
            // Leak the label rPr into the cache key space via a boxed element kept alive in the style cache.
            let st = {
                let rp = ctx.res.run(&pp.style_id, Some(&lrpr), tctx);
                let f = |fam: &str| ctx.fonts.resolve(fam, rp.bold, rp.italic);
                let fm = [f(&rp.font_ascii), f(&rp.font_hansi), f(&rp.font_ea), f(&rp.font_cs)];
                Rc::new(RStyle { size: rp.size, size_cs: rp.size_cs, raise: rp.position, fm, rp })
            };
            for c in text.chars() {
                let c = if st.fm[0].font.symbol || !st.fm[0].font.has_glyph(c) {
                    // Symbol-font bullets on systems without the font fall back to a generic bullet.
                    if (0xF000..0xF100).contains(&(c as u32)) && !st.fm[0].font.symbol {
                        match c as u32 {
                            0xF0B7 => '•',
                            0xF0A7 => '▪',
                            0xF0D8 => '➢',
                            0xF0FC => '✓',
                            _ => '•',
                        }
                    } else {
                        c
                    }
                } else {
                    c
                };
                label.push(make_char_atom(ctx, c, &st, None));
            }
            label_jc = level.jc.clone();
            suffix = level.suff.clone();
        }
    }
    let lines = break_lines(ctx, &mut atoms, &pp, &mark, width, label, &label_jc, &suffix, grid_pitch, limits);
    let footnotes = lines
        .iter()
        .map(|l| {
            atoms[l.start..l.end]
                .iter()
                .filter_map(|a| if let AK::FootnoteRef(id) = &a.kind { Some(id.clone()) } else { None })
                .collect()
        })
        .collect();
    Measured { pp, atoms, lines, mark, para_len, floats, footnotes }
}

// ---------------------------------------------------------------------------
// Emission

fn auto_color(bg: Option<Color>) -> Color {
    match bg {
        Some(c) if c.luminance() < 0.4 => Color::WHITE,
        _ => Color::BLACK,
    }
}

/// Emit one line at (ox, top) into items/lines.
#[allow(clippy::too_many_arguments)]
pub fn emit_line(
    ctx: &Ctx,
    m: &Measured,
    li: usize,
    ox: f32,
    top: f32,
    story: &Story,
    path: &[usize],
    bg: Option<Color>,
    items: &mut Vec<Item>,
    infos: &mut Vec<LineInfo>,
) {
    let line = &m.lines[li];
    let top = top + line.y_skip;
    let base = top + line.baseline;
    let atoms = &m.atoms[line.start..line.end];
    let para_bg = m.pp.shading.or(bg).or(ctx.page_bg);
    // Change bar in the left margin for lines with tracked changes.
    if matches!(ctx.opts.markup, super::Markup::Simple | super::Markup::All) && *story == Story::Body && atoms.iter().any(|a| a.rev) {
        let c = if ctx.opts.markup == super::Markup::Simple { Color(0xC0, 0x00, 0x00) } else { Color(0x80, 0x80, 0x80) };
        items.push(Item::Rect { x: ox - 14.0, y: top, w: 0.75, h: line.height, color: c });
    }

    // Backgrounds: highlight & run shading.
    for (k, a) in atoms.iter().enumerate() {
        let col = a.st.rp.highlight.or(a.st.rp.shading);
        if let Some(c) = col {
            if matches!(a.kind, AK::LineBreak | AK::PageBreak | AK::ColumnBreak | AK::Float) {
                continue;
            }
            let f = a.font.as_ref().map(|f| f.font.clone()).unwrap_or_else(|| a.st.fm[0].font.clone());
            let y0 = base - f.ascent(a.size) - a.st.raise.max(0.0);
            let h = f.ascent(a.size) + f.descent(a.size);
            items.push(Item::Rect { x: ox + line.xs[k], y: y0, w: a.w + 0.3, h, color: c });
        }
    }

    // Tab leaders.
    for (x, w, leader, st) in &line.tab_leaders {
        let ch = match leader.as_str() {
            "dot" | "middleDot" => '.',
            "hyphen" => '-',
            "underscore" | "heavy" => '_',
            _ => continue,
        };
        let f = &st.fm[0];
        let cw = f.font.advance(ch, st.size).max(1.0);
        let mut gx = x + cw * 0.5;
        let mut glyphs = Vec::new();
        let gid = f.font.glyph(ch).0;
        while gx + cw < x + w - cw * 0.3 {
            glyphs.push((gid, ox + gx));
            gx += cw;
        }
        if !glyphs.is_empty() {
            items.push(Item::Glyphs {
                font: f.font.clone(),
                size: st.size,
                color: st.rp.color.unwrap_or(auto_color(para_bg)),
                y: base,
                chars: vec![ch; glyphs.len()],
                glyphs,
                synth_bold: f.synth_bold,
                synth_italic: f.synth_italic,
                scale_x: 1.0,
                fx: TextFx::of(&st.rp),
            });
        }
    }

    // Label.
    for (a, x) in &line.label {
        if let (Some(f), Some(ch)) = (&a.font, a.glyph) {
            let gid = f.font.glyph(ch).0;
            items.push(Item::Glyphs {
                font: f.font.clone(),
                size: a.size,
                color: a.st.rp.color.unwrap_or(auto_color(para_bg)),
                y: base - a.st.raise,
                glyphs: vec![(gid, ox + x)],
                chars: vec![ch],
                synth_bold: f.synth_bold,
                synth_italic: f.synth_italic,
                scale_x: a.st.rp.scale / 100.0,
                fx: TextFx::of(&a.st.rp),
            });
        }
    }

    // Glyph runs.
    let mut k = 0;
    while k < atoms.len() {
        let a = &atoms[k];
        match &a.kind {
            AK::Char(_) | AK::FootnoteRef(_) => {
                let f = a.font.clone().unwrap();
                let color = a.st.rp.color.unwrap_or(auto_color(a.st.rp.highlight.or(a.st.rp.shading).or(para_bg)));
                // Find the run first, so its vectors are allocated once at their final size.
                let mut kk = k;
                while kk < atoms.len() {
                    let b = &atoms[kk];
                    let same = matches!(b.kind, AK::Char(_) | AK::FootnoteRef(_))
                        && b.font.as_ref().is_some_and(|bf| std::sync::Arc::ptr_eq(&bf.font, &f.font) && bf.synth_bold == f.synth_bold && bf.synth_italic == f.synth_italic)
                        && (b.size - a.size).abs() < 0.01
                        && Rc::ptr_eq(&b.st, &a.st);
                    if !same {
                        break;
                    }
                    kk += 1;
                }
                let mut glyphs = Vec::with_capacity(kk - k);
                let mut chars = Vec::with_capacity(kk - k);
                for (j, b) in atoms.iter().enumerate().take(kk).skip(k) {
                    if let Some(ch) = b.glyph
                        && ch != '\u{00AD}'
                    {
                        glyphs.push((f.font.glyph(ch).0, ox + line.xs[j]));
                        chars.push(ch);
                    }
                }
                if !glyphs.is_empty() {
                    items.push(Item::Glyphs {
                        font: f.font.clone(),
                        size: a.size,
                        color,
                        y: base - a.st.raise,
                        glyphs,
                        chars,
                        synth_bold: f.synth_bold,
                        synth_italic: f.synth_italic,
                        scale_x: a.st.rp.scale / 100.0,
                        fx: TextFx::of(&a.st.rp),
                    });
                }
                k = kk;
                continue;
            }
            AK::Obj(obj) => {
                let x = ox + line.xs[k];
                let y = base - (obj.h - obj.desc) - a.st.raise;
                emit_obj(ctx, obj, x, y, items);
                // Equations are marked apart (`MATH_OFF` + their offset): they're edited, not arranged.
                if let (Story::Body, Some(off)) = (story, a.off)
                    && obj.name == "\u{1}eq"
                {
                    ctx.inline_objects.borrow_mut().push(super::PageObject { x, y, w: obj.w, h: obj.h, path: path.to_vec(), off: MATH_OFF + off, inline: true, rot: 0.0 });
                } else if let (Story::Body, Some(off)) = (story, a.off) {
                    if !obj.name.is_empty() || matches!(obj.kind, DrawKind::Image { .. } | DrawKind::Chart(_) | DrawKind::Group(_) | DrawKind::Shape { .. }) {
                        ctx.inline_objects.borrow_mut().push(super::PageObject { x, y, w: obj.w, h: obj.h, path: path.to_vec(), off, inline: true, rot: obj.rot });
                    }
                }
            }
            _ => {}
        }
        k += 1;
    }

    // Decorations: underline & strike, grouped by style.
    let last_visible = atoms.iter().rposition(|a| !matches!(a.kind, AK::Space(_) | AK::LineBreak | AK::PageBreak | AK::ColumnBreak | AK::Float));
    let mut k = 0;
    while k < atoms.len() {
        let a = &atoms[k];
        let rp = &a.st.rp;
        let has_u = rp.underline.is_some();
        let has_s = rp.strike || rp.dstrike;
        if !(has_u || has_s) || matches!(a.kind, AK::Float | AK::LineBreak | AK::PageBreak | AK::ColumnBreak) || last_visible.is_none_or(|lv| k > lv) {
            k += 1;
            continue;
        }
        let mut kk = k;
        while kk < atoms.len() && Rc::ptr_eq(&atoms[kk].st, &a.st) && last_visible.is_some_and(|lv| kk <= lv) {
            kk += 1;
        }
        let x0 = ox + line.xs[k];
        let x1 = ox + line.xs[kk - 1] + atoms[kk - 1].w;
        let f = a.font.clone().unwrap_or_else(|| a.st.fm[0].clone());
        let fs = a.size / f.font.upm;
        let color = rp.color.unwrap_or(auto_color(para_bg));
        if let Some(u) = &rp.underline {
            let uc = rp.underline_color.unwrap_or(color);
            let th = (f.font.underline_thickness * fs).max(0.5);
            let uy = base - f.font.underline_pos * fs - a.st.raise;
            let words_only = u == "words";
            let segs: Vec<(f32, f32)> = if words_only {
                let mut v = Vec::new();
                let mut s: Option<f32> = None;
                for q in k..kk {
                    let is_space = matches!(atoms[q].kind, AK::Space(_));
                    let qx = ox + line.xs[q];
                    match (s, is_space) {
                        (None, false) => s = Some(qx),
                        (Some(sx), true) => {
                            v.push((sx, qx));
                            s = None;
                        }
                        _ => {}
                    }
                }
                if let Some(sx) = s {
                    v.push((sx, x1));
                }
                v
            } else {
                vec![(x0, x1)]
            };
            for (sx, ex) in segs {
                match u.as_str() {
                    "double" => {
                        items.push(Item::Rect { x: sx, y: uy, w: ex - sx, h: th, color: uc });
                        items.push(Item::Rect { x: sx, y: uy + th * 2.0, w: ex - sx, h: th, color: uc });
                    }
                    "wave" | "wavyHeavy" | "wavyDouble" => {
                        let lw = if u == "wavyHeavy" { th * 1.8 } else { th };
                        let amp = (th * 1.1).max(0.6);
                        let period = (th * 7.0).max(3.0);
                        let step = (period / 16.0).max(0.2);
                        let rows: &[f32] = if u == "wavyDouble" { &[0.0, 1.0] } else { &[0.0] };
                        for row in rows {
                            let y0 = uy + row * (amp * 2.0 + lw * 1.5);
                            let mut x = sx;
                            while x < ex {
                                let ph = (x - sx) / period * std::f32::consts::TAU;
                                let y = y0 + amp * ph.sin();
                                items.push(Item::Rect { x, y: y - lw / 2.0 + th / 2.0, w: step.min(ex - x) + 0.05, h: lw, color: uc });
                                x += step;
                            }
                        }
                    }
                    "thick" => {
                        items.push(Item::Rect { x: sx, y: uy, w: ex - sx, h: th * 2.0, color: uc });
                    }
                    "dotted" | "dash" | "dashLong" | "dotDash" | "dotDotDash" | "dottedHeavy" | "dashedHeavy" | "dashLongHeavy" | "dashDotHeavy" | "dashDotDotHeavy" => {
                        // On/off lengths in units of the line thickness.
                        let pattern: &[f32] = match u.as_str() {
                            "dotted" | "dottedHeavy" => &[1.0, 1.0],
                            "dash" | "dashedHeavy" => &[4.0, 2.5],
                            "dashLong" | "dashLongHeavy" => &[8.0, 3.0],
                            "dotDash" | "dashDotHeavy" => &[4.0, 2.0, 1.0, 2.0],
                            _ => &[4.0, 2.0, 1.0, 2.0, 1.0, 2.0],
                        };
                        let heavy = u.ends_with("Heavy");
                        let h = if heavy { th * 2.0 } else { th };
                        let unit = h.max(0.5);
                        let (mut x, mut i) = (sx, 0);
                        while x < ex {
                            let len = pattern[i % pattern.len()] * unit;
                            if i % 2 == 0 {
                                items.push(Item::Rect { x, y: uy, w: len.min(ex - x), h, color: uc });
                            }
                            x += len;
                            i += 1;
                        }
                    }
                    _ => items.push(Item::Rect { x: sx, y: uy, w: ex - sx, h: th, color: uc }),
                }
            }
        }
        if has_s {
            let th = (f.font.strike_thickness * fs).max(0.5);
            let sy = base - f.font.strike_pos * fs - a.st.raise;
            if rp.dstrike {
                items.push(Item::Rect { x: x0, y: sy - th, w: x1 - x0, h: th, color });
                items.push(Item::Rect { x: x0, y: sy + th, w: x1 - x0, h: th, color });
            } else {
                items.push(Item::Rect { x: x0, y: sy, w: x1 - x0, h: th, color });
            }
        }
        k = kk;
    }

    // Formatting marks.
    if ctx.opts.show_marks {
        let mark_color = Color(0x46, 0x6E, 0xA0);
        let mf = &m.mark.fm[0];
        let push_mark = |ch: char, x: f32, size: f32, items: &mut Vec<Item>| {
            let fm = if mf.font.has_glyph(ch) { mf.clone() } else { ctx.fonts.fallback_for(ch, false, false).unwrap_or(mf.clone()) };
            items.push(Item::Glyphs { font: fm.font.clone(), size, color: mark_color, y: base, glyphs: vec![(fm.font.glyph(ch).0, x)], chars: vec![ch], synth_bold: false, synth_italic: false, scale_x: 1.0, fx: TextFx::default() });
        };
        for (k, a) in atoms.iter().enumerate() {
            match a.kind {
                AK::Space(_) => {
                    let dw = mf.font.advance('·', a.size);
                    push_mark('·', ox + line.xs[k] + (a.w - dw) / 2.0, a.size, items);
                }
                AK::Tab => push_mark('→', ox + line.xs[k] + (a.w - mf.font.advance('→', a.size)).max(0.0) / 2.0, a.size, items),
                AK::LineBreak => push_mark('↵', ox + line.xs[k], a.size, items),
                _ => {}
            }
        }
        if line.last {
            let x = atoms
                .iter()
                .enumerate()
                .filter(|(_, a)| !matches!(a.kind, AK::Float))
                .map(|(k, a)| line.xs[k] + a.w)
                .fold(line.left, f32::max);
            push_mark('¶', ox + x, m.mark.size, items);
        }
    }

    // Caret map.
    let mut carets: Vec<(usize, f32)> = Vec::with_capacity(2 * atoms.len() + 1);
    let mut start = usize::MAX;
    let mut end = 0usize;
    // Largest offset in `carets`: in left-to-right text offsets only grow, so the
    // duplicate check below is O(1) instead of a scan (which made this O(n²) per line).
    let mut max_caret = 0usize;
    for (k, a) in atoms.iter().enumerate() {
        if let Some(o) = a.off {
            carets.push((o, ox + line.xs[k]));
            max_caret = max_caret.max(o);
            start = start.min(o);
            let next_x = ox + line.xs[k] + a.w;
            end = end.max(o + 1);
            if !matches!(a.kind, AK::LineBreak | AK::PageBreak | AK::ColumnBreak) {
                // Provisional caret after this atom (replaced if another atom follows).
                if o + 1 > max_caret || carets.iter().all(|(oo, _)| *oo != o + 1) {
                    carets.push((o + 1, next_x));
                    max_caret = max_caret.max(o + 1);
                }
            }
        }
    }
    carets.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    carets.dedup_by(|b, a| {
        if a.0 == b.0 {
            // Keep the leftmost position for an offset (start of the following atom).
            a.1 = a.1.min(b.1);
            true
        } else {
            false
        }
    });
    if start == usize::MAX {
        // Empty line: caret at the line start.
        let s = if line.start < m.atoms.len() { m.atoms[line.start..].iter().find_map(|a| a.off).unwrap_or(m.para_len) } else { m.para_len };
        let lx = ox + line.left;
        carets = vec![(s, lx)];
        start = s;
        end = s;
    }
    if line.last {
        end = m.para_len;
        if carets.last().is_none_or(|c| c.0 < m.para_len) {
            let x = carets.last().map(|c| c.1).unwrap_or(ox + line.left);
            carets.push((m.para_len, x));
        }
    }
    let lh = line.height;
    carets.shrink_to_fit();
    infos.push(LineInfo {
        story: story.clone(),
        path: path.to_vec(),
        start,
        end,
        para_len: m.para_len,
        top,
        bottom: top + lh,
        baseline: base,
        carets,
        left: ox + line.left,
        right: ox + line.right,
    });
}

/// `PageObject::off` of the n-th equation of a paragraph is `MATH_OFF + n`.
pub const MATH_OFF: usize = 1_000_000;

pub fn emit_obj(ctx: &Ctx, obj: &DrawingObj, x: f32, y: f32, items: &mut Vec<Item>) {
    if obj.hidden {
        return;
    }
    // Points of the box turned about its centre (rotation, then flips first).
    let (cx, cy) = (x + obj.w / 2.0, y + obj.h / 2.0);
    let (sn, cs) = obj.rot.to_radians().sin_cos();
    let place = |pts: Vec<(f32, f32)>| -> Vec<(f32, f32)> {
        pts.into_iter()
            .map(|(px, py)| {
                let (mut dx, mut dy) = (px - obj.w / 2.0, py - obj.h / 2.0);
                if obj.flip.0 {
                    dx = -dx;
                }
                if obj.flip.1 {
                    dy = -dy;
                }
                (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
            })
            .collect()
    };
    match &obj.kind {
        DrawKind::Image { key, data, crop } => {
            items.push(Item::Image { key: key.clone(), data: data.clone(), x, y, w: obj.w, h: obj.h, crop: *crop, rot: obj.rot, flip: obj.flip });
        }
        DrawKind::Shape { fill, line, text, insets, v_anchor, geom, arrows, warp } => {
            if matches!(geom.as_str(), "line" | "straightConnector1" | "bentConnector3" | "curvedConnector3") {
                if let Some((c, w)) = line {
                    let pts = place(vec![(0.0, 0.0), (obj.w, obj.h)]);
                    items.push(Item::Path { pts: pts.clone(), closed: false, fill: None, stroke: Some((*c, *w)) });
                    // Arrow heads at the start (head) and end (tail).
                    let head = |tip: (f32, f32), from: (f32, f32)| -> Vec<(f32, f32)> {
                        let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
                        let len = (dx * dx + dy * dy).sqrt().max(0.01);
                        let (ux, uy) = (dx / len, dy / len);
                        let s = (w * 3.0).max(5.0);
                        vec![tip, (tip.0 - ux * s - uy * s * 0.5, tip.1 - uy * s + ux * s * 0.5), (tip.0 - ux * s + uy * s * 0.5, tip.1 - uy * s - ux * s * 0.5)]
                    };
                    if arrows.0 {
                        items.push(Item::Path { pts: head(pts[0], pts[1]), closed: true, fill: Some(*c), stroke: None });
                    }
                    if arrows.1 {
                        items.push(Item::Path { pts: head(pts[1], pts[0]), closed: true, fill: Some(*c), stroke: None });
                    }
                }
            } else if geom == "rect" && obj.rot == 0.0 {
                if let Some(f) = fill {
                    items.push(Item::Rect { x, y, w: obj.w, h: obj.h, color: *f });
                }
                if let Some((c, w)) = line {
                    items.push(Item::Rect { x, y, w: obj.w, h: *w, color: *c });
                    items.push(Item::Rect { x, y: y + obj.h - w, w: obj.w, h: *w, color: *c });
                    items.push(Item::Rect { x, y, w: *w, h: obj.h, color: *c });
                    items.push(Item::Rect { x: x + obj.w - w, y, w: *w, h: obj.h, color: *c });
                }
            } else {
                let pts = place(super::drawing::geom_path(geom, obj.w, obj.h));
                items.push(Item::Path { pts, closed: true, fill: *fill, stroke: line.map(|(c, w)| (c, w)) });
            }
            if !text.is_empty() {
                let inner_w = (obj.w - insets[0] - insets[2]).max(1.0);
                let mut counters = ListCounters::default();
                // Warped text never wraps (WordArt writes wrap="none"): the warp maps the text's own
                // extent onto the box, so the box's width doesn't matter here.
                let warped = super::warp::supported(warp);
                let lay_w = if warped { inner_w.max(100_000.0) } else { inner_w };
                let pn = ctx.page_nums.borrow().clone();
                let mut fr = layout_blocks(ctx, text, lay_w, &Story::Body, &[usize::MAX], None, &mut counters, pn.as_ref());
                let inner_h = obj.h - insets[1] - insets[3];
                let dy = match v_anchor.as_str() {
                    "ctr" => (inner_h - fr.height) / 2.0,
                    "b" => inner_h - fr.height,
                    _ => 0.0,
                };
                fr.translate(x + insets[0], y + insets[1] + dy.max(0.0));
                if super::warp::supported(warp) {
                    // WordArt Transform: the text fills the box along the preset's path or envelope.
                    super::warp::apply(&mut fr.items, (x + insets[0], y + insets[1], inner_w, inner_h.max(1.0)), warp);
                }
                // A turned shape turns its text with it (flipping doesn't mirror text; a
                // vertical flip turns it upside down, as in Word).
                let turn = obj.rot + if obj.flip.1 { 180.0 } else { 0.0 };
                if turn.rem_euclid(360.0).abs() >= 0.01 {
                    for it in &mut fr.items {
                        it.rotate_about(cx, cy, turn);
                    }
                }
                items.extend(fr.items);
            }
        }
        DrawKind::Group(members) => {
            for (m, mx, my) in members {
                emit_obj(ctx, m, x + mx, y + my, items);
            }
        }
        DrawKind::Chart(c) => {
            for mut it in c.items(ctx.fonts, obj.w, obj.h) {
                it.translate(x, y);
                items.push(it);
            }
        }
        DrawKind::Items(v) => {
            for it in v {
                let mut it = it.clone();
                it.translate(x, y);
                items.push(it);
            }
        }
        DrawKind::TextArt { text, family, bold, italic, color, alpha, rotation } => {
            // Lay the text out at 100pt, then stretch it to fill the box (VML fitshape).
            let fm = ctx.fonts.resolve(family, *bold, *italic);
            let f = &fm.font;
            let size = 100.0;
            let mut glyphs = Vec::new();
            let mut chars = Vec::new();
            let mut gx = 0.0;
            for ch in text.chars() {
                let (g, adv) = f.glyph(ch);
                glyphs.push((g, gx));
                chars.push(ch);
                gx += adv * size / f.upm;
            }
            let (asc, desc) = (f.ascent(size), f.descent(size));
            if gx <= 0.0 || asc + desc <= 0.0 {
                return;
            }
            let (sx, sy) = (obj.w / gx, obj.h / (asc + desc));
            let (sin, cos) = rotation.to_radians().sin_cos();
            let (cx, cy) = (x + obj.w / 2.0, y + obj.h / 2.0);
            // Box-local origin of the glyph baseline, relative to the box centre.
            let (lx, ly) = (-obj.w / 2.0, asc * sy - obj.h / 2.0);
            let m = [sx * cos, sx * sin, -sy * sin, sy * cos, cx + lx * cos - ly * sin, cy + lx * sin + ly * cos];
            items.push(Item::TextArt { font: f.clone(), size, color: *color, alpha: *alpha, glyphs, chars, m });
        }
        DrawKind::Placeholder(label) => {
            if obj.w > 0.0 && obj.h > 0.0 {
                items.push(Item::Placeholder { x, y, w: obj.w, h: obj.h, label: label.clone() });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Paragraph borders & shading

#[derive(Clone, PartialEq)]
pub struct BorderKey {
    left: Option<Border>,
    right: Option<Border>,
    top: Option<Border>,
    bottom: Option<Border>,
    ind: (i32, i32),
}

fn visible(b: &Option<Border>) -> Option<&Border> {
    b.as_ref().filter(|b| b.is_visible())
}

/// Draw shading/borders for a paragraph fragment spanning [y0, y1] (text area).
#[allow(clippy::too_many_arguments)]
fn decorate(pp: &ParaProps, ox: f32, width: f32, y0: f32, y1: f32, draw_top: bool, draw_bottom: bool, items: &mut Vec<Item>, insert_at: usize) {
    let lb = visible(&pp.border_left);
    let rb = visible(&pp.border_right);
    let tb = if draw_top { visible(&pp.border_top) } else { None };
    let bb = if draw_bottom { visible(&pp.border_bottom) } else { None };
    if pp.shading.is_none() && lb.is_none() && rb.is_none() && tb.is_none() && bb.is_none() {
        return;
    }
    let x0 = ox + pp.ind_left - lb.map(|b| b.space + b.width).unwrap_or(0.0);
    let x1 = ox + width - pp.ind_right + rb.map(|b| b.space + b.width).unwrap_or(0.0);
    let top = y0 - tb.map(|b| b.space + b.width).unwrap_or(0.0);
    let bottom = y1 + bb.map(|b| b.space + b.width).unwrap_or(0.0);
    let mut v = Vec::new();
    if let Some(s) = pp.shading {
        v.push(Item::Rect { x: x0, y: top, w: x1 - x0, h: bottom - top, color: s });
    }
    let col = |b: &Border| b.color.unwrap_or(Color::BLACK);
    if let Some(b) = tb {
        v.push(Item::Rect { x: x0, y: top, w: x1 - x0, h: b.width, color: col(b) });
    }
    if let Some(b) = bb {
        v.push(Item::Rect { x: x0, y: bottom - b.width, w: x1 - x0, h: b.width, color: col(b) });
    }
    if let Some(b) = lb {
        v.push(Item::Rect { x: x0, y: top, w: b.width, h: bottom - top, color: col(b) });
    }
    if let Some(b) = rb {
        v.push(Item::Rect { x: x1 - b.width, y: top, w: b.width, h: bottom - top, color: col(b) });
    }
    let at = insert_at.min(items.len());
    items.splice(at..at, v);
}

fn border_extra(pp: &ParaProps) -> (f32, f32) {
    let t = visible(&pp.border_top).map(|b| b.space + b.width).unwrap_or(0.0);
    let b = visible(&pp.border_bottom).map(|b| b.space + b.width).unwrap_or(0.0);
    (t, b)
}

// ---------------------------------------------------------------------------
// Non-paginated layout (cells, headers, text boxes, footnotes)

#[allow(clippy::too_many_arguments)]
pub fn layout_blocks(
    ctx: &Ctx,
    blocks: &[Block],
    width: f32,
    story: &Story,
    path_prefix: &[usize],
    tctx: Option<&TableCtx>,
    counters: &mut ListCounters,
    pn: Option<&PageNums>,
) -> Frag {
    // Text boxes laid out on the way (emit_obj) read the page's numbers from here.
    let saved = pn.map(|p| ctx.page_nums.replace(Some(p.clone())));
    let fr = layout_blocks_inner(ctx, blocks, width, story, path_prefix, tctx, counters, pn);
    if let Some(old) = saved {
        *ctx.page_nums.borrow_mut() = old;
    }
    fr
}

#[allow(clippy::too_many_arguments)]
fn layout_blocks_inner(
    ctx: &Ctx,
    blocks: &[Block],
    width: f32,
    story: &Story,
    path_prefix: &[usize],
    tctx: Option<&TableCtx>,
    counters: &mut ListCounters,
    pn: Option<&PageNums>,
) -> Frag {
    let mut fr = Frag::default();
    let mut y = 0.0f32;
    let mut pending_after = 0.0f32;
    let mut prev: Option<(String, bool)> = None;
    fn walk<'b>(blocks: &'b [Block], prefix: &[usize], out: &mut Vec<(Vec<usize>, &'b Block)>) {
        for (i, b) in blocks.iter().enumerate() {
            let mut p = prefix.to_vec();
            p.push(i);
            match b {
                Block::Sdt { content, .. } => walk(content, &p, out),
                _ => out.push((p, b)),
            }
        }
    }
    let mut flat = Vec::new();
    walk(blocks, path_prefix, &mut flat);
    for (path, b) in flat {
        match b {
            Block::Paragraph(p) => {
                let m = measure(ctx, p, story, width, tctx, counters, pn, None, |_, _, _| LineLimits { left: 0.0, right: 0.0, push: 0.0 });
                let same = prev.as_ref().is_some_and(|(s, _)| *s == m.pp.style_id);
                let prev_ctx = prev.as_ref().is_some_and(|(_, c)| *c);
                let before = if m.pp.contextual && same { 0.0 } else { m.pp.space_before };
                let after_prev = if prev_ctx && same { 0.0 } else { pending_after };
                // Use the larger of space-after and space-before (not their sum).
                y += after_prev.max(before);
                let (bt, bb) = border_extra(&m.pp);
                y += bt;
                let y_start = y;
                // Floats anchored here, positioned within this region (cell, header, text box).
                let placed: Vec<(&Rc<DrawingObj>, f32, f32, bool)> =
                    m.floats.iter().filter_map(|f| f.anchor.as_ref().map(|a| (f, a))).map(|(f, a)| {
                        let page_rel = matches!(a.v_rel.as_str(), "page" | "margin" | "topMargin" | "bottomMargin");
                        let (x, fy) = if page_rel { float_page_pos(ctx, f) } else { region_float_pos(f, width, y_start) };
                        (f, x, fy, page_rel)
                    }).collect();
                // In a table cell, "top and bottom" wrapping moves the paragraph's text
                // below the object. (Header/footer floats never move text or grow the
                // header, so this only applies in cells.)
                let in_cell = tctx.is_some();
                for (f, _, fy, page_rel) in &placed {
                    let a = f.anchor.as_ref().unwrap();
                    if in_cell && !page_rel && a.wrap == "wrapTopAndBottom" && *fy <= y + 0.5 {
                        y = y.max(fy + f.h + a.dist[1]);
                    }
                }
                let insert_at = fr.items.len();
                // Objects here can be clicked and edited like body ones, except inside text boxes
                // (their paths aren't document paths: prefix usize::MAX).
                let findable = path.first() != Some(&usize::MAX);
                for li in 0..m.lines.len() {
                    let cbg = *ctx.cell_bg.borrow();
                    emit_line(ctx, &m, li, 0.0, y, story, &path, cbg, &mut fr.items, &mut fr.lines);
                    let inline: Vec<_> = ctx.inline_objects.borrow_mut().drain(..).collect();
                    if findable {
                        fr.objects.extend(inline.into_iter().map(|o| (story.clone(), o, false)));
                    }
                    y += m.lines[li].height + m.lines[li].y_skip;
                    fr.breaks.push(y);
                }
                decorate(&m.pp, 0.0, width, y_start, y, true, true, &mut fr.items, insert_at);
                y += bb;
                for (f, x, fy, page_rel) in placed {
                    let a = f.anchor.as_ref().unwrap();
                    // Objects in headers, footers and table cells can be found again (selected,
                    // double-clicked to edit WordArt).
                    if let (true, Some(off)) = (findable && matches!(story, Story::Body | Story::HeaderFooter(_)), f.src_off) {
                        fr.objects.push((story.clone(), super::PageObject { x, y: fy, w: f.w, h: f.h, path: path.to_vec(), off, inline: false, rot: f.rot }, page_rel));
                    }
                    let mut v = Vec::new();
                    emit_obj(ctx, f, x, fy, &mut v);
                    for it in v {
                        fr.floats.push((it, page_rel));
                    }
                    // A cell grows to hold objects that text wraps around; ones in
                    // front of or behind the text don't take up room.
                    if in_cell && !page_rel && a.wrap != "wrapNone" {
                        y = y.max(fy + f.h + a.dist[1]);
                    }
                }
                pending_after = m.pp.space_after;
                prev = Some((m.pp.style_id.clone(), m.pp.contextual));
            }
            Block::Table(t) => {
                y += pending_after;
                pending_after = 0.0;
                let mut tf = super::table::layout_table_frag(ctx, t, width, story, &path, counters, pn);
                tf.translate(0.0, y);
                y += tf.height;
                fr.items.extend(tf.items);
                fr.lines.extend(tf.lines);
                fr.breaks.extend(tf.breaks);
                fr.floats.extend(tf.floats);
                fr.objects.extend(tf.objects);
                prev = None;
            }
            _ => {}
        }
    }
    fr.height = y + pending_after;
    fr
}

/// Position of a float inside a non-paginated region `width` wide whose anchor
/// paragraph starts at `para_top` (alignment is relative to the region, which is
/// what Word does for objects laid out in a table cell).
fn region_float_pos(f: &DrawingObj, width: f32, para_top: f32) -> (f32, f32) {
    let a = f.anchor.as_ref().unwrap();
    let x = match a.h_align.as_deref() {
        Some("center") => (width - f.w) / 2.0,
        Some("right") | Some("outside") => width - f.w,
        Some(_) => 0.0,
        None => a.h_off,
    };
    let y = match a.v_rel.as_str() {
        "paragraph" | "line" => para_top + a.v_off,
        _ => a.v_off,
    };
    (x, y)
}

/// Page-relative position for floats inside headers/footers.
fn float_page_pos(ctx: &Ctx, f: &DrawingObj) -> (f32, f32) {
    let s = ctx.cur_sect.borrow();
    let a = f.anchor.as_ref().unwrap();
    let (fx, fw) = match a.h_rel.as_str() {
        "page" => (0.0, s.page_w),
        "leftMargin" | "insideMargin" => (0.0, s.margin_left),
        "rightMargin" | "outsideMargin" => (s.page_w - s.margin_right, s.margin_right),
        _ => (s.margin_left, s.page_w - s.margin_left - s.margin_right),
    };
    let x = match a.h_align.as_deref() {
        Some("center") => fx + (fw - f.w) / 2.0,
        Some("right") | Some("outside") => fx + fw - f.w,
        Some(_) => fx,
        None => fx + a.h_off,
    };
    let (fy, fh) = match a.v_rel.as_str() {
        "page" => (0.0, s.page_h),
        "topMargin" => (0.0, s.margin_top),
        "bottomMargin" => (s.page_h - s.margin_bottom, s.margin_bottom),
        _ => (s.margin_top, s.page_h - s.margin_top - s.margin_bottom),
    };
    let y = match a.v_align.as_deref() {
        Some("center") => fy + (fh - f.h) / 2.0,
        Some("bottom") | Some("outside") => fy + fh - f.h,
        Some(_) => fy,
        None => fy + a.v_off,
    };
    (x, y)
}

pub fn footnote_frag(ctx: &Ctx, id: &str, width: f32) -> Option<Frag> {
    let blocks = ctx.footnotes.get(id)?;
    *ctx.current_footnote.borrow_mut() = Some(id.to_string());
    let mut counters = ListCounters::default();
    let fr = layout_blocks(ctx, blocks, width, &Story::Footnote(id.to_string()), &[], None, &mut counters, None);
    *ctx.current_footnote.borrow_mut() = None;
    Some(fr)
}

// ---------------------------------------------------------------------------
// Paginated placement in the body flow

fn grid_pitch(flow: &Flow) -> Option<f32> {
    if matches!(flow.sect.grid_type.as_str(), "lines" | "linesAndChars" | "snapToChars") {
        Some(flow.sect.grid_pitch)
    } else {
        None
    }
}

/// Estimate the height of the first lines of a paragraph (for keep-with-next chains).
fn first_lines_height(flow: &Flow, p: &Paragraph, count: usize) -> (f32, bool, f32, f32, f32) {
    let mut counters = flow.counters.clone();
    let m = measure(flow.ctx, p, &Story::Body, flow.col_w(), None, &mut counters, None, grid_pitch(flow), |_, _, _| LineLimits { left: 0.0, right: 0.0, push: 0.0 });
    let n = if m.pp.widow_control && m.lines.len() > count { count.max(2).min(m.lines.len()) } else { count.min(m.lines.len()) };
    let h: f32 = m.lines[..n].iter().map(|l| l.height).sum();
    let full: f32 = m.height();
    (h, m.pp.keep_next, m.pp.space_before, full, m.pp.space_after)
}

/// A measured drop-cap paragraph (`w:framePr/@w:dropCap`), placed beside the first
/// lines of the paragraph that follows it.
pub struct DropCap {
    m: Measured,
    path: Vec<usize>,
    margin: bool,
    lines: usize,
    h_space: f32,
    width: f32,
}

pub fn place_paragraph(flow: &mut Flow, p: &Paragraph, path: Vec<usize>, siblings: &[Block], idx: usize) {
    let ctx = flow.ctx;
    let pp0 = ctx.res.para(p.ppr.as_ref(), None);
    // A drop cap takes no room in the flow: it is drawn next to the following paragraph.
    if let Some((margin, lines, h_space)) = pp0.drop_cap
        && matches!(siblings.get(idx + 1), Some(Block::Paragraph(_)))
    {
        // "Page break before" on the cap starts the capped paragraph on a new page (as in Word).
        if pp0.page_break_before && !flow.at_top {
            flow.page_break();
        }
        let mut counters = flow.counters.clone();
        let m = measure(ctx, p, &Story::Body, flow.col_w(), None, &mut counters, None, None, |_, _, _| LineLimits { left: 0.0, right: 0.0, push: 0.0 });
        let width = m.lines.first().map(|l| {
            (l.start..l.end).filter(|&k| matches!(m.atoms[k].kind, AK::Char(_) | AK::Obj(_))).map(|k| l.xs[k - l.start] + l.widths[k - l.start]).fold(0.0, f32::max)
        });
        if let Some(width) = width.filter(|w| *w > 0.0) {
            flow.pending_drop = Some(DropCap { m, path, margin, lines: lines as usize, h_space, width });
            return;
        }
    }
    let drop = flow.pending_drop.take();
    if pp0.page_break_before && !(flow.at_top && flow.pages.len() <= 1 && flow.page().lines.is_empty()) && !flow.at_top {
        flow.page_break();
    }
    // Keep-with-next chain lookahead.
    if pp0.keep_next && !flow.at_top {
        let mut chain_h = 0.0;
        let mut counters = flow.counters.clone();
        let m = measure(ctx, p, &Story::Body, flow.col_w(), None, &mut counters, None, grid_pitch(flow), |_, _, _| LineLimits { left: 0.0, right: 0.0, push: 0.0 });
        // Spacing between paragraphs follows the max(after, before) rule.
        chain_h += flow.pending_after.max(m.pp.space_before) + m.height();
        let mut prev_after = m.pp.space_after;
        let mut j = idx + 1;
        let mut ok_chain = true;
        let mut guard = 0;
        while j < siblings.len() && guard < 20 {
            guard += 1;
            match &siblings[j] {
                Block::Paragraph(np) => {
                    let (h1, kn, before, full, after) = first_lines_height(flow, np, 1);
                    if kn {
                        chain_h += prev_after.max(before) + full;
                        prev_after = after;
                        j += 1;
                        continue;
                    }
                    chain_h += prev_after.max(before) + h1;
                    break;
                }
                Block::Table(t) => {
                    chain_h += prev_after + super::table::leading_height(flow, t);
                    break;
                }
                _ => {
                    ok_chain = false;
                    break;
                }
            }
        }
        let page_h = flow.body_bottom - flow.col_top;
        if ok_chain && chain_h > flow.avail() + 0.01 && chain_h <= page_h {
            flow.next_column(true);
        }
    }

    let story = Story::Body;
    let same = flow.prev_style.as_ref().is_some_and(|(s, _)| *s == pp0.style_id);
    let prev_ctx = flow.prev_style.as_ref().is_some_and(|(_, c)| *c);
    let mut before = if pp0.contextual && same { 0.0 } else { pp0.space_before };
    let after_prev = if prev_ctx && same { 0.0 } else { flow.pending_after };
    if flow.at_top && flow.natural_break {
        before = 0.0;
    }
    if flow.at_top && flow.section_carry > 0.0 {
        before = (before - flow.section_carry).max(0.0);
    }
    flow.section_carry = 0.0;
    // Use the larger of the previous space-after and this space-before.
    let mut gap = after_prev.max(before);
    let (bt, bb) = border_extra(&pp0);

    // Measure with floats/exclusions on the current page.
    let mut col_x = flow.col_x();
    let mut col_w = flow.col_w();
    let pn = PageNums { page: flow.page_number, total: 0, sect_total: 0, fmt: flow.sect.pg_num_fmt.clone(), refs: Default::default() };
    *ctx.page_nums.borrow_mut() = Some(pn.clone());
    if let Some(dc) = drop.as_ref().filter(|d| !d.margin) {
        // Text wraps around the cap for its first `lines` lines.
        let mut c = flow.counters.clone();
        let m0 = measure(ctx, p, &story, col_w, None, &mut c, Some(&pn), grid_pitch(flow), |_, _, _| LineLimits { left: 0.0, right: 0.0, push: 0.0 });
        let h: f32 = m0.lines.iter().take(dc.lines).map(|l| l.height + l.y_skip).sum();
        let y0 = flow.y + gap + bt;
        flow.exclusions.push(Exclusion { x0: col_x, y0, x1: col_x + dc.width + dc.h_space, y1: y0 + h - 0.5, full: false });
    }
    let mut counters_snapshot = flow.counters.clone();
    let gp = grid_pitch(flow);
    let mut m = {
        let excl = flow.exclusions.clone();
        let y0 = flow.y + gap + bt;
        measure(ctx, p, &story, col_w, None, &mut flow.counters, Some(&pn), gp, |yr, h, min_w| limits_for(&excl, col_x, col_w, y0 + yr, h, min_w))
    };
    // A paragraph whose first lines won't fit here goes to the next page, and its floats go with
    // it: place them only once the paragraph's page is known (as Word does).
    if !m.floats.is_empty() && !flow.at_top && !m.lines.is_empty() {
        let first = if m.pp.widow_control && m.lines.len() > 1 { 2 } else { 1 };
        let need: f32 = gap + bt + m.lines.iter().take(first).map(|l| l.height + l.y_skip).sum::<f32>();
        if need > flow.avail() + 0.01 {
            flow.next_column(true);
            gap = 0.0;
            flow.counters = counters_snapshot.clone();
            let excl = flow.exclusions.clone();
            (col_x, col_w) = (flow.col_x(), flow.col_w());
            let y0 = flow.y + bt;
            m = measure(ctx, p, &story, col_w, None, &mut flow.counters, Some(&pn), gp, |yr, h, min_w| limits_for(&excl, col_x, col_w, y0 + yr, h, min_w));
        }
    }
    // Position floats anchored here, then re-measure if they introduce exclusions.
    if !m.floats.is_empty() {
        let para_top = flow.y + gap;
        let mut added = false;
        let floats = m.floats.clone();
        for f in &floats {
            if place_float(flow, f, para_top, m.pp.ind_left, &path) {
                added = true;
            }
        }
        if added {
            flow.counters = counters_snapshot.clone();
            let excl = flow.exclusions.clone();
            let y0 = flow.y + gap + bt;
            m = measure(ctx, p, &story, col_w, None, &mut flow.counters, Some(&pn), gp, |yr, h, min_w| limits_for(&excl, col_x, col_w, y0 + yr, h, min_w));
        }
    }
    counters_snapshot = flow.counters.clone();
    let _ = counters_snapshot;

    let n = m.lines.len();
    // keepLines: move whole paragraph if it doesn't fit but would on a fresh page.
    let total_h = m.height();
    if m.pp.keep_lines && !flow.at_top && gap + bt + total_h > flow.avail() + 0.01 && total_h <= flow.body_bottom - flow.col_top {
        flow.next_column(true);
        gap = 0.0;
    }

    // Outline entry.
    if let Some(lvl) = m.pp.outline_lvl {
        if lvl < 9 {
            let text = p.plain_text();
            if !text.trim().is_empty() {
                let pi = flow.pages.len() - 1;
                flow.outline.push((text.trim().to_string(), lvl, pi, flow.y, path.clone()));
            }
        }
    }

    let mut li = 0usize;
    let mut first_frag = true;
    // Border grouping: identical borders on consecutive paragraphs merge.
    let key = BorderKey {
        left: m.pp.border_left.clone(),
        right: m.pp.border_right.clone(),
        top: m.pp.border_top.clone(),
        bottom: m.pp.border_bottom.clone(),
        ind: (m.pp.ind_left as i32, m.pp.ind_right as i32),
    };
    let grouped_with_prev = flow.last_border_group.as_ref() == Some(&key) && (visible(&key.top).is_some() || visible(&key.left).is_some());
    // The next paragraph joins this box (same borders and indents): no bottom border between them, as in Word.
    let grouped_with_next = (visible(&key.bottom).is_some() || visible(&key.left).is_some())
        && match siblings.get(idx + 1) {
            Some(Block::Paragraph(np)) => {
                let npp = ctx.res.para(np.ppr.as_ref(), None);
                npp.drop_cap.is_none()
                    && BorderKey { left: npp.border_left.clone(), right: npp.border_right.clone(), top: npp.border_top.clone(), bottom: npp.border_bottom.clone(), ind: (npp.ind_left as i32, npp.ind_right as i32) } == key
            }
            _ => false,
        };
    while li < n {
        // The rest of a split paragraph goes to the next column or page: its x is that column's
        // (the lines keep the width they were measured at).
        col_x = flow.col_x();
        let gap_here = if first_frag { gap } else { 0.0 };
        let top_extra = if first_frag && !grouped_with_prev { bt } else { 0.0 };
        let avail = flow.avail() - gap_here - top_extra;
        // How many lines fit?
        let mut k = 0usize;
        let mut acc = 0.0;
        let mut fn_extra = 0.0;
        while li + k < n {
            let l = &m.lines[li + k];
            let mut extra = 0.0;
            for id in &m.footnotes[li + k] {
                if !flow.page_footnotes.contains(id) {
                    if let Some(fr) = footnote_frag(ctx, id, flow.sect.page_w - flow.sect.margin_left - flow.sect.margin_right) {
                        extra += fr.height + if flow.page_footnotes.is_empty() && fn_extra == 0.0 { 12.0 } else { 0.0 };
                    }
                }
            }
            let h = l.height + l.y_skip;
            if acc + h + fn_extra + extra > avail + 0.01 {
                break;
            }
            acc += h;
            fn_extra += extra;
            k += 1;
            if l.forced == Some(AKBreak::Page) || l.forced == Some(AKBreak::Column) {
                break;
            }
        }
        let remaining = n - li;
        let page_top = flow.at_top;
        let ends_forced = k > 0 && matches!(m.lines[li + k - 1].forced, Some(AKBreak::Page) | Some(AKBreak::Column));
        if k < remaining && m.pp.widow_control && n >= 2 && !ends_forced {
            // Orphan: don't leave a single first line at the bottom.
            if li == 0 && k == 1 && !page_top {
                k = 0;
            }
            // Widow: don't carry a single last line over.
            else if remaining - k == 1 && k >= 2 && !(m.lines[li + k - 1].forced.is_some()) {
                k -= 1;
            }
        }
        if k == 0 {
            if page_top {
                k = 1; // Must make progress.
            } else {
                flow.next_column(true);
                // Moved to a new page/column: the inter-paragraph gap no longer applies.
                gap = 0.0;
                continue;
            }
        }
        // Place k lines.
        if first_frag {
            flow.y += gap_here;
        }
        flow.y += top_extra;
        let y_start = flow.y;
        let insert_at = flow.page().items.len();
        let mut forced = None;
        for q in 0..k {
            let l = &m.lines[li + q];
            for id in &m.footnotes[li + q] {
                flow.reserve_footnote(id);
            }
            let y = flow.y;
            let page = flow.pages.last_mut().unwrap();
            emit_line(ctx, &m, li + q, col_x, y, &story, &path, None, &mut page.items, &mut page.lines);
            page.objects.append(&mut ctx.inline_objects.borrow_mut());
            flow.y += l.height + l.y_skip;
            forced = l.forced;
        }
        // The cap's baseline sits on the baseline of line `lines` (or the last line placed here).
        if first_frag
            && let Some(dc) = &drop
            && let Some(cl) = dc.m.lines.first()
        {
            let q = dc.lines.min(k).max(1) - 1;
            let above: f32 = m.lines[li..li + q].iter().map(|l| l.height + l.y_skip).sum();
            let base = y_start + above + m.lines[li + q].baseline;
            let x = if dc.margin { col_x - dc.width - dc.h_space.max(2.0) } else { col_x };
            let page = flow.pages.last_mut().unwrap();
            emit_line(ctx, &dc.m, 0, x, base - cl.baseline, &story, &dc.path, None, &mut page.items, &mut page.lines);
        }
        li += k;
        let finished = li >= n;
        let y_end = flow.y;
        let page = flow.pages.last_mut().unwrap();
        decorate(&m.pp, col_x, col_w, y_start, y_end, first_frag && !grouped_with_prev, finished && !grouped_with_next, &mut page.items, insert_at);
        if finished && !grouped_with_next {
            flow.y += bb;
        }
        flow.at_top = false;
        first_frag = false;
        match forced {
            Some(AKBreak::Page) if !finished || li <= n => {
                if !finished {
                    flow.page_break();
                    flow.natural_break = false;
                }
            }
            Some(AKBreak::Column) => {
                if !finished {
                    flow.next_column(false);
                }
            }
            _ => {
                if !finished {
                    flow.next_column(true);
                }
            }
        }
    }
    flow.last_border_group = Some(key);
    flow.pending_after = m.pp.space_after;
    flow.prev_style = Some((m.pp.style_id.clone(), m.pp.contextual));
    flow.at_top = false;
    // A paragraph ending in a page/column break: the next block starts on the new page/column,
    // and (like after a natural break) its space-before is suppressed.
    match m.lines.last().and_then(|l| l.forced) {
        Some(AKBreak::Page) => {
            flow.page_break();
            flow.natural_break = true;
        }
        Some(AKBreak::Column) => flow.next_column(true),
        _ => {}
    }
}

/// What floats leave free for a line at `y`, `h` tall, that must hold at least `min_w`
/// points (an inline object that starts it).
fn limits_for(excl: &[Exclusion], col_x: f32, col_w: f32, y: f32, h: f32, min_w: f32) -> LineLimits {
    let mut l = LineLimits { left: 0.0, right: 0.0, push: 0.0 };
    let (lx0, lx1) = (col_x, col_x + col_w);
    let mut y = y;
    // Push below full-width exclusions.
    for _ in 0..4 {
        let mut moved = false;
        for e in excl {
            let overlaps = y + h > e.y0 && y < e.y1;
            if !overlaps {
                continue;
            }
            let free_left = e.x0 - lx0;
            let free_right = lx1 - e.x1;
            let room = free_left.max(free_right);
            if e.full || (free_left < 36.0 && free_right < 36.0) || (min_w > 0.0 && room < min_w.min(col_w)) {
                l.push += e.y1 - y;
                y = e.y1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    for e in excl {
        if e.full || !(y + h > e.y0 && y < e.y1) {
            continue;
        }
        let free_left = e.x0 - lx0;
        let free_right = lx1 - e.x1;
        if free_right >= free_left {
            l.left = l.left.max(e.x1 - lx0);
        } else {
            l.right = l.right.max(lx1 - e.x0);
        }
    }
    l
}

/// Position an anchored object on the current page. Returns true if it adds a text exclusion.
fn place_float(flow: &mut Flow, f: &Rc<DrawingObj>, para_top: f32, ind_left: f32, path: &[usize]) -> bool {
    let Some(a) = &f.anchor else { return false };
    let s = &flow.sect;
    let col_x = flow.col_x();
    let col_w = flow.col_w();
    let (fx, fw) = match a.h_rel.as_str() {
        "page" => (0.0, s.page_w),
        "margin" => (s.margin_left, s.page_w - s.margin_left - s.margin_right),
        "leftMargin" | "insideMargin" => (0.0, s.margin_left),
        "rightMargin" | "outsideMargin" => (s.page_w - s.margin_right, s.margin_right),
        "character" => (col_x + ind_left, col_w - ind_left),
        _ => (col_x, col_w),
    };
    let x = match a.h_align.as_deref() {
        Some("center") => fx + (fw - f.w) / 2.0,
        Some("right") | Some("outside") => fx + fw - f.w,
        Some(_) => fx,
        None => fx + a.h_off,
    };
    let (fy, fh) = match a.v_rel.as_str() {
        "page" => (0.0, s.page_h),
        "margin" => (s.margin_top, s.page_h - s.margin_top - s.margin_bottom),
        "topMargin" => (0.0, s.margin_top),
        "bottomMargin" => (s.page_h - s.margin_bottom, s.margin_bottom),
        _ => (para_top, 0.0),
    };
    let y = match a.v_align.as_deref() {
        Some("center") => fy + (fh - f.h) / 2.0,
        Some("bottom") => fy + fh - f.h,
        Some(_) => fy,
        None => fy + a.v_off,
    };
    let mut v = Vec::new();
    emit_obj(flow.ctx, f, x, y, &mut v);
    let pi = flow.pages.len() - 1;
    let page = flow.page();
    if let Some(off) = f.src_off {
        page.objects.push(super::PageObject { x, y, w: f.w, h: f.h, path: path.to_vec(), off, inline: false, rot: f.rot });
    }
    // Stacked by relativeHeight once the page is complete.
    flow.ctx.floats.borrow_mut().push((pi, a.z, a.behind, v));
    let ex = match a.wrap.as_str() {
        "wrapSquare" | "wrapTight" | "wrapThrough" => Exclusion { x0: x - a.dist[2], y0: y - a.dist[0], x1: x + f.w + a.dist[3], y1: y + f.h + a.dist[1], full: false },
        "wrapTopAndBottom" => Exclusion { x0: x, y0: y - a.dist[0], x1: x + f.w, y1: y + f.h + a.dist[1], full: true },
        _ => return false,
    };
    // Text of earlier paragraphs on this page in the way (a float anchored further down, placed
    // relative to the page or margin): the page is laid out again with the area known.
    let in_the_way = flow.page().lines.iter().any(|l| {
        l.story == super::Story::Body && l.path != path && l.top < ex.y1 - 0.5 && l.bottom > ex.y0 + 0.5 && (ex.full || (l.left < ex.x1 && l.right > ex.x0))
    });
    if in_the_way {
        let known = flow.pre_exclusions.entry(pi).or_default();
        if !known.contains(&ex) {
            known.push(ex.clone());
            flow.retry = Some(flow.retry.map_or(pi, |r| r.min(pi)));
        }
    }
    flow.exclusions.push(ex);
    true
}
