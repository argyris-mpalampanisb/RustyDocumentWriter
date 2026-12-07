//! DrawingML (wp:inline / wp:anchor) and legacy VML picture interpretation.

use crate::model::Block;
use crate::props::Color;
use crate::xml::Element;
use std::sync::Arc;

pub const EMU_PER_PT: f32 = 12700.0;

#[derive(Clone, Debug)]
pub enum DrawKind {
    Image { key: String, data: Arc<Vec<u8>>, crop: [f32; 4] },
    /// A DrawingML shape: preset geometry (`rect`, `ellipse`, `roundRect`, `rightArrow`…),
    /// fill, outline (with arrow heads at the start/end of lines) and text.
    /// `warp`: the text's `a:prstTxWarp` preset (WordArt Transform), "" for none.
    Shape { fill: Option<Color>, line: Option<(Color, f32)>, text: Vec<Block>, insets: [f32; 4], geom: String, v_anchor: String, arrows: (bool, bool), warp: String },
    /// Shapes and pictures laid out together (a group, or a SmartArt drawing): each with
    /// its offset in the group's box.
    Group(Vec<(DrawingObj, f32, f32)>),
    /// A chart drawn from its cached values.
    Chart(Arc<crate::charts::Chart>),
    /// Prepared display items, relative to the object's top-left (equations).
    Items(Vec<super::Item>),
    Placeholder(String),
    /// VML text path (`v:textpath`, e.g. a watermark): the text is stretched to fill the
    /// shape box, rotated `rotation` degrees clockwise about its centre.
    TextArt { text: String, family: String, bold: bool, italic: bool, color: Color, alpha: f32, rotation: f32 },
}

#[derive(Clone, Debug)]
pub struct Anchor {
    pub h_rel: String,
    pub h_off: f32,
    pub h_align: Option<String>,
    pub v_rel: String,
    pub v_off: f32,
    pub v_align: Option<String>,
    pub wrap: String,
    pub wrap_side: String,
    pub behind: bool,
    pub dist: [f32; 4], // t, b, l, r
    /// `relativeHeight`: stacking order among floating objects.
    pub z: u32,
}

#[derive(Clone, Debug)]
pub struct DrawingObj {
    pub w: f32,
    pub h: f32,
    pub kind: DrawKind,
    pub anchor: Option<Anchor>,
    /// Character offset of the drawing in its paragraph, when it comes from editable body text.
    pub src_off: Option<usize>,
    /// Rotation in degrees (clockwise) and horizontal/vertical flips.
    pub rot: f32,
    pub flip: (bool, bool),
    /// Part of the height below the text baseline (inline equations).
    pub desc: f32,
    /// `wp:docPr/@name` and `@hidden`.
    pub name: String,
    pub hidden: bool,
}

impl DrawingObj {
    pub fn new(w: f32, h: f32, kind: DrawKind) -> DrawingObj {
        DrawingObj { w, h, kind, anchor: None, src_off: None, rot: 0.0, flip: (false, false), desc: 0.0, name: String::new(), hidden: false }
    }
}

