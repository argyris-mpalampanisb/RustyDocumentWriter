//! Insert-tab objects and helpers: text boxes, SmartArt graphics, charts, equations,
//! icons, signature lines, text from another file, fields, document properties,
//! Quick Parts, header/footer designs and sorting.

use crate::charts::Chart;
use crate::document::Document;
use crate::edit::{self, Pos};
use crate::fonts::FontDb;
use crate::layout::Story;
use crate::model::{self, Block, Inline, Paragraph, RunItem};
use crate::xml::{self, Element, Node};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;

fn emu(pt: f32) -> i64 {
    (pt * 12700.0).round() as i64
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    xml::escape_attr(s, &mut o);
    o
}

/// Parse a fragment written with the prefixes above, without namespace declarations.
pub(crate) fn frag(x: &str) -> Element {
    let mut e = xml::parse_str(&format!("<x {NS}>{x}</x>")).unwrap_or_else(|e| panic!("{e:?}\n{x}")).root.elements().next().cloned().unwrap();
    strip(&mut e);
    e
}

fn strip(e: &mut Element) {
    e.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
    for c in e.elements_mut() {
        strip(c);
    }
}

impl Document {
    /// Make sure the document root declares the drawing/math namespaces new objects use.
    pub fn ensure_namespaces(&mut self) {
        for (k, v) in [
            ("xmlns:wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"),
            ("xmlns:a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
            ("xmlns:pic", "http://schemas.openxmlformats.org/drawingml/2006/picture"),
            ("xmlns:wps", "http://schemas.microsoft.com/office/word/2010/wordprocessingShape"),
            ("xmlns:wpg", "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"),
            ("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"),
            ("xmlns:m", "http://schemas.openxmlformats.org/officeDocument/2006/math"),
            ("xmlns:c", "http://schemas.openxmlformats.org/drawingml/2006/chart"),
            ("xmlns:v", "urn:schemas-microsoft-com:vml"),
            ("xmlns:o", "urn:schemas-microsoft-com:office:office"),
            ("xmlns:w10", "urn:schemas-microsoft-com:office:word"),
        ] {
            if self.shell.attr(k).is_none() {
                self.shell.set_attr(k, v);
            }
        }
    }

    fn insert_drawing(&mut self, pos: &Pos, d: Element) -> Pos {
        self.ensure_namespaces();
        edit::insert_item(self, pos, RunItem::Drawing(d), None)
    }
}

// ---------------------------------------------------------------------------
// Text boxes

#[allow(clippy::too_many_arguments)]
fn anchor_xml(id: u32, name: &str, descr: &str, w: f32, h: f32, uri: &str, inner: &str, z: u32) -> String {
    format!(
        r#"<w:drawing><wp:anchor distT="45720" distB="45720" distL="114300" distR="114300" simplePos="0" relativeHeight="{z}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="{id}" name="{}"{}/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{inner}</a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
        esc(name),
        if descr.is_empty() { String::new() } else { format!(r#" descr="{}""#, esc(descr)) },
        cx = emu(w),
        cy = emu(h),
    )
}

fn inline_xml(id: u32, name: &str, descr: &str, w: f32, h: f32, uri: &str, inner: &str) -> String {
    format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{id}" name="{}"{}/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{inner}</a:graphicData></a:graphic></wp:inline></w:drawing>"#,
        esc(name),
        if descr.is_empty() { String::new() } else { format!(r#" descr="{}""#, esc(descr)) },
        cx = emu(w),
        cy = emu(h),
    )
}

/// Paragraphs of plain text (one per line) for a text box or shape.
fn text_paras(text: &str, jc: &str, rpr: &str) -> String {
    text.split('\n')
        .map(|l| format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:jc w:val="{jc}"/></w:pPr><w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(l)))
        .collect()
}

/// A `wps:wsp` shape with text (`geom` = preset), in a group or alone.
#[allow(clippy::too_many_arguments)]
fn wsp(id: u32, geom: &str, x: f32, y: f32, w: f32, h: f32, fill: &str, line: &str, text: &str, text_rpr: &str, rot: f32) -> String {
    let rot = if rot != 0.0 { format!(r#" rot="{}""#, (rot * 60000.0).round() as i64) } else { String::new() };
    let body = if text.is_empty() {
        String::new()
    } else {
        format!("<wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx>", text_paras(text, "center", text_rpr))
    };
    format!(
        r#"<wps:wsp><wps:cNvPr id="{id}" name="Shape {id}"/><wps:cNvSpPr/><wps:spPr><a:xfrm{rot}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{fill}{line}</wps:spPr>{body}<wps:bodyPr rot="0" vert="horz" wrap="square" lIns="45720" tIns="45720" rIns="45720" bIns="45720" anchor="ctr" anchorCtr="0"><a:noAutofit/></wps:bodyPr></wps:wsp>"#,
        emu(x),
        emu(y),
        emu(w),
        emu(h)
    )
}

impl Document {
    /// Insert a floating text box (`w` x `h` points) holding `text`.
    pub fn insert_text_box(&mut self, pos: &Pos, w: f32, h: f32, text: &str) -> Pos {
        let id = self.next_drawing_id();
        let z = crate::objects::all_objects(self).iter().map(|o| o.2.z).max().unwrap_or(251_659_264) + 1024;
        let inner = format!(
            r#"<wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:ln w="9525"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></wps:spPr><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx><wps:bodyPr rot="0" vert="horz" wrap="square" lIns="91440" tIns="45720" rIns="91440" bIns="45720" anchor="t" anchorCtr="0"><a:spAutoFit/></wps:bodyPr></wps:wsp>"#,
            emu(w),
            emu(h),
            text.split('\n').map(|l| format!(r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, esc(l))).collect::<String>()
        );
        let d = frag(&anchor_xml(id, &format!("Text Box {id}"), "", w, h, "http://schemas.microsoft.com/office/word/2010/wordprocessingShape", &inner, z));
        self.insert_drawing(pos, d)
    }

    /// The text of a shape or text box (`None` when the object holds no text box).
    pub fn object_text(&self, path: &[usize], off: usize) -> Option<String> {
        let p = edit::para_in(&self.body, path)?;
        let it = item_at(p, off)?;
        let d = drawing(&it)?;
        let c = d.find_local("txbxContent")?;
        let blocks = model::parse_blocks(c);
        Some(blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect::<Vec<_>>().join("\n"))
    }

    /// Replace a text box's text (one paragraph per line), keeping the first paragraph's
    /// and first run's formatting.
    pub fn set_object_text(&mut self, path: &[usize], off: usize, text: &str) {
        self.edit_object(path, off, |d| {
            fn find(e: &mut Element) -> Option<&mut Element> {
                if e.local() == "txbxContent" {
                    return Some(e);
                }
                e.elements_mut().find_map(find)
            }
            let Some(c) = find(d) else { return };
            let first = c.elements().find(|e| e.name == "w:p").cloned();
            let ppr = first.as_ref().and_then(|p| p.child("w:pPr")).cloned();
            let rpr = first.as_ref().and_then(|p| p.find_local("rPr").filter(|r| r.name == "w:rPr")).cloned();
            c.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "w:p"));
            for line in text.split('\n') {
                let mut p = Element::new("w:p");
                if let Some(pp) = &ppr {
                    p.children.push(Node::Element(pp.clone()));
                }
                let mut r = Element::new("w:r");
                if let Some(rp) = &rpr {
                    r.children.push(Node::Element(rp.clone()));
                }
                r.children.push(Node::Element(Element::new("w:t").with_attr("xml:space", "preserve").with_text(line)));
                p.children.push(Node::Element(r));
                c.children.push(Node::Element(p));
            }
        });
    }
}

// ---------------------------------------------------------------------------
// SmartArt graphics (built from shapes so every reader shows them)

pub const SMARTART_LAYOUTS: &[(&str, &str)] = &[
    ("list", "Basic Block List"),
    ("vlist", "Vertical Box List"),
    ("process", "Basic Process"),
    ("cycle", "Basic Cycle"),
    ("hierarchy", "Hierarchy"),
    ("pyramid", "Basic Pyramid"),
];

/// Marker kept in the graphic's description so it can be edited again.
const SMART_TAG: &str = "SmartArt:";

fn scheme(c: &str, mods: &str) -> String {
    format!(r#"<a:solidFill><a:schemeClr val="{c}">{mods}</a:schemeClr></a:solidFill>"#)
}

/// The shapes of a SmartArt layout for `items` (lines; leading spaces/tabs or "-" make
/// level-2 items in a hierarchy), in a `w` x `h` box: (group inner XML).
fn smartart_shapes(layout: &str, items: &[String], w: f32, h: f32, first_id: u32) -> String {
    let fill = scheme("accent1", "");
    let line = r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln>"#;
    let arrow_fill = scheme("accent1", r#"<a:lumMod val="60000"/><a:lumOff val="40000"/>"#);
    let no_line = "<a:ln><a:noFill/></a:ln>";
    let text_rpr = |size: f32| format!(r#"<w:color w:val="FFFFFF" w:themeColor="background1"/><w:sz w:val="{0}"/><w:szCs w:val="{0}"/>"#, (size * 2.0).round());
    let level = |s: &str| if s.starts_with(['\t', ' ', '-']) { 1 } else { 0 };
    let clean = |s: &str| s.trim_start_matches(['\t', ' ', '-']).trim().to_string();
    let flat: Vec<String> = items.iter().map(|s| clean(s)).filter(|s| !s.is_empty()).collect();
    let n = flat.len().max(1);
    let mut id = first_id;
    let mut next = || {
        id += 1;
        id
    };
    let mut x = String::new();
    let size = |box_w: f32, box_h: f32, text: &str| -> f32 { (box_h * 0.28).min(box_w / (text.chars().count().max(4) as f32 * 0.55)).clamp(8.0, 24.0) };
    match layout {
        "process" => {
            let gap = (w / n as f32) * 0.28;
            let bw = (w - gap * (n as f32 - 1.0)) / n as f32;
            let bh = (bw * 0.6).min(h);
            let y = (h - bh) / 2.0;
            for (k, t) in flat.iter().enumerate() {
                let bx = k as f32 * (bw + gap);
                x.push_str(&wsp(next(), "roundRect", bx, y, bw, bh, &fill, line, t, &text_rpr(size(bw, bh, t)), 0.0));
                if k + 1 < n {
                    let (aw, ah) = (gap * 0.7, bh * 0.3);
                    x.push_str(&wsp(next(), "rightArrow", bx + bw + (gap - aw) / 2.0, y + (bh - ah) / 2.0, aw, ah, &arrow_fill, no_line, "", "", 0.0));
                }
            }
        }
        "cycle" => {
            let r = h.min(w) * 0.36;
            let (cx, cy) = (w / 2.0, h / 2.0);
            let d = (r * 0.9).min(std::f32::consts::PI * r / n as f32 * 1.1).max(30.0);
            for (k, t) in flat.iter().enumerate() {
                let a = -std::f32::consts::FRAC_PI_2 + k as f32 / n as f32 * std::f32::consts::TAU;
                x.push_str(&wsp(next(), "ellipse", cx + r * a.cos() - d / 2.0, cy + r * a.sin() - d / 2.0, d, d, &fill, line, t, &text_rpr(size(d, d, t)), 0.0));
                // An arrow halfway to the next item, pointing along the circle.
                let am = a + std::f32::consts::PI / n as f32;
                let (aw, ah) = (d * 0.35, d * 0.25);
                x.push_str(&wsp(next(), "rightArrow", cx + r * am.cos() - aw / 2.0, cy + r * am.sin() - ah / 2.0, aw, ah, &arrow_fill, no_line, "", "", am.to_degrees() + 90.0));
            }
        }
        "hierarchy" => {
            // Level-0 items in a top row, each one's level-1 items in a row beneath it.
            let mut tree: Vec<(String, Vec<String>)> = Vec::new();
            for s in items {
                let t = clean(s);
                if t.is_empty() {
                    continue;
                }
                if level(s) == 1 && !tree.is_empty() {
                    tree.last_mut().unwrap().1.push(t);
                } else {
                    tree.push((t, Vec::new()));
                }
            }
            let leaves: usize = tree.iter().map(|t| t.1.len().max(1)).sum::<usize>().max(1);
            let slot = w / leaves as f32;
            let bh = (h * 0.3).min(slot * 0.55);
            let mut at = 0.0;
            for (top, kids) in &tree {
                let span = slot * kids.len().max(1) as f32;
                let bw = (slot * 0.8).max(40.0);
                let tx = at + (span - bw) / 2.0;
                x.push_str(&wsp(next(), "roundRect", tx, h * 0.08, bw, bh, &fill, line, top, &text_rpr(size(bw, bh, top)), 0.0));
                for (k, kid) in kids.iter().enumerate() {
                    let kx = at + slot * k as f32 + slot * 0.1;
                    let ky = h * 0.6;
                    // Connector from the parent's bottom to the child's top.
                    let (x1, y1, x2, y2) = (tx + bw / 2.0, h * 0.08 + bh, kx + slot * 0.4, ky);
                    let (lx, ly, lw, lh) = (x1.min(x2), y1, (x2 - x1).abs().max(0.5), (y2 - y1).max(0.5));
                    let flip = if x2 < x1 { r#" flipH="1""# } else { "" };
                    x.push_str(&format!(
                        r#"<wps:wsp><wps:cNvPr id="{}" name="Connector"/><wps:cNvCnPr/><wps:spPr><a:xfrm{flip}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="straightConnector1"><a:avLst/></a:prstGeom><a:ln w="12700">{}</a:ln></wps:spPr><wps:bodyPr/></wps:wsp>"#,
                        next(),
                        emu(lx),
                        emu(ly),
                        emu(lw),
                        emu(lh),
                        arrow_fill
                    ));
                    x.push_str(&wsp(next(), "roundRect", kx, ky, slot * 0.8, bh, &scheme("accent1", r#"<a:lumMod val="75000"/>"#), line, kid, &text_rpr(size(slot * 0.8, bh, kid)), 0.0));
                }
                at += span;
            }
        }
        "pyramid" => {
            let lh = h / n as f32;
            for (k, t) in flat.iter().enumerate() {
                let (top_w, bot_w) = (w * k as f32 / n as f32, w * (k as f32 + 1.0) / n as f32);
                let geom = if k == 0 { "triangle" } else { "trapezoid" };
                let bx = (w - bot_w) / 2.0;
                let _ = top_w;
                x.push_str(&wsp(next(), geom, bx, k as f32 * lh, bot_w, lh, &fill, line, t, &text_rpr(size(bot_w * 0.6, lh, t)), 0.0));
            }
        }
        "vlist" => {
            let gap = 6.0;
            let bh = ((h - gap * (n as f32 - 1.0)) / n as f32).max(12.0);
            for (k, t) in flat.iter().enumerate() {
                x.push_str(&wsp(next(), "roundRect", 0.0, k as f32 * (bh + gap), w, bh, &fill, line, t, &text_rpr(size(w, bh, t)), 0.0));
            }
        }
        _ => {
            // Block list: up to 3 per row.
            let cols = n.min(3);
            let rows = n.div_ceil(cols);
            let gap = 8.0;
            let bw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
            let bh = ((h - gap * (rows as f32 - 1.0)) / rows as f32).min(bw * 0.6);
            for (k, t) in flat.iter().enumerate() {
                let (c, r) = (k % cols, k / cols);
                x.push_str(&wsp(next(), "rect", c as f32 * (bw + gap), r as f32 * (bh + gap), bw, bh, &fill, line, t, &text_rpr(size(bw, bh, t)), 0.0));
            }
        }
    }
    x
}

/// Move shapes so their bounding box starts at (0, 0): (shapes, width, height) in points.
fn fit_shapes(shapes: &str) -> (String, f32, f32) {
    let mut g = frag(&format!("<wpg:wgp>{shapes}</wpg:wgp>"));
    let boxes: Vec<(i64, i64, i64, i64)> = g
        .elements()
        .filter_map(|s| {
            let x = s.find_local("xfrm")?;
            let (o, e) = (x.child_local("off")?, x.child_local("ext")?);
            let n = |el: &Element, a: &str| el.attr(a).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            Some((n(o, "x"), n(o, "y"), n(e, "cx"), n(e, "cy")))
        })
        .collect();
    let (x0, y0) = boxes.iter().fold((i64::MAX, i64::MAX), |a, b| (a.0.min(b.0), a.1.min(b.1)));
    let (x1, y1) = boxes.iter().fold((i64::MIN, i64::MIN), |a, b| (a.0.max(b.0 + b.2), a.1.max(b.1 + b.3)));
    if boxes.is_empty() {
        return (String::new(), 1.0, 1.0);
    }
    for s in g.elements_mut() {
        fn find(e: &mut Element) -> Option<&mut Element> {
            if e.local() == "xfrm" {
                return Some(e);
            }
            e.elements_mut().find_map(find)
        }
        if let Some(o) = find(s).and_then(|x| x.elements_mut().find(|c| c.local() == "off")) {
            let n = |el: &Element, a: &str| el.attr(a).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let (x, y) = (n(o, "x") - x0, n(o, "y") - y0);
            o.set_attr("x", x.to_string());
            o.set_attr("y", y.to_string());
        }
    }
    let xml: String = g.elements().map(|e| e.to_xml()).collect();
    (xml, (x1 - x0) as f32 / 12700.0, (y1 - y0) as f32 / 12700.0)
}

impl Document {
    /// Insert a SmartArt graphic (`layout` from [`SMARTART_LAYOUTS`]) in line with the text.
    pub fn insert_smartart(&mut self, pos: &Pos, layout: &str, items: &[String]) -> Pos {
        let d = self.smartart_element(layout, items, None);
        self.insert_drawing(pos, d)
    }

    fn smartart_element(&mut self, layout: &str, items: &[String], keep_id: Option<u32>) -> Element {
        let id = keep_id.unwrap_or_else(|| self.next_drawing_id());
        let (shapes, w, h) = fit_shapes(&smartart_shapes(layout, items, 432.0, 252.0, id * 100));
        let inner = format!(
            r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{0}" cy="{1}"/><a:chOff x="0" y="0"/><a:chExt cx="{0}" cy="{1}"/></a:xfrm></wpg:grpSpPr>{shapes}</wpg:wgp>"#,
            emu(w),
            emu(h)
        );
        let descr = format!("{SMART_TAG}{layout}\n{}", items.join("\n"));
        frag(&inline_xml(id, &format!("SmartArt {id}"), &descr, w, h, "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup", &inner))
    }

    /// A SmartArt graphic made here: (layout, items).
    pub fn smartart_at(&self, path: &[usize], off: usize) -> Option<(String, Vec<String>)> {
        let p = edit::para_in(&self.body, path)?;
        let d = drawing(&item_at(p, off)?)?.clone();
        let descr = d.find_local("docPr")?.attr("descr")?.strip_prefix(SMART_TAG)?.to_string();
        let mut lines = descr.split('\n');
        let layout = lines.next()?.to_string();
        Some((layout, lines.map(str::to_string).collect()))
    }

    pub fn update_smartart(&mut self, path: &[usize], off: usize, layout: &str, items: &[String]) {
        let id = crate::objects::object_info(self, path, off).map(|i| i.id);
        let new = self.smartart_element(layout, items, id);
        self.edit_object(path, off, |d| {
            // Keep the frame (inline/anchor, size, wrap): swap the graphic and description.
            let (Some(c), Some(nc)) = (d.elements_mut().find(|e| matches!(e.local(), "inline" | "anchor")), new.elements().find(|e| e.local() == "inline")) else { return };
            for name in ["graphic", "docPr"] {
                if let (Some(slot), Some(src)) = (c.elements_mut().find(|e| e.local() == name), nc.elements().find(|e| e.local() == name)) {
                    *slot = src.clone();
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Charts

const CHART_CT: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const REL_CHART: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";

impl Document {
    /// Insert a chart (6" x 3.5", in line) with its own chart part.
    pub fn insert_chart(&mut self, pos: &Pos, chart: &Chart) -> Pos {
        let path = self.package.unique_part_name("word/charts", "chart", "xml");
        self.package.set(&path, chart.to_xml().into_bytes());
        self.package.ensure_override_content_type(&path, CHART_CT);
        let main = self.main_part.clone();
        let rid = self.package.add_rel(&main, REL_CHART, path.trim_start_matches("word/"), false);
        self.rel_targets.insert((main, rid.clone()), (path.clone(), false));
        let id = self.next_drawing_id();
        let inner = format!(r#"<c:chart r:id="{rid}"/>"#);
        let d = frag(&inline_xml(id, &format!("Chart {id}"), "", 432.0, 252.0, "http://schemas.openxmlformats.org/drawingml/2006/chart", &inner));
        self.insert_drawing(pos, d)
    }

    /// The chart part behind the drawing at (`path`, `off`).
    fn chart_part(&self, path: &[usize], off: usize) -> Option<String> {
        let p = edit::para_in(&self.body, path)?;
        let d = drawing(&item_at(p, off)?)?.clone();
        let c = d.find_local("chart")?;
        let rid = c.attr("r:id").or_else(|| c.attr_local("id"))?;
        self.rel_target(&self.main_part, rid)
    }

    pub fn chart_at(&self, path: &[usize], off: usize) -> Option<Chart> {
        let part = self.chart_part(path, off)?;
        Chart::parse(&self.package.get_xml(&part)?.root, &self.theme_ctx())
    }

    /// Rewrite a chart's part with new data and type.
    pub fn update_chart(&mut self, path: &[usize], off: usize, chart: &Chart) -> bool {
        let Some(part) = self.chart_part(path, off) else { return false };
        self.package.set(&part, chart.to_xml().into_bytes());
        // Invalidate cached layouts that keyed on the drawing: touching the item is enough.
        self.edit_object(path, off, |_| {});
        true
    }
}

// ---------------------------------------------------------------------------
// Equations

impl Document {
    /// Insert an equation (one caret position). A display equation goes in its own
    /// (centred) paragraph. Returns the position after it.
    pub fn insert_equation(&mut self, pos: &Pos, latex: &str, display: bool) -> Pos {
        self.ensure_namespaces();
        let e = crate::math::latex_to_omml(latex, display);
        let len = edit::para_len(self, &pos.story, &pos.path);
        let mut at = pos.clone();
        if display && len > 0 {
            if pos.off > 0 {
                at = edit::split_paragraph(self, pos);
            }
            if at.off < edit::para_len(self, &at.story, &at.path) {
                edit::split_paragraph(self, &at);
            }
        }
        edit::insert_item(self, &at, RunItem::Other(e), None)
    }

    fn equation_at(&self, path: &[usize], off: usize) -> Option<Element> {
        let p = edit::para_in(&self.body, path)?;
        match item_at(p, off)? {
            RunItem::Other(e) if crate::math::is_math(&e) => Some(e),
            _ => None,
        }
    }

    /// The LaTeX-style text of the equation at `off` in a body paragraph, and whether it's a
    /// display equation.
    pub fn equation_latex(&self, path: &[usize], off: usize) -> Option<(String, bool)> {
        let e = self.equation_at(path, off)?;
        Some((crate::math::omml_to_latex(&e), e.local() == "oMathPara"))
    }

    /// Replace (or with `None` delete) the equation at `off`.
    pub fn set_equation(&mut self, path: &[usize], off: usize, latex: Option<&str>) {
        let Some(old) = self.equation_at(path, off) else { return };
        let Some(p) = edit::para_mut(self, &Story::Body, path) else { return };
        match latex {
            Some(l) => {
                let new = crate::math::latex_to_omml(l, old.local() == "oMathPara");
                let Some((rp, ii, _)) = p.locate(off, false) else { return };
                if let Some(r) = p.run_at_path_mut(&rp) {
                    r.items[ii] = RunItem::Other(new);
                }
            }
            None => p.delete_range(off, off + 1),
        }
    }
}

// ---------------------------------------------------------------------------
// Icons and signature lines (pictures we draw)

/// Icons (Insert ▸ Icons): (category, symbols).
pub const ICONS: &[(&str, &str)] = &[
    ("Arrows", "←↑→↓↔↕⇐⇒⇑⇓⟲⟳➜➤⮌⮎"),
    ("Communication", "☎✆✉✍✎✏✐⌨🖂🖃🖅🖆"),
    ("Weather & Nature", "☀☁☂☃☄★☘❄⚡🌙🌲🌳🌸🌻🍀"),
    ("People & Faces", "☺☻☹⚇⚉🙂🙁🚶🏃⛹"),
    ("Office & Tools", "✂✓✔✗✘⚙⚒⚖⚠⚑⌚⌛⏰🔍🔒🔓📎📌📁📅📊"),
    ("Symbols", "♥♦♣♠♪♫☮☯☢☣⚕⚛✚✪✿❀❤⚓⚽⚾"),
    ("Transport", "✈⚓⛵🚗🚌🚲🚀🚂🚢"),
];

/// Draw `ch` in `color` as a transparent PNG `px` pixels square (with the first font that has it).
pub fn icon_png(fonts: &FontDb, ch: char, color: crate::props::Color, px: u32) -> Option<Vec<u8>> {
    let fm = ["Noto Emoji", "Symbola", "Noto Sans Symbols 2", "Noto Sans Symbols", "Segoe UI Symbol", "DejaVu Sans"]
        .iter()
        .map(|f| fonts.resolve(f, false, false))
        .find(|f| f.font.glyph(ch).0 .0 != 0)
        .or_else(|| fonts.fallback_for(ch, false, false))?;
    let size = px as f32 * 0.8;
    let (g, adv) = fm.font.glyph(ch);
    let w = adv * size / fm.font.upm;
    let x = (px as f32 - w) / 2.0;
    let y = px as f32 / 2.0 + (fm.font.ascent(size) - fm.font.descent(size)) / 2.0;
    let item = crate::layout::Item::Glyphs { font: fm.font.clone(), size, color, y, glyphs: vec![(g, x)], chars: vec![ch], synth_bold: false, synth_italic: false, scale_x: 1.0, fx: Default::default() };
    let mut r = crate::render::Renderer::new();
    let raster = r.render_transparent(&[item], px as f32, px as f32, 1.0);
    let img = image::RgbaImage::from_raw(raster.width, raster.height, raster.pixels)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

/// The picture of a signature line: an X, the line, the signer's name and title.
pub fn signature_png(fonts: &FontDb, signer: &str, title: &str) -> Vec<u8> {
    let (w, h) = (192.0f32, 96.0f32);
    let k = 3.0;
    let mut items = Vec::new();
    let fm = fonts.resolve("Aptos", false, false);
    let put = |items: &mut Vec<crate::layout::Item>, s: &str, size: f32, x: f32, y: f32| {
        let mut gx = x;
        let mut glyphs = Vec::new();
        let mut chars = Vec::new();
        for c in s.chars() {
            let (g, adv) = fm.font.glyph(c);
            glyphs.push((g, gx * k));
            chars.push(c);
            gx += adv * size / fm.font.upm;
        }
        if !glyphs.is_empty() {
            items.push(crate::layout::Item::Glyphs { font: fm.font.clone(), size: size * k, color: crate::props::Color::BLACK, y: y * k, glyphs, chars, synth_bold: false, synth_italic: false, scale_x: 1.0, fx: Default::default() });
        }
    };
    put(&mut items, "X", 22.0, 6.0, 58.0);
    items.push(crate::layout::Item::Rect { x: 4.0 * k, y: 62.0 * k, w: (w - 8.0) * k, h: 1.0 * k, color: crate::props::Color::BLACK });
    put(&mut items, signer, 9.0, 6.0, 74.0);
    put(&mut items, title, 9.0, 6.0, 86.0);
    let mut r = crate::render::Renderer::new();
    let raster = r.render_transparent(&items, w * k, h * k, 1.0);
    let img = image::RgbaImage::from_raw(raster.width, raster.height, raster.pixels).unwrap_or_default();
    let mut buf = std::io::Cursor::new(Vec::new());
    let _ = img.write_to(&mut buf, image::ImageFormat::Png);
    buf.into_inner()
}

impl Document {
    /// Insert a signature line (a VML picture marked `o:signatureline`, as Word writes it).
    pub fn insert_signature_line(&mut self, pos: &Pos, fonts: &FontDb, signer: &str, title: &str, email: &str) -> Pos {
        self.ensure_namespaces();
        let rid = self.add_image(signature_png(fonts, signer, title), "png");
        let id = self.next_drawing_id();
        let guid = format!("{{{:08X}-0000-4000-8000-{:012X}}}", id, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) & 0xFFFF_FFFF_FFFF);
        let x = format!(
            r##"<w:pict><v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" o:preferrelative="t" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"><v:stroke joinstyle="miter"/><v:formulas><v:f eqn="if lineDrawn pixelLineWidth 0"/><v:f eqn="sum @0 1 0"/><v:f eqn="sum 0 0 @1"/><v:f eqn="prod @2 1 2"/><v:f eqn="prod @3 21600 pixelWidth"/><v:f eqn="prod @3 21600 pixelHeight"/><v:f eqn="sum @0 0 1"/><v:f eqn="prod @6 1 2"/><v:f eqn="prod @7 21600 pixelWidth"/><v:f eqn="sum @8 21600 0"/><v:f eqn="prod @7 21600 pixelHeight"/><v:f eqn="sum @10 21600 0"/></v:formulas><v:path o:extrusionok="f" gradientshapeok="t" o:connecttype="rect"/><o:lock v:ext="edit" aspectratio="t"/></v:shapetype><v:shape id="SignatureLine{id}" o:spid="_x0000_i10{id}" type="#_x0000_t75" alt="Microsoft Office Signature Line..." style="width:192pt;height:96pt"><v:imagedata r:id="{rid}" o:title=""/><o:lock v:ext="edit" ungrouping="t" rotation="t" cropping="t" verticies="t" text="t" grouping="t"/><o:signatureline v:ext="edit" id="{guid}" provid="{{00000000-0000-0000-0000-000000000000}}" o:suggestedsigner="{}" o:suggestedsigner2="{}" o:suggestedsigneremail="{}" issignatureline="t"/></v:shape></w:pict>"##,
            esc(signer),
            esc(title),
            esc(email)
        );
        let e = frag(&x);
        edit::insert_item(self, pos, RunItem::Other(e), None)
    }
}

// ---------------------------------------------------------------------------
// Text from another file

impl Document {
    /// Insert the body of another document at `pos` (pictures come along; list numbering
    /// and section breaks don't).
    pub fn insert_file(&mut self, pos: &Pos, other: &Document) -> Pos {
        let mut blocks: Vec<Block> = other.body.clone();
        // Pictures: copy the image parts and point the drawings at the new relationships.
        let mut rid_map: Vec<(String, String)> = Vec::new();
        fn walk(e: &Element, out: &mut Vec<String>) {
            for (k, v) in &e.attrs {
                if k == "r:embed" || (k == "r:id" && e.local() == "imagedata") {
                    out.push(v.clone());
                }
            }
            for c in e.elements() {
                walk(c, out);
            }
        }
        let mut rids = Vec::new();
        for b in &blocks {
            walk(&model::block_to_xml(b), &mut rids);
        }
        rids.sort();
        rids.dedup();
        for rid in rids {
            if let Some((key, data)) = other.image_for(&other.main_part, &rid) {
                let ext = key.rsplit('.').next().unwrap_or("png").to_string();
                let new = self.add_image(data.to_vec(), &ext);
                rid_map.push((rid, new));
            }
        }
        fn remap(e: &mut Element, map: &[(String, String)]) {
            for (k, v) in e.attrs.iter_mut() {
                if (k == "r:embed" || (k == "r:id" && e.name.ends_with("imagedata")))
                    && let Some((_, n)) = map.iter().find(|m| m.0 == *v)
                {
                    *v = n.clone();
                }
            }
            for c in e.elements_mut() {
                remap(c, map);
            }
        }
        for b in blocks.iter_mut() {
            let mut x = model::block_to_xml(b);
            remap(&mut x, &rid_map);
            // Lists refer to the other document's numbering: drop it; and its section breaks.
            fn tidy(e: &mut Element) {
                e.children.retain(|n| !matches!(n, Node::Element(c) if c.name == "w:numPr" || c.name == "w:sectPr"));
                for c in e.elements_mut() {
                    tidy(c);
                }
            }
            tidy(&mut x);
            *b = model::parse_block(&x);
        }
        self.insert_blocks(pos, blocks)
    }

    /// Insert whole blocks at `pos` (splitting its paragraph). Returns the position after them.
    pub fn insert_blocks(&mut self, pos: &Pos, blocks: Vec<Block>) -> Pos {
        if blocks.is_empty() {
            return pos.clone();
        }
        let len = edit::para_len(self, &pos.story, &pos.path);
        let _ = len;
        let tail = edit::split_paragraph(self, pos);
        let idx = *tail.path.last().unwrap();
        let n = blocks.len();
        if let Some(c) = edit::blocks_mut(self, &pos.story).and_then(|b| container(b, &tail.path)) {
            for (k, b) in blocks.into_iter().enumerate() {
                c.insert(idx + k, b);
            }
        }
        let mut p = tail.path.clone();
        *p.last_mut().unwrap() = idx + n;
        Pos { story: pos.story.clone(), path: p, off: 0 }
    }

    /// Copies of the blocks in a selection (partial paragraphs cut to the selection).
    pub fn selection_blocks(&self, a: &Pos, b: &Pos) -> Vec<Block> {
        let (a, b) = if a.cmp_doc(b) == std::cmp::Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        let Some(blocks) = edit::blocks_ref(self, &a.story) else { return Vec::new() };
        edit::para_paths(blocks)
            .into_iter()
            .filter(|p| *p >= a.path && *p <= b.path)
            .filter_map(|p| {
                let par = edit::para_in(blocks, &p)?;
                let len = par.char_len();
                let (s, e) = (if p == a.path { a.off } else { 0 }, if p == b.path { b.off } else { len });
                Some(Block::Paragraph(par.slice(s, e)))
            })
            .collect()
    }
}

fn container<'a>(blocks: &'a mut Vec<Block>, path: &[usize]) -> Option<&'a mut Vec<Block>> {
    if path.len() <= 1 {
        return Some(blocks);
    }
    match blocks.get_mut(path[0])? {
        Block::Table(t) if path.len() >= 4 => {
            let model::RowItem::Row(r) = t.rows.get_mut(path[1])? else { return None };
            let model::CellItem::Cell(c) = r.cells.get_mut(path[2])? else { return None };
            container(&mut c.blocks, &path[3..])
        }
        Block::Sdt { content, .. } => container(content, &path[1..]),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Fields and document properties

/// Fields offered in Insert ▸ Quick Parts ▸ Field.
pub const FIELDS: &[(&str, &str)] = &[
    ("PAGE", "Page number"),
    ("NUMPAGES", "Number of pages"),
    ("DATE \\@ \"M/d/yyyy\"", "Today's date"),
    ("TIME \\@ \"h:mm am/pm\"", "Current time"),
    ("FILENAME", "File name"),
    ("AUTHOR", "Author"),
    ("TITLE", "Title"),
    ("SUBJECT", "Subject"),
    ("NUMWORDS", "Number of words"),
    ("NUMCHARS", "Number of characters"),
    ("USERNAME", "User name"),
];

/// Document properties offered in Quick Parts: (name, core.xml element, prefix).
pub const PROPERTIES: &[(&str, &str, &str)] = &[
    ("Title", "title", "dc"),
    ("Author", "creator", "dc"),
    ("Subject", "subject", "dc"),
    ("Keywords", "keywords", "cp"),
    ("Category", "category", "cp"),
    ("Comments", "description", "dc"),
    ("Status", "contentStatus", "cp"),
];

impl Document {
    /// A core document property (`docProps/core.xml`).
    pub fn core_property(&self, element: &str) -> String {
        self.package.get_xml("docProps/core.xml").and_then(|x| x.root.elements().find(|e| e.local() == element).map(|e| e.text())).unwrap_or_default()
    }

    /// What a field shows now.
    pub fn field_result(&self, instr: &str, page: i32, pages: usize) -> String {
        let kw = instr.split_whitespace().next().unwrap_or("");
        let now = crate::document::now_iso();
        let (date, time) = now.split_once('T').unwrap_or((&now, ""));
        match kw {
            "PAGE" => page.to_string(),
            "NUMPAGES" => pages.to_string(),
            "DATE" => {
                let p: Vec<&str> = date.split('-').collect();
                if p.len() == 3 { format!("{}/{}/{}", p[1].trim_start_matches('0'), p[2].trim_start_matches('0'), p[0]) } else { date.to_string() }
            }
            "TIME" => {
                let h: u32 = time.get(0..2).and_then(|v| v.parse().ok()).unwrap_or(0);
                let m = time.get(3..5).unwrap_or("00");
                format!("{}:{m} {}", if h.is_multiple_of(12) { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" })
            }
            "FILENAME" => self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| self.title()),
            "AUTHOR" => self.core_property("creator"),
            "TITLE" => self.core_property("title"),
            "SUBJECT" => self.core_property("subject"),
            "NUMWORDS" => self.word_count().to_string(),
            "NUMCHARS" => self.plain_text().chars().filter(|c| !c.is_whitespace()).count().to_string(),
            "USERNAME" => self.author.clone(),
            _ => String::new(),
        }
    }

    /// Insert a field with its current result.
    pub fn insert_field(&mut self, pos: &Pos, instr: &str, result: &str) -> Pos {
        let x = format!(r#"<w:p>{}</w:p>"#, crate::references::field_xml(instr, result, ""));
        let Block::Paragraph(fp) = model::parse_block(&frag(&x)) else { return pos.clone() };
        if let Some(p) = edit::para_mut(self, &pos.story, &pos.path) {
            p.insert_inlines(pos.off, fp.inlines);
        }
        Pos { off: pos.off + result.chars().count(), ..pos.clone() }
    }

    /// Insert runs given as XML (a field with nested fields, say); returns the position after them.
    pub fn insert_field_xml(&mut self, pos: &Pos, runs: &str) -> Pos {
        let Block::Paragraph(fp) = model::parse_block(&frag(&format!("<w:p>{runs}</w:p>"))) else { return pos.clone() };
        let n = fp.char_len();
        if let Some(p) = edit::para_mut(self, &pos.story, &pos.path) {
            p.insert_inlines(pos.off, fp.inlines);
        }
        Pos { off: pos.off + n, ..pos.clone() }
    }

    /// Insert a document property as a content control bound to `core.xml` (as Word does).
    pub fn insert_property(&mut self, pos: &Pos, name: &str, element: &str, prefix: &str) -> Pos {
        let value = self.core_property(element);
        let shown = if value.is_empty() { format!("[{name}]") } else { value };
        let ns = if prefix == "dc" { "http://purl.org/dc/elements/1.1/" } else { "http://schemas.openxmlformats.org/package/2006/metadata/core-properties" };
        let id = 1_700_000_000u32.wrapping_add(self.new_id());
        let x = format!(
            r#"<w:p><w:sdt><w:sdtPr><w:alias w:val="{n}"/><w:tag w:val=""/><w:id w:val="{id}"/><w:dataBinding w:prefixMappings="xmlns:ns0='{ns}' xmlns:ns1='http://schemas.openxmlformats.org/package/2006/metadata/core-properties'" w:xpath="/ns1:coreProperties[1]/ns0:{element}[1]" w:storeItemID="{{6C3C8BC8-F283-45AE-878A-BAB7291924A1}}"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t xml:space="preserve">{v}</w:t></w:r></w:sdtContent></w:sdt></w:p>"#,
            n = esc(name),
            v = esc(&shown)
        );
        let Block::Paragraph(fp) = model::parse_block(&frag(&x)) else { return pos.clone() };
        if let Some(p) = edit::para_mut(self, &pos.story, &pos.path) {
            p.insert_inlines(pos.off, fp.inlines);
        }
        Pos { off: pos.off + shown.chars().count(), ..pos.clone() }
    }
}

// ---------------------------------------------------------------------------
// Header and footer designs

pub const HF_DESIGNS: &[(&str, &str)] = &[("blank", "Blank"), ("three", "Blank (Three Columns)"), ("title", "Title"), ("accent", "Accent Bar"), ("date", "Title and Date")];

impl Document {
    fn hf_blocks(&self, design: &str, footer: bool) -> Vec<Block> {
        let sections = self.sections();
        let s = &sections.last().expect("section").1;
        let width = ((s.page_w - s.margin_left - s.margin_right - s.gutter) * 20.0).round() as i64;
        let style = if footer { "Footer" } else { "Header" };
        let tabs = format!(r#"<w:tabs><w:tab w:val="center" w:pos="{}"/><w:tab w:val="right" w:pos="{width}"/></w:tabs>"#, width / 2);
        let run = |t: &str, rpr: &str| format!(r#"<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, esc(t));
        let title = self.core_property("title");
        let title = if title.is_empty() { "[Document title]".to_string() } else { title };
        let accent = r#"<w:color w:val="156082" w:themeColor="accent1"/>"#;
        let p = match design {
            "three" => format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{tabs}</w:pPr>{}<w:r><w:tab/></w:r>{}<w:r><w:tab/></w:r>{}</w:p>"#, run("[Type here]", ""), run("[Type here]", ""), run("[Type here]", "")),
            "title" => format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:jc w:val="center"/></w:pPr>{}</w:p>"#, run(&title.to_uppercase(), &format!("{accent}<w:sz w:val=\"20\"/>"))),
            "accent" => format!(
                r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:pBdr><w:{} w:val="single" w:sz="24" w:space="4" w:color="156082" w:themeColor="accent1"/></w:pBdr></w:pPr>{}</w:p>"#,
                if footer { "top" } else { "bottom" },
                run(&title, "<w:b/>")
            ),
            "date" => format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{tabs}</w:pPr>{}<w:r><w:tab/></w:r><w:r><w:tab/></w:r>{}</w:p>"#, run(&title, accent), run("[Date]", "")),
            _ => format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{}</w:p>"#, run("[Type here]", "")),
        };
        vec![model::parse_block(&frag(&p))]
    }

    /// Put a header (or footer) design on every page (kept: watermarks and page numbers).
    pub fn set_header_design(&mut self, footer: bool, design: &str) -> Option<String> {
        let mut rids = self.hf_rids(footer);
        if rids.is_empty() {
            rids.push(self.create_hf(footer));
        }
        let blocks = self.hf_blocks(design, footer);
        for rid in &rids {
            if let Some(hf) = self.header_footers.get_mut(rid) {
                hf.blocks.retain(|b| {
                    let x = model::block_to_xml(b).to_xml();
                    x.contains("Watermarks") || crate::pagenum::is_page_number_block(b)
                });
                let at = hf.blocks.len().min(if footer { hf.blocks.len() } else { hf.blocks.iter().take_while(|b| model::block_to_xml(b).to_xml().contains("Watermarks")).count() });
                for (k, b) in blocks.iter().enumerate() {
                    hf.blocks.insert(at + k, b.clone());
                }
                hf.dirty = true;
            }
        }
        rids.into_iter().next()
    }

    /// Remove the header (or footer) text (watermarks stay).
    pub fn remove_header(&mut self, footer: bool) {
        for rid in self.hf_rids(footer) {
            if let Some(hf) = self.header_footers.get_mut(&rid) {
                hf.blocks.retain(|b| model::block_to_xml(b).to_xml().contains("Watermarks"));
                hf.blocks.push(Block::Paragraph(Paragraph::with_style(if footer { "Footer" } else { "Header" })));
                hf.dirty = true;
            }
        }
    }

    /// The header (or footer) to edit: the first page's, creating one if needed.
    pub fn header_to_edit(&mut self, footer: bool) -> String {
        match self.hf_rids(footer).into_iter().next() {
            Some(r) => r,
            None => self.create_hf(footer),
        }
    }
}

// ---------------------------------------------------------------------------
// Sort

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Text,
    Number,
}

fn sort_key(t: &str, by: SortBy) -> (f64, String) {
    match by {
        SortBy::Number => {
            let n: String = t.chars().skip_while(|c| !c.is_ascii_digit() && *c != '-').take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | ',')).filter(|c| *c != ',').collect();
            (n.parse().unwrap_or(f64::MAX), String::new())
        }
        SortBy::Text => (0.0, t.to_lowercase()),
    }
}

impl Document {
    /// Sort the body paragraphs between `a` and `b` (top level), or the rows of the table
    /// holding `a` by `column` (keeping a header row).
    pub fn sort(&mut self, a: &Pos, b: &Pos, by: SortBy, descending: bool, column: usize, header_row: bool) -> bool {
        let (a, b) = if a.cmp_doc(b) == std::cmp::Ordering::Greater { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
        if a.story != Story::Body {
            return false;
        }
        if a.path.len() >= 4 {
            let Some(Block::Table(t)) = self.body.get_mut(a.path[0]) else { return false };
            let skip = usize::from(header_row);
            let mut rows: Vec<model::RowItem> = std::mem::take(&mut t.rows);
            let head: Vec<model::RowItem> = rows.drain(..skip.min(rows.len())).collect();
            let text = |r: &model::RowItem| -> String {
                match r {
                    model::RowItem::Row(r) => r.cells().nth(column).map(|c| c.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect::<Vec<_>>().join(" ")).unwrap_or_default(),
                    _ => String::new(),
                }
            };
            rows.sort_by(|x, y| {
                let (kx, ky) = (sort_key(&text(x), by), sort_key(&text(y), by));
                let o = kx.0.partial_cmp(&ky.0).unwrap_or(std::cmp::Ordering::Equal).then(kx.1.cmp(&ky.1));
                if descending { o.reverse() } else { o }
            });
            t.rows = head.into_iter().chain(rows).collect();
            return true;
        }
        let (i0, i1) = (a.path[0], b.path[0]);
        if i1 <= i0 || !self.body[i0..=i1].iter().all(|b| matches!(b, Block::Paragraph(_))) {
            return false;
        }
        // The last paragraph may carry the section break: it stays in place.
        let sect = match &mut self.body[i1] {
            Block::Paragraph(p) => p.ppr.as_mut().and_then(|x| {
                let s = x.child("w:sectPr").cloned();
                x.remove_child("w:sectPr");
                s
            }),
            _ => None,
        };
        let mut part: Vec<Block> = self.body.drain(i0..=i1).collect();
        let text = |b: &Block| if let Block::Paragraph(p) = b { p.plain_text() } else { String::new() };
        part.sort_by(|x, y| {
            let (kx, ky) = (sort_key(&text(x), by), sort_key(&text(y), by));
            let o = kx.0.partial_cmp(&ky.0).unwrap_or(std::cmp::Ordering::Equal).then(kx.1.cmp(&ky.1));
            if descending { o.reverse() } else { o }
        });
        if let (Some(s), Some(Block::Paragraph(p))) = (sect, part.last_mut()) {
            p.ppr_mut().set_child(s, crate::props::PPR_ORDER);
        }
        for (k, blk) in part.into_iter().enumerate() {
            self.body.insert(i0 + k, blk);
        }
        true
    }
}

// ---------------------------------------------------------------------------

fn item_at(p: &Paragraph, off: usize) -> Option<RunItem> {
    let (rp, ii, _) = p.locate(off, false)?;
    let mut items = &p.inlines;
    let mut run = None;
    for (d, &i) in rp.iter().enumerate() {
        match items.get(i)? {
            Inline::Run(r) if d + 1 == rp.len() => run = Some(r),
            Inline::Container { children, .. } => items = children,
            _ => return None,
        }
    }
    run?.items.get(ii).cloned()
}

fn drawing(it: &RunItem) -> Option<&Element> {
    match it {
        RunItem::Drawing(d) => Some(d),
        RunItem::Other(e) if e.name == "mc:AlternateContent" => crate::layout::alternate_drawing_pub(e),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(d: &Document) -> Document {
        let pkg = d.to_package();
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write(&mut buf).unwrap();
        Document::from_package(crate::opc::Package::from_bytes(buf.into_inner()).unwrap()).unwrap()
    }

    fn text_of(d: &Document) -> Vec<String> {
        d.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.plain_text()) } else { None }).collect()
    }

    #[test]
    fn objects_insert_and_render() {
        let fonts = FontDb::load_system();
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        let at = d.insert_text_box(&at, 144.0, 72.0, "Hello box");
        let at = d.insert_smartart(&at, "process", &["One".into(), "Two".into(), "Three".into()]);
        let at = d.insert_chart(&at, &Chart::default());
        let at = edit::insert_text(&mut d, &at, " and ", None);
        let after = d.insert_equation(&at, r"x=\frac{1}{2}", false);
        assert_eq!(after.off, at.off + 1, "an equation is one position");
        let eq = at.off;
        let d = saved(&d);
        let objs = crate::objects::all_objects(&d);
        assert_eq!(objs.iter().map(|o| o.2.kind).collect::<Vec<_>>(), vec!["Text Box", "Group", "Chart"]);
        assert_eq!(d.object_text(&objs[0].0, objs[0].1).as_deref(), Some("Hello box"));
        assert_eq!(d.smartart_at(&objs[1].0, objs[1].1).map(|s| s.1.len()), Some(3));
        let part = d.chart_part(&objs[2].0, objs[2].1);
        assert!(part.is_some(), "chart part");
        let x = d.package.get(part.as_ref().unwrap()).map(|b| String::from_utf8_lossy(b).chars().take(600).collect::<String>());
        assert_eq!(d.chart_at(&objs[2].0, objs[2].1).map(|c| c.series.len()), Some(3), "{part:?} {x:?}");
        assert_eq!(d.equation_latex(&[0], eq).map(|e| e.0), Some(r"x=\frac{1}{2}".to_string()));
        let l = crate::layout::layout_document(&d, &fonts, &Default::default());
        let items = &l.pages[0].items;
        assert!(items.iter().filter(|i| matches!(i, crate::layout::Item::Path { .. })).count() >= 3, "SmartArt shapes and arrows");
        assert!(l.pages[0].objects.iter().any(|o| o.off >= crate::layout::MATH_OFF));
        // Edits.
        let mut d = d;
        d.set_object_text(&objs[0].0, objs[0].1, "New\ntext");
        assert_eq!(d.object_text(&objs[0].0, objs[0].1).as_deref(), Some("New\ntext"));
        let mut c = Chart::default();
        c.kind = crate::charts::ChartKind::Pie;
        assert!(d.update_chart(&objs[2].0, objs[2].1, &c));
        assert_eq!(d.chart_at(&objs[2].0, objs[2].1).map(|c| c.kind), Some(crate::charts::ChartKind::Pie));
        d.set_equation(&[0], eq, Some(r"\sqrt{2}"));
        assert_eq!(d.equation_latex(&[0], eq).map(|e| e.0), Some(r"\sqrt{2}".to_string()));
        // Splitting at the end of the paragraph keeps the equation where it was.
        let end = edit::para_len(&d, &Story::Body, &[0]);
        edit::split_paragraph(&mut d, &Pos::body(vec![0], end));
        assert!(d.equation_latex(&[0], eq).is_some());
        d.set_equation(&[0], eq, None);
        assert!(d.equation_latex(&[0], eq).is_none());
    }

    #[test]
    fn display_equation_gets_its_own_paragraph() {
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        let at = edit::insert_text(&mut d, &at, "Before after", None);
        d.insert_equation(&Pos { off: 6, ..at }, r"a^{2}", true);
        assert_eq!(text_of(&d), vec!["Before", "\u{FFFC}", " after"]);
        assert!(d.equation_latex(&[1], 0).is_some_and(|e| e.1));
        // Saved bare (not inside a run) and read back the same.
        let x = crate::model::paragraph_to_xml(match &d.body[1] { Block::Paragraph(p) => p, _ => panic!() }).to_xml();
        assert!(x.contains("<w:p><m:oMathPara>") || x.contains("</w:pPr><m:oMathPara>"), "{x}");
        let d = saved(&d);
        assert!(d.equation_latex(&[1], 0).is_some_and(|e| e.1));
    }

    #[test]
    fn fields_properties_headers_sort() {
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        let r = d.field_result("NUMPAGES", 1, 3);
        let at = d.insert_field(&at, "NUMPAGES", &r);
        d.insert_property(&at, "Title", "title", "dc");
        assert_eq!(text_of(&d)[0], "3[Title]");
        d.set_header_design(false, "three");
        let rid = d.header_to_edit(false);
        assert_eq!(d.header_footers[&rid].blocks.len(), 1);
        let Block::Paragraph(p) = &d.header_footers[&rid].blocks[0] else { panic!() };
        assert_eq!(p.plain_text(), "[Type here]\t[Type here]\t[Type here]");
        d.remove_header(false);
        // Sort paragraphs.
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        edit::insert_text(&mut d, &at, "pear\napple\n10\n9", None);
        d.sort(&Pos::body(vec![0], 0), &Pos::body(vec![3], 0), SortBy::Text, false, 0, false);
        assert_eq!(text_of(&d), vec!["10", "9", "apple", "pear"]);
        d.sort(&Pos::body(vec![0], 0), &Pos::body(vec![1], 0), SortBy::Number, false, 0, false);
        assert_eq!(text_of(&d), vec!["9", "10", "apple", "pear"]);
    }

    #[test]
    fn icons_signature_and_insert_file() {
        let fonts = FontDb::load_system();
        let png = icon_png(&fonts, '★', crate::props::Color::BLACK, 64).expect("icon");
        let img = image::load_from_memory(&png).unwrap();
        assert!(img.to_rgba8().pixels().any(|p| p[3] > 0), "icon has ink");
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        d.insert_signature_line(&at, &fonts, "Ann Smith", "Director", "ann@example.com");
        let d2 = saved(&d);
        let l = crate::layout::layout_document(&d2, &fonts, &Default::default());
        assert!(l.pages[0].items.iter().any(|i| matches!(i, crate::layout::Item::Image { .. })), "signature picture shows");
        let mut other = Document::new_blank();
        let at = edit::start_of_doc(&other);
        edit::insert_text(&mut other, &at, "From elsewhere\nSecond", None);
        let mut d = Document::new_blank();
        let at = edit::start_of_doc(&d);
        let at = edit::insert_text(&mut d, &at, "AB", None);
        d.insert_file(&Pos { off: 1, ..at }, &other);
        assert_eq!(text_of(&d), vec!["A", "From elsewhere", "Second", "B"]);
    }
}
