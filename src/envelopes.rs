//! Mailings ▸ Create: envelopes (a landscape section with the return and delivery
//! addresses) and label sheets (a fixed table matching a label product's layout).

use crate::document::Document;
use crate::inserts::frag;
use crate::model::{self, Block};
use crate::props::{PPR_ORDER, SECTPR_ORDER};
use crate::references::field_xml;
use crate::xml::Element;

fn tw(pt: f32) -> i32 {
    (pt * 20.0).round() as i32
}

fn mm(v: f32) -> f32 {
    v / 25.4 * 72.0
}

fn inch(v: f32) -> f32 {
    v * 72.0
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ---------------------------------------------------------------------------
// Envelopes

/// Envelope sizes: name, width, height (points, landscape).
pub fn envelope_sizes() -> Vec<(&'static str, f32, f32)> {
    vec![
        ("Size 10 (4 1/8 x 9 1/2 in)", inch(9.5), inch(4.125)),
        ("DL (110 x 220 mm)", mm(220.0), mm(110.0)),
        ("C5 (162 x 229 mm)", mm(229.0), mm(162.0)),
        ("C6 (114 x 162 mm)", mm(162.0), mm(114.0)),
        ("C4 (229 x 324 mm)", mm(324.0), mm(229.0)),
        ("B5 (176 x 250 mm)", mm(250.0), mm(176.0)),
        ("Monarch (3 7/8 x 7 1/2 in)", inch(7.5), inch(3.875)),
        ("Size 6 3/4 (3 5/8 x 6 1/2 in)", inch(6.5), inch(3.625)),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    pub delivery: String,
    pub ret: String,
    pub omit_return: bool,
    /// Index into [`envelope_sizes`].
    pub size: usize,
    pub font: String,
    pub delivery_pt: f32,
    pub return_pt: f32,
}

impl Default for Envelope {
    fn default() -> Self {
        Envelope { delivery: String::new(), ret: String::new(), omit_return: false, size: 1, font: String::new(), delivery_pt: 12.0, return_pt: 10.0 }
    }
}

const ENVELOPE_MARK: &str = "_Envelope";

fn rpr_xml(font: &str, pt: f32) -> String {
    let f = if font.is_empty() { String::new() } else { format!(r#"<w:rFonts w:ascii="{0}" w:hAnsi="{0}" w:cs="{0}"/>"#, esc(font)) };
    format!("{f}<w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", (pt * 2.0).round() as i32)
}

/// Paragraphs of an address (one per line), with paragraph properties `ppr`.
fn address_paras(text: &str, ppr: &str, rpr: &str, first_ppr: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let lines = if lines.is_empty() { vec![""] } else { lines };
    for (i, line) in lines.iter().enumerate() {
        let p = if i == 0 { first_ppr } else { ppr };
        let run = if line.is_empty() { String::new() } else { format!(r#"<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, esc(line)) };
        out.push(model::parse_block(&frag(&format!("<w:p><w:pPr>{p}<w:rPr>{rpr}</w:rPr></w:pPr>{run}</w:p>"))));
    }
    out
}

/// The envelope's section properties (landscape, small margins, no header/footer room).
fn envelope_sectpr(w: f32, h: f32) -> Element {
    frag(&format!(
        r#"<w:sectPr><w:pgSz w:w="{}" w:h="{}" w:orient="landscape"/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="0" w:footer="0" w:gutter="0"/><w:cols w:space="720"/><w:docGrid w:linePitch="360"/></w:sectPr>"#,
        tw(w),
        tw(h),
        tw(26.0),
        tw(26.0),
        tw(26.0),
        tw(26.0)
    ))
}

/// The envelope's paragraphs: return address top left, delivery address from about the
/// middle of the envelope (indented and spaced, so every program places it alike).
pub fn envelope_blocks(env: &Envelope) -> (Vec<Block>, Element) {
    let (_, w, h) = envelope_sizes().get(env.size).cloned().unwrap_or(envelope_sizes()[1]);
    let mut blocks = Vec::new();
    let line = |pt: f32| pt * 1.17;
    let plain = r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#;
    let ret_lines = if env.omit_return { 0 } else { env.ret.lines().count().max(1) };
    if !env.omit_return {
        let rpr = rpr_xml(&env.font, env.return_pt);
        let mut ret = address_paras(&env.ret, plain, &rpr, plain);
        // A hidden mark so "Add to Document" can later replace this envelope.
        if let Some(Block::Paragraph(p)) = ret.first_mut() {
            let x = format!(r#"<w:p><w:bookmarkStart w:id="999901" w:name="{ENVELOPE_MARK}"/><w:bookmarkEnd w:id="999901"/></w:p>"#);
            if let Block::Paragraph(bp) = model::parse_block(&frag(&x)) {
                let mut inl = bp.inlines;
                inl.append(&mut p.inlines);
                p.inlines = inl;
            }
        }
        blocks.extend(ret);
    }
    let used = 26.0 + ret_lines as f32 * line(env.return_pt);
    let before = (h * 0.47 - used).max(12.0);
    let left = (w * 0.42 - 26.0).max(0.0);
    let ppr = format!(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="{}"/>"#, tw(left));
    let first = format!(r#"<w:spacing w:before="{}" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="{}"/>"#, tw(before), tw(left));
    let rpr = rpr_xml(&env.font, env.delivery_pt);
    let mut del = address_paras(&env.delivery, &ppr, &rpr, &first);
    if env.omit_return
        && let Some(Block::Paragraph(p)) = del.first_mut()
        && let Block::Paragraph(bp) = model::parse_block(&frag(&format!(r#"<w:p><w:bookmarkStart w:id="999901" w:name="{ENVELOPE_MARK}"/><w:bookmarkEnd w:id="999901"/></w:p>"#)))
    {
        let mut inl = bp.inlines;
        inl.append(&mut p.inlines);
        p.inlines = inl;
    }
    blocks.extend(del);
    (blocks, envelope_sectpr(w, h))
}

/// An envelope on its own (Print, or a merge main document).
pub fn envelope_document(env: &Envelope) -> Document {
    let mut doc = Document::new_blank();
    let (blocks, sect) = envelope_blocks(env);
    doc.body = blocks;
    doc.final_sectpr = sect;
    doc
}

impl Document {
    /// Envelopes ▸ Add to Document: the envelope becomes the first page, in its own section
    /// (an envelope added before is replaced).
    pub fn add_envelope(&mut self, env: &Envelope) {
        // An earlier envelope: its blocks up to the paragraph carrying its section break.
        let has_mark = |b: &Block| matches!(b, Block::Paragraph(p) if p.inlines.iter().any(|i| matches!(i, model::Inline::Other(e) if e.name == "w:bookmarkStart" && e.attr("w:name") == Some(ENVELOPE_MARK))));
        if self.body.first().is_some_and(has_mark)
            && let Some(end) = self.body.iter().position(|b| matches!(b, Block::Paragraph(p) if p.ppr.as_ref().and_then(|x| x.child("w:sectPr")).is_some()))
        {
            self.body.drain(..=end);
        }
        let (mut blocks, mut sect) = envelope_blocks(env);
        sect.set_child(Element::new("w:type").with_attr("w:val", "nextPage"), SECTPR_ORDER);
        if let Some(Block::Paragraph(p)) = blocks.last_mut() {
            p.ppr_mut().set_child(sect, PPR_ORDER);
        }
        // The section after the envelope starts on a new page.
        let n = blocks.len();
        self.body.splice(0..0, blocks);
        let _ = n;
    }
}

// ---------------------------------------------------------------------------
// Labels

#[derive(Clone, Debug, PartialEq)]
pub struct LabelSpec {
    pub name: &'static str,
    /// Page (points).
    pub page_w: f32,
    pub page_h: f32,
    pub top: f32,
    pub left: f32,
    /// Label size and the distance from one label to the next (points).
    pub w: f32,
    pub h: f32,
    pub pitch_x: f32,
    pub pitch_y: f32,
    pub cols: usize,
    pub rows: usize,
}

/// Common label products (A4 Avery L-series, US Letter Avery 51xx).
pub fn label_products() -> Vec<LabelSpec> {
    let a4 = (mm(210.0), mm(297.0));
    let letter = (inch(8.5), inch(11.0));
    let m = |name, page: (f32, f32), top, left, w, h, px, py, cols, rows, metric: bool| {
        let f = if metric { mm } else { inch };
        LabelSpec { name, page_w: page.0, page_h: page.1, top: f(top), left: f(left), w: f(w), h: f(h), pitch_x: f(px), pitch_y: f(py), cols, rows }
    };
    vec![
        m("Avery L7160 Address (21 per sheet, 63.5 x 38.1 mm)", a4, 15.15, 7.2, 63.5, 38.1, 66.04, 38.1, 3, 7, true),
        m("Avery L7159 Address (24 per sheet, 63.5 x 33.9 mm)", a4, 12.9, 6.4, 63.5, 33.9, 66.04, 33.9, 3, 8, true),
        m("Avery L7163 Parcel (14 per sheet, 99.1 x 38.1 mm)", a4, 15.15, 4.65, 99.1, 38.1, 101.6, 38.1, 2, 7, true),
        m("Avery L7165 Parcel (8 per sheet, 99.1 x 67.7 mm)", a4, 13.1, 4.65, 99.1, 67.7, 101.6, 67.7, 2, 4, true),
        m("Avery L7173 Shipping (10 per sheet, 99.1 x 57 mm)", a4, 6.0, 4.65, 99.1, 57.0, 101.6, 57.0, 2, 5, true),
        m("Avery L7651 Mini (65 per sheet, 38.1 x 21.2 mm)", a4, 10.7, 4.75, 38.1, 21.2, 40.6, 21.2, 5, 13, true),
        m("Avery 5160 Address (30 per sheet, 2 5/8 x 1 in)", letter, 0.5, 0.1875, 2.625, 1.0, 2.75, 1.0, 3, 10, false),
        m("Avery 5162 Address (14 per sheet, 4 x 1 1/3 in)", letter, 0.83, 0.15625, 4.0, 1.33, 4.1875, 1.33, 2, 7, false),
        m("Avery 5163 Shipping (10 per sheet, 4 x 2 in)", letter, 0.5, 0.15625, 4.0, 2.0, 4.1875, 2.0, 2, 5, false),
        m("Avery 5164 Shipping (6 per sheet, 4 x 3 1/3 in)", letter, 0.5, 0.15625, 4.0, 3.33, 4.1875, 3.33, 2, 3, false),
        m("Avery 5167 Return Address (80 per sheet, 1 3/4 x 1/2 in)", letter, 0.5, 0.28125, 1.75, 0.5, 2.0625, 0.5, 4, 20, false),
    ]
}

/// What goes in each label.
#[derive(Clone, Debug, PartialEq)]
pub enum LabelFill {
    /// The same text on every label.
    Full(String),
    /// One label (row, column) with text, the rest empty.
    Single(String, usize, usize),
    /// Mail merge: the first label empty, the others start with «Next Record».
    Merge,
}

/// A sheet of labels as a fixed-size table on a page with the product's margins.
pub fn labels_document(spec: &LabelSpec, fill: &LabelFill) -> Document {
    let mut doc = Document::new_blank();
    let gap = (spec.pitch_x - spec.w).max(0.0);
    let mut grid = String::new();
    for c in 0..spec.cols {
        grid.push_str(&format!(r#"<w:gridCol w:w="{}"/>"#, tw(spec.w)));
        if gap > 0.5 && c + 1 < spec.cols {
            grid.push_str(&format!(r#"<w:gridCol w:w="{}"/>"#, tw(gap)));
        }
    }
    let total_w = spec.w * spec.cols as f32 + if gap > 0.5 { gap * (spec.cols - 1) as f32 } else { 0.0 };
    let pad = (spec.w * 0.06).clamp(2.0, 7.0);
    let cell_ppr = format!(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="{0}" w:right="{0}"/>"#, tw(pad));
    let para = |text: &str, next: bool| -> String {
        let mut runs = String::new();
        if next {
            runs.push_str(&field_xml("NEXT", "", ""));
        }
        let mut out = String::new();
        let lines: Vec<&str> = text.lines().collect();
        if lines.is_empty() {
            return format!("<w:p><w:pPr>{cell_ppr}</w:pPr>{runs}</w:p>");
        }
        for (i, l) in lines.iter().enumerate() {
            let r = if i == 0 { runs.clone() } else { String::new() };
            out.push_str(&format!(r#"<w:p><w:pPr>{cell_ppr}</w:pPr>{r}<w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(l)));
        }
        out
    };
    let mut rows = String::new();
    for r in 0..spec.rows {
        let mut cells = String::new();
        for c in 0..spec.cols {
            let content = match fill {
                LabelFill::Full(t) => para(t, false),
                LabelFill::Single(t, sr, sc) if *sr == r && *sc == c => para(t, false),
                LabelFill::Single(..) => para("", false),
                LabelFill::Merge => para("", r + c > 0),
            };
            cells.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/><w:vAlign w:val="center"/></w:tcPr>{content}</w:tc>"#, tw(spec.w)));
            if gap > 0.5 && c + 1 < spec.cols {
                cells.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr><w:p><w:pPr>{cell_ppr}</w:pPr></w:p></w:tc>"#, tw(gap)));
            }
        }
        rows.push_str(&format!(r#"<w:tr><w:trPr><w:cantSplit/><w:trHeight w:val="{}" w:hRule="exact"/></w:trPr>{cells}</w:tr>"#, tw(spec.pitch_y)));
    }
    let tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="{}" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar><w:tblLook w:val="0000" w:firstRow="0" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="0"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{rows}</w:tbl>"#,
        tw(total_w)
    );
    // A tiny paragraph after the table (Word needs one); it may spill onto a blank page,
    // so it's 1 pt high.
    let end = r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/><w:rPr><w:sz w:val="2"/></w:rPr></w:pPr></w:p>"#;
    doc.body = vec![model::parse_block(&frag(&tbl)), model::parse_block(&frag(end))];
    let right = (spec.page_w - spec.left - total_w).max(0.0);
    let bottom = (spec.page_h - spec.top - spec.pitch_y * spec.rows as f32).max(0.0);
    doc.final_sectpr = frag(&format!(
        r#"<w:sectPr><w:pgSz w:w="{}" w:h="{}"/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="0" w:footer="0" w:gutter="0"/><w:cols w:space="720"/><w:docGrid w:linePitch="360"/></w:sectPr>"#,
        tw(spec.page_w),
        tw(spec.page_h),
        tw(spec.top),
        tw(right.min(36.0)),
        tw(bottom.min(36.0)),
        tw(spec.left)
    ));
    doc
}

impl Document {
    /// Mailings ▸ Update Labels: copy the first label's contents to every other label of
    /// the first table, each after a «Next Record» field. Returns false without a label table.
    pub fn update_labels(&mut self) -> bool {
        let Some(t) = self.body.iter_mut().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }) else { return false };
        let width = |c: &model::Cell| c.tcpr.as_ref().and_then(|p| p.child("w:tcW")).and_then(|w| w.attr("w:w")).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
        let Some(first) = t.rows().flat_map(|r| r.cells()).next().cloned() else { return false };
        let w0 = width(&first);
        let next = model::parse_block(&frag(&format!("<w:p>{}</w:p>", field_xml("NEXT", "", ""))));
        let Block::Paragraph(next) = next else { return false };
        let mut k = 0;
        for c in t.rows_mut().flat_map(|r| r.cells_mut()) {
            k += 1;
            if k == 1 || (width(c) - w0).abs() > 20 {
                continue;
            }
            let mut blocks = first.blocks.clone();
            if let Some(Block::Paragraph(p)) = blocks.first_mut() {
                let mut inl = next.inlines.clone();
                inl.append(&mut p.inlines);
                p.inlines = inl;
            }
            c.blocks = blocks;
        }
        k > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_sheet_fits_the_page() {
        for spec in label_products() {
            assert!(spec.left + spec.pitch_x * (spec.cols - 1) as f32 + spec.w <= spec.page_w + 1.0, "{}", spec.name);
            assert!(spec.top + spec.pitch_y * spec.rows as f32 <= spec.page_h + 1.0, "{}", spec.name);
            let doc = labels_document(&spec, &LabelFill::Full("A\nB".into()));
            let Block::Table(t) = &doc.body[0] else { panic!() };
            assert_eq!(t.rows().count(), spec.rows);
        }
    }

    #[test]
    fn merge_labels_and_update() {
        let spec = &label_products()[0];
        let mut doc = labels_document(spec, &LabelFill::Merge);
        let fields = |d: &Document| {
            let Block::Table(t) = &d.body[0] else { panic!() };
            t.rows().flat_map(|r| r.cells()).map(|c| c.blocks.iter().map(|b| if let Block::Paragraph(p) = b { crate::references::para_fields(&p).join("|") } else { String::new() }).collect::<String>()).collect::<Vec<_>>()
        };
        let f = fields(&doc);
        assert_eq!(f[0], "");
        assert_eq!(f[2], "NEXT");
        // Put a merge field in the first label and copy it around.
        let x = format!("<w:p>{}</w:p>", field_xml("MERGEFIELD City", "«City»", ""));
        if let Block::Table(t) = &mut doc.body[0] {
            t.rows_mut().flat_map(|r| r.cells_mut()).next().unwrap().blocks = vec![model::parse_block(&frag(&x))];
        }
        assert!(doc.update_labels());
        let f = fields(&doc);
        assert_eq!(f[0], "MERGEFIELD City");
        assert_eq!(f[2], "NEXT|MERGEFIELD City");
        assert_eq!(f[1], "", "gap column stays empty");
    }

    #[test]
    fn envelope_replaces_itself() {
        let mut doc = Document::new_blank();
        let before = doc.body.len();
        let env = Envelope { delivery: "Anna\nAthens".into(), ret: "Me\nHere".into(), ..Default::default() };
        doc.add_envelope(&env);
        let n = doc.body.len();
        assert_eq!(n, before + 4);
        doc.add_envelope(&Envelope { delivery: "Bob".into(), ..env });
        assert_eq!(doc.body.len(), before + 3);
        assert_eq!(doc.sections().len(), 2);
    }
}