/// Outline of a preset shape (`a:prstGeom/@prst`) in a `w` x `h` box, as a polygon.
pub fn geom_path(geom: &str, w: f32, h: f32) -> Vec<(f32, f32)> {
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize| -> Vec<(f32, f32)> {
        (0..=n).map(|k| {
            let a = (a0 + (a1 - a0) * k as f32 / n as f32).to_radians();
            (cx + rx * a.cos(), cy + ry * a.sin())
        }).collect()
    };
    let m = w.min(h);
    match geom {
        "ellipse" | "flowChartConnector" => arc(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 0.0, 360.0, 64),
        "roundRect" | "flowChartAlternateProcess" => {
            let r = m * 0.1667;
            let mut v = arc(w - r, r, r, r, -90.0, 0.0, 8);
            v.extend(arc(w - r, h - r, r, r, 0.0, 90.0, 8));
            v.extend(arc(r, h - r, r, r, 90.0, 180.0, 8));
            v.extend(arc(r, r, r, r, 180.0, 270.0, 8));
            v
        }
        "triangle" | "flowChartExtract" => vec![(w / 2.0, 0.0), (w, h), (0.0, h)],
        "rtTriangle" => vec![(0.0, 0.0), (w, h), (0.0, h)],
        "diamond" | "flowChartDecision" => vec![(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)],
        "parallelogram" | "flowChartInputOutput" => vec![(m * 0.25, 0.0), (w, 0.0), (w - m * 0.25, h), (0.0, h)],
        "trapezoid" => vec![(m * 0.25, 0.0), (w - m * 0.25, 0.0), (w, h), (0.0, h)],
        "pentagon" | "homePlate" => vec![(0.0, 0.0), (w - m * 0.5, 0.0), (w, h / 2.0), (w - m * 0.5, h), (0.0, h)],
        "chevron" => vec![(0.0, 0.0), (w - m * 0.5, 0.0), (w, h / 2.0), (w - m * 0.5, h), (0.0, h), (m * 0.5, h / 2.0)],
        "hexagon" => vec![(m * 0.25, 0.0), (w - m * 0.25, 0.0), (w, h / 2.0), (w - m * 0.25, h), (m * 0.25, h), (0.0, h / 2.0)],
        "octagon" => {
            let c = m * 0.29;
            vec![(c, 0.0), (w - c, 0.0), (w, c), (w, h - c), (w - c, h), (c, h), (0.0, h - c), (0.0, c)]
        }
        "rightArrow" => {
            let (hw, sh) = (m * 0.5, h * 0.25);
            vec![(0.0, sh), (w - hw, sh), (w - hw, 0.0), (w, h / 2.0), (w - hw, h), (w - hw, h - sh), (0.0, h - sh)]
        }
        "leftArrow" => {
            let (hw, sh) = (m * 0.5, h * 0.25);
            vec![(w, sh), (hw, sh), (hw, 0.0), (0.0, h / 2.0), (hw, h), (hw, h - sh), (w, h - sh)]
        }
        "upArrow" => {
            let (hh, sw) = (m * 0.5, w * 0.25);
            vec![(sw, h), (sw, hh), (0.0, hh), (w / 2.0, 0.0), (w, hh), (w - sw, hh), (w - sw, h)]
        }
        "downArrow" => {
            let (hh, sw) = (m * 0.5, w * 0.25);
            vec![(sw, 0.0), (sw, h - hh), (0.0, h - hh), (w / 2.0, h), (w, h - hh), (w - sw, h - hh), (w - sw, 0.0)]
        }
        "star5" => (0..10)
            .map(|k| {
                let a = (-90.0 + k as f32 * 36.0f32).to_radians();
                let r = if k % 2 == 0 { 1.0 } else { 0.382 };
                (w / 2.0 + w / 2.0 * r * a.cos(), h / 2.0 + h / 2.0 * r * a.sin() + h * 0.05)
            })
            .collect(),
        "heart" => {
            let mut v = arc(w * 0.27, h * 0.3, w * 0.25, h * 0.27, 150.0, 340.0, 16);
            v.extend(arc(w * 0.73, h * 0.3, w * 0.25, h * 0.27, 200.0, 390.0, 16));
            v.push((w / 2.0, h));
            v
        }
        "plus" | "mathPlus" => {
            let t = m * 0.25;
            let (a, b) = ((w - t) / 2.0, (h - t) / 2.0);
            vec![(a, 0.0), (a + t, 0.0), (a + t, b), (w, b), (w, b + t), (a + t, b + t), (a + t, h), (a, h), (a, b + t), (0.0, b + t), (0.0, b), (a, b)]
        }
        _ => vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)],
    }
}

fn emu(e: Option<&str>) -> f32 {
    e.and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) as f32 / EMU_PER_PT
}

/// Resolve a DrawingML color element (a:srgbClr, a:schemeClr, ...) with lumMod/lumOff/tint/shade.
pub fn dml_color(fill: &Element, tc: &crate::props::ThemeCtx) -> Option<Color> {
    let c = fill.elements().next()?;
    let mut base = match c.local() {
        "srgbClr" => Color::from_hex(c.attr("val")?)?,
        "schemeClr" => {
            let v = c.attr("val")?;
            let name = match v {
                "tx1" => "text1",
                "tx2" => "text2",
                "bg1" => "background1",
                "bg2" => "background2",
                "phClr" => "accent1",
                o => o,
            };
            tc.theme_color(name)?
        }
        "sysClr" => c.attr("lastClr").and_then(Color::from_hex).unwrap_or(Color::BLACK),
        "prstClr" => match c.attr("val")? {
            "black" => Color::BLACK,
            "white" => Color::WHITE,
            "red" => Color(255, 0, 0),
            "blue" => Color(0, 0, 255),
            "green" => Color(0, 128, 0),
            "yellow" => Color(255, 255, 0),
            _ => Color(128, 128, 128),
        },
        _ => return None,
    };
    let pct = |e: &Element| e.attr("val").and_then(|v| v.parse::<f32>().ok()).unwrap_or(100000.0) / 100000.0;
    let mut lm = 1.0;
    let mut lo = 0.0;
    for m in c.elements() {
        match m.local() {
            "lumMod" => lm = pct(m),
            "lumOff" => lo = pct(m),
            "tint" => base = base.tint(pct(m)),
            "shade" => base = base.shade(pct(m)),
            _ => {}
        }
    }
    if lm != 1.0 || lo != 0.0 {
        base = base.lum_mod_off(lm, lo);
    }
    Some(base)
}

/// A box in points: (x, y, width, height).
type Box4 = (f32, f32, f32, f32);
/// A transform: box, rotation, flips (h, v) and the child coordinate box (groups).
type Xfrm = (Box4, f32, (bool, bool), Option<Box4>);
/// A parsed group member: what it draws, its box, rotation and flips.
type Member = (DrawKind, Option<Box4>, f32, (bool, bool));

/// `a:xfrm`: (offset x, y, width, height) in points, rotation in degrees, flips, child box.
fn xfrm(e: Option<&Element>) -> Option<Xfrm> {
    let x = e?;
    let off = x.child_local("off");
    let ext = x.child_local("ext");
    let r = (emu(off.and_then(|o| o.attr("x"))), emu(off.and_then(|o| o.attr("y"))), emu(ext.and_then(|o| o.attr("cx"))), emu(ext.and_then(|o| o.attr("cy"))));
    let rot = x.attr("rot").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / 60000.0;
    let on = |k: &str| x.attr(k).is_some_and(|v| v == "1" || v == "true");
    let ch = x.child_local("chOff").zip(x.child_local("chExt")).map(|(o, e)| (emu(o.attr("x")), emu(o.attr("y")), emu(e.attr("cx")), emu(e.attr("cy"))));
    Some((r, rot, (on("flipH"), on("flipV")), ch))
}

/// DrawingML text (`a:p` paragraphs, as in SmartArt and chart titles) as Word paragraphs.
pub fn dml_paragraphs(body: &Element, tc: &crate::props::ThemeCtx) -> Vec<Block> {
    let esc = |t: &str| {
        let mut o = String::new();
        crate::xml::escape_text(t, &mut o);
        o
    };
    let mut x = String::new();
    for p in body.elements().filter(|e| e.local() == "p") {
        let jc = match p.child_local("pPr").and_then(|pp| pp.attr("algn")) {
            Some("ctr") => "center",
            Some("r") => "right",
            Some("just") => "both",
            _ => "left",
        };
        x.push_str(&format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:jc w:val="{jc}"/></w:pPr>"#));
        for r in p.elements().filter(|e| matches!(e.local(), "r" | "fld")) {
            let rp = r.child_local("rPr");
            let mut rpr = String::new();
            if rp.and_then(|r| r.attr("b")).is_some_and(|v| v == "1") {
                rpr.push_str("<w:b/>");
            }
            if rp.and_then(|r| r.attr("i")).is_some_and(|v| v == "1") {
                rpr.push_str("<w:i/>");
            }
            if let Some(c) = rp.and_then(|r| r.child_local("solidFill")).and_then(|f| dml_color(f, tc)) {
                rpr.push_str(&format!(r#"<w:color w:val="{}"/>"#, c.to_hex()));
            }
            if let Some(sz) = rp.and_then(|r| r.attr("sz")).and_then(|v| v.parse::<f32>().ok()) {
                rpr.push_str(&format!(r#"<w:sz w:val="{0}"/><w:szCs w:val="{0}"/>"#, (sz / 50.0).round()));
            }
            let t = r.child_local("t").map(|t| t.text()).unwrap_or_default();
            x.push_str(&format!(r#"<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, esc(&t)));
        }
        x.push_str("</w:p>");
    }
    let root = crate::xml::parse_str(&format!(r#"<x xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{x}</x>"#)).map(|d| d.root);
    root.map(|r| crate::model::parse_blocks(&r)).unwrap_or_default()
}

/// A shape (`wps:wsp`, `dsp:sp`, `p:sp`-like): geometry, fill, outline and text.
fn parse_shape(sp: &Element, tc: &crate::props::ThemeCtx) -> Member {
    let sppr = sp.elements().find(|e| e.local() == "spPr");
    let geom = sppr.and_then(|s| s.child_local("prstGeom")).and_then(|g| g.attr("prst")).unwrap_or("rect").to_string();
    let no_fill = sppr.is_some_and(|s| s.child_local("noFill").is_some());
    let mut fill = sppr.and_then(|s| s.child_local("solidFill").or_else(|| s.child_local("gradFill").and_then(|g| g.find_local("gs")))).and_then(|f| dml_color(f, tc));
    let ln = sppr.and_then(|s| s.child_local("ln"));
    let mut line = ln.and_then(|ln| {
        if ln.child_local("noFill").is_some() {
            return None;
        }
        let wpt = emu(ln.attr("w")).max(0.75);
        let col = ln.child_local("solidFill").and_then(|f| dml_color(f, tc))?;
        Some((col, wpt))
    });
    // Style references (wps:style, dsp:style) supply defaults.
    if let Some(st) = sp.elements().find(|e| e.local() == "style") {
        if fill.is_none() && !no_fill && !matches!(geom.as_str(), "line" | "straightConnector1") {
            fill = st.child_local("fillRef").and_then(|f| dml_color(f, tc));
        }
        if line.is_none() && ln.is_none_or(|l| l.child_local("noFill").is_none()) {
            line = st.child_local("lnRef").and_then(|f| dml_color(f, tc)).map(|c| (c, ln.map(|l| emu(l.attr("w"))).filter(|w| *w > 0.0).unwrap_or(1.0)));
        }
    }
    let arrows = (
        ln.and_then(|l| l.child_local("headEnd")).is_some_and(|h| h.attr("type").is_some_and(|t| t != "none")),
        ln.and_then(|l| l.child_local("tailEnd")).is_some_and(|h| h.attr("type").is_some_and(|t| t != "none")),
    );
    let text = if let Some(c) = sp.find_local("txbxContent") {
        crate::model::parse_blocks(c)
    } else if let Some(tb) = sp.elements().find(|e| e.local() == "txBody") {
        dml_paragraphs(tb, tc)
    } else {
        Vec::new()
    };
    let body = sp.elements().find(|e| e.local() == "bodyPr").or_else(|| sp.find_local("bodyPr"));
    let ins = |n: &str, d: f32| body.and_then(|b| b.attr(n)).map(|v| emu(Some(v))).unwrap_or(d);
    let insets = [ins("lIns", 7.2), ins("tIns", 3.6), ins("rIns", 7.2), ins("bIns", 3.6)];
    let v_anchor = body.and_then(|b| b.attr("anchor")).unwrap_or("t").to_string();
    let warp = body.and_then(|b| b.child_local("prstTxWarp")).and_then(|w| w.attr("prst")).unwrap_or("").to_string();
    let xf = xfrm(sppr.and_then(|s| s.child_local("xfrm")));
    let (rect, rot, flip) = xf.map(|x| (Some(x.0), x.1, x.2)).unwrap_or((None, 0.0, (false, false)));
    (DrawKind::Shape { fill, line, text, insets, geom, v_anchor, arrows, warp }, rect, rot, flip)
}

/// A picture element (`pic:pic`) as an image.
fn parse_pic(p: &Element, ctx: &super::Ctx, story_part: &str) -> Member {
    let kind = match p.find_local("blip").and_then(|b| b.attr("r:embed").or_else(|| b.attr_local("embed"))).and_then(|rid| ctx.doc.image_for(story_part, rid)) {
        Some((key, data)) => {
            let mut crop = [0.0; 4];
            if let Some(sr) = p.find_local("srcRect") {
                let f = |n: &str| sr.attr(n).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / 100000.0;
                crop = [f("l"), f("t"), f("r"), f("b")];
            }
            DrawKind::Image { key, data, crop }
        }
        None => DrawKind::Placeholder("Linked picture".into()),
    };
    let xf = xfrm(p.elements().find(|e| e.local() == "spPr").and_then(|s| s.child_local("xfrm")));
    let (rect, rot, flip) = xf.map(|x| (Some(x.0), x.1, x.2)).unwrap_or((None, 0.0, (false, false)));
    (kind, rect, rot, flip)
}

/// The members of a group (`wpg:wgp`, `wpg:grpSp`, `dsp:spTree`), positioned in a box
/// `w` x `h`; child coordinates are mapped from the group's child space.
fn parse_group(g: &Element, w: f32, h: f32, ctx: &super::Ctx, story_part: &str) -> Vec<(DrawingObj, f32, f32)> {
    let tc = ctx.doc.theme_ctx();
    let gx = xfrm(g.elements().find(|e| matches!(e.local(), "grpSpPr")).and_then(|s| s.child_local("xfrm")));
    // Child space: chOff/chExt of the group, else the members' own extents.
    let (cx0, cy0, cw, ch) = match gx.and_then(|x| x.3) {
        Some(c) if c.2 > 0.0 && c.3 > 0.0 => c,
        _ => (0.0, 0.0, w, h),
    };
    let (kx, ky) = (w / cw.max(0.01), h / ch.max(0.01));
    let mut out = Vec::new();
    for c in g.elements() {
        let parsed = match c.local() {
            "wsp" | "sp" | "cxnSp" => {
                let (k, rect, rot, flip) = parse_shape(c, &tc);
                rect.map(|r| (k, r, rot, flip))
            }
            "pic" => {
                let (k, rect, rot, flip) = parse_pic(c, ctx, story_part);
                rect.map(|r| (k, r, rot, flip))
            }
            "grpSp" => {
                let x = xfrm(c.child_local("grpSpPr").and_then(|s| s.child_local("xfrm")));
                x.map(|x| {
                    let r = x.0;
                    (DrawKind::Group(parse_group(c, r.2 * kx, r.3 * ky, ctx, story_part)), r, x.1, x.2)
                })
            }
            _ => None,
        };
        if let Some((kind, r, rot, flip)) = parsed {
            let mut o = DrawingObj::new(r.2 * kx, r.3 * ky, kind);
            o.rot = rot;
            o.flip = flip;
            out.push((o, (r.0 - cx0) * kx, (r.1 - cy0) * ky));
        }
    }
    out
}

/// SmartArt: Word keeps a ready-made drawing of the diagram (`dsp:drawing`) next to its data.
fn smartart_drawing(gd: &Element, w: f32, h: f32, ctx: &super::Ctx, story_part: &str) -> Option<DrawKind> {
    let rel = gd.find_local("relIds")?;
    let dm = rel.attr("r:dm").or_else(|| rel.attr_local("dm"))?;
    let data_part = ctx.doc.rel_target(story_part, dm)?;
    let data = ctx.doc.package.get_xml(&data_part)?;
    let ext = data.root.find_local("dataModelExt")?;
    let drawing_rid = ext.attr("relId")?;
    let path = ctx.doc.rel_target(story_part, drawing_rid)?;
    let d = ctx.doc.package.get_xml(&path)?;
    let tree = d.root.find_local("spTree")?;
    Some(DrawKind::Group(parse_group(tree, w, h, ctx, story_part)))
}

pub fn parse_drawing(drawing: &Element, ctx: &super::Ctx, story_part: &str) -> Option<DrawingObj> {
    let container = drawing.elements().find(|e| e.local() == "inline" || e.local() == "anchor")?;
    let extent = container.child_local("extent")?;
    let w = emu(extent.attr("cx"));
    let h = emu(extent.attr("cy"));
    let tc = ctx.doc.theme_ctx();
    let graphic_data = container.find_local("graphicData");
    let uri = graphic_data.and_then(|g| g.attr("uri")).unwrap_or("");
    let mut rot = 0.0;
    let mut flip = (false, false);
    let kind = if let Some(pic) = graphic_data.and_then(|g| g.child_local("pic")) {
        let (k, _, r, f) = parse_pic(pic, ctx, story_part);
        rot = r;
        flip = f;
        k
    } else if uri.ends_with("wordprocessingShape") {
        let wsp = graphic_data.and_then(|g| g.child_local("wsp"))?;
        let (k, _, r, f) = parse_shape(wsp, &tc);
        rot = r;
        flip = f;
        k
    } else if uri.ends_with("wordprocessingGroup") || uri.contains("wordprocessingCanvas") {
        let g = graphic_data.and_then(|g| g.elements().next())?;
        if let Some(x) = xfrm(g.child_local("grpSpPr").and_then(|s| s.child_local("xfrm"))) {
            rot = x.1;
            flip = x.2;
        }
        DrawKind::Group(parse_group(g, w, h, ctx, story_part))
    } else if uri.contains("chart") {
        let rid = graphic_data.and_then(|g| g.child_local("chart")).and_then(|c| c.attr("r:id").or_else(|| c.attr_local("id")));
        match rid.and_then(|r| ctx.doc.rel_target(story_part, r)).and_then(|p| ctx.doc.package.get_xml(&p)).and_then(|x| crate::charts::Chart::parse(&x.root, &tc)) {
            Some(c) => DrawKind::Chart(Arc::new(c)),
            None => DrawKind::Placeholder("Chart".into()),
        }
    } else if uri.contains("diagram") {
        graphic_data.and_then(|g| smartart_drawing(g, w, h, ctx, story_part)).unwrap_or_else(|| DrawKind::Placeholder("SmartArt".into()))
    } else if let Some(blip) = container.find_local("blip") {
        let rid = blip.attr("r:embed").or_else(|| blip.attr_local("embed")).unwrap_or("");
        match ctx.doc.image_for(story_part, rid) {
            Some((key, data)) => DrawKind::Image { key, data, crop: [0.0; 4] },
            None => DrawKind::Placeholder("Linked picture".into()),
        }
    } else {
        DrawKind::Placeholder("Object".into())
    };
    let doc_pr = container.child_local("docPr");
    let anchor = if container.local() == "anchor" {
        let ph = container.child_local("positionH");
        let pv = container.child_local("positionV");
        let off = |p: Option<&Element>| p.and_then(|p| p.child_local("posOffset")).map(|o| emu(Some(o.text().trim()))).unwrap_or(0.0);
        let align = |p: Option<&Element>| p.and_then(|p| p.child_local("align")).map(|a| a.text().trim().to_string());
        let wrap_el = container.elements().find(|e| e.local().starts_with("wrap"));
        let wrap = wrap_el.map(|e| e.local().to_string()).unwrap_or_else(|| "wrapNone".into());
        let dist = |n: &str| emu(container.attr(n));
        Some(Anchor {
            h_rel: ph.and_then(|p| p.attr("relativeFrom")).unwrap_or("column").to_string(),
            h_off: off(ph),
            h_align: align(ph),
            v_rel: pv.and_then(|p| p.attr("relativeFrom")).unwrap_or("paragraph").to_string(),
            v_off: off(pv),
            v_align: align(pv),
            wrap_side: wrap_el.and_then(|e| e.attr("wrapText")).unwrap_or("bothSides").to_string(),
            wrap,
            behind: container.attr("behindDoc").is_some_and(|v| v == "1" || v == "true"),
            dist: [dist("distT"), dist("distB"), dist("distL"), dist("distR")],
            z: container.attr("relativeHeight").and_then(|v| v.parse().ok()).unwrap_or(0),
        })
    } else {
        None
    };
    let mut o = DrawingObj::new(w, h, kind);
    o.anchor = anchor;
    o.rot = rot;
    o.flip = flip;
    o.name = doc_pr.and_then(|d| d.attr("name")).unwrap_or("").to_string();
    o.hidden = doc_pr.is_some_and(|d| d.attr("hidden").is_some_and(|v| v == "1" || v == "true"));
    // Equations stored as drawings don't exist; but a VML-less OLE equation shows its picture.
    Some(o)
}

/// mc:AlternateContent → the w:drawing inside the first Choice, if any.
pub fn alternate_drawing(alt: &Element) -> Option<&Element> {
    for c in alt.elements() {
        if c.local() == "Choice"
            && let Some(d) = c.elements().find(|e| e.name == "w:drawing")
        {
            return Some(d);
        }
    }
    None
}

/// A VML length (`12pt`, `1in`, `2cm`, `5mm`, `30px`; bare numbers are pixels).
fn vml_len(v: &str) -> f32 {
    let v = v.trim();
    let num = |n: &str| n.trim().parse::<f32>().unwrap_or(0.0);
    if let Some(n) = v.strip_suffix("pt") {
        num(n)
    } else if let Some(n) = v.strip_suffix("in") {
        num(n) * 72.0
    } else if let Some(n) = v.strip_suffix("cm") {
        num(n) * 72.0 / 2.54
    } else if let Some(n) = v.strip_suffix("mm") {
        num(n) * 72.0 / 25.4
    } else if let Some(n) = v.strip_suffix("px") {
        num(n) * 0.75
    } else {
        num(v) * 0.75
    }
}

/// A VML colour: `#RRGGBB`, `#RGB` or one of the named colours (with an optional ` [n]` suffix).
pub fn vml_color(v: &str) -> Option<Color> {
    let v = v.split_whitespace().next()?.trim();
    if let Some(h) = v.strip_prefix('#') {
        if h.len() == 3 {
            let e: String = h.chars().flat_map(|c| [c, c]).collect();
            return Color::from_hex(&e);
        }
        return Color::from_hex(h);
    }
    Some(match v.to_ascii_lowercase().as_str() {
        "black" => Color::BLACK,
        "white" => Color::WHITE,
        "silver" => Color(0xC0, 0xC0, 0xC0),
        "gray" | "grey" => Color(0x80, 0x80, 0x80),
        "red" => Color(0xFF, 0, 0),
        "maroon" => Color(0x80, 0, 0),
        "yellow" => Color(0xFF, 0xFF, 0),
        "olive" => Color(0x80, 0x80, 0),
        "lime" => Color(0, 0xFF, 0),
        "green" => Color(0, 0x80, 0),
        "aqua" => Color(0, 0xFF, 0xFF),
        "teal" => Color(0, 0x80, 0x80),
        "blue" => Color(0, 0, 0xFF),
        "navy" => Color(0, 0, 0x80),
        "fuchsia" => Color(0xFF, 0, 0xFF),
        "purple" => Color(0x80, 0, 0x80),
        _ => return None,
    })
}

/// A CSS-like `k:v;k:v` style attribute.
fn style_map(style: &str) -> std::collections::HashMap<String, String> {
    style
        .split(';')
        .filter_map(|kv| {
            let (k, v) = kv.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().trim_matches('"').trim_matches('\'').to_string()))
        })
        .collect()
}

/// A washed-out copy of a picture (Word's "Washout" colour for picture watermarks:
/// `gain`/`blacklevel` on `v:imagedata`), cached per image.
fn washout(key: &str, data: &Arc<Vec<u8>>) -> Arc<Vec<u8>> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(d) = cache.lock().ok().and_then(|c| c.get(key).cloned()) {
        return d;
    }
    let out = image::load_from_memory(data)
        .ok()
        .and_then(|img| {
            let mut rgba = img.to_rgba8();
            for p in rgba.pixels_mut() {
                for c in 0..3 {
                    // Word's washout: 85% brightness, 15% contrast.
                    p[c] = (255.0 - (255.0 - p[c] as f32) * 0.15) as u8;
                }
            }
            let mut buf = std::io::Cursor::new(Vec::new());
            rgba.write_to(&mut buf, image::ImageFormat::Png).ok()?;
            Some(Arc::new(buf.into_inner()))
        })
        .unwrap_or_else(|| data.clone());
    if let Ok(mut c) = cache.lock() {
        c.insert(key.to_string(), out.clone());
    }
    out
}

/// Legacy VML shape (w:pict / w:object): pictures (`v:imagedata`) and text paths
/// (`v:textpath`, e.g. watermarks), inline or absolutely positioned.
pub fn parse_vml(pict: &Element, ctx: &super::Ctx, story_part: &str) -> Option<DrawingObj> {
    let shape = pict.elements().find(|e| matches!(e.local(), "shape" | "rect" | "roundrect" | "oval"))?;
    let st = style_map(shape.attr("style").unwrap_or(""));
    let len = |k: &str| st.get(k).map(|v| vml_len(v)).unwrap_or(0.0);
    let (w, h) = (len("width"), len("height"));
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let kind = if let Some(tp) = shape.child_local("textpath") {
        let text = tp.attr("string").unwrap_or("").to_string();
        if text.trim().is_empty() {
            return None;
        }
        let ts = style_map(tp.attr("style").unwrap_or(""));
        let family = ts.get("font-family").cloned().unwrap_or_else(|| "Arial".into());
        let filled = shape.attr("filled").is_none_or(|v| !matches!(v, "f" | "false"));
        let fill_el = shape.child_local("fill");
        let alpha = fill_el.and_then(|f| f.attr("opacity")).map(|o| if let Some(f) = o.strip_suffix('f') { f.parse::<f32>().unwrap_or(65536.0) / 65536.0 } else { o.parse::<f32>().unwrap_or(1.0) }).unwrap_or(1.0);
        let color = shape.attr("fillcolor").and_then(vml_color).unwrap_or(Color::WHITE);
        if !filled {
            return None;
        }
        DrawKind::TextArt {
            text,
            family,
            bold: ts.get("font-weight").is_some_and(|v| v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600)),
            italic: ts.get("font-style").is_some_and(|v| v == "italic"),
            color,
            alpha,
            rotation: st.get("rotation").and_then(|v| v.trim_end_matches("fd").parse::<f32>().ok()).unwrap_or(0.0),
        }
    } else {
        let img = shape.find_local("imagedata")?;
        let rid = img.attr("r:id").or_else(|| img.attr_local("id"))?;
        let (key, data) = ctx.doc.image_for(story_part, rid)?;
        if img.attr("gain").is_some() || img.attr("blacklevel").is_some() {
            let wkey = format!("{key}#washout");
            let data = washout(&wkey, &data);
            DrawKind::Image { key: wkey, data, crop: [0.0; 4] }
        } else {
            DrawKind::Image { key, data, crop: [0.0; 4] }
        }
    };
    let anchor = (st.get("position").map(String::as_str) == Some("absolute")).then(|| {
        let rel = |k: &str, d: &str| -> String {
            match st.get(k).map(String::as_str).unwrap_or(d) {
                "page" => "page",
                "margin" => "margin",
                "line" => "line",
                "char" => "character",
                _ if k.contains("horizontal") => "column",
                _ => "paragraph",
            }
            .to_string()
        };
        let align = |k: &str| st.get(k).filter(|v| v.as_str() != "absolute").cloned();
        Anchor {
            h_rel: rel("mso-position-horizontal-relative", "text"),
            h_off: len("margin-left") + len("left"),
            h_align: align("mso-position-horizontal"),
            v_rel: rel("mso-position-vertical-relative", "text"),
            v_off: len("margin-top") + len("top"),
            v_align: align("mso-position-vertical"),
            wrap: "wrapNone".into(),
            wrap_side: "bothSides".into(),
            behind: st.get("z-index").and_then(|z| z.parse::<i64>().ok()).is_some_and(|z| z < 0),
            dist: [0.0; 4],
            z: st.get("z-index").and_then(|z| z.parse::<i64>().ok()).map(|z| z.unsigned_abs() as u32).unwrap_or(0),
        }
    });
    let mut o = DrawingObj::new(w, h, kind);
    o.anchor = anchor;
    Some(o)
}
