//! Page and Design features: page borders, line numbers, hyphenation, watermarks,
//! cover pages, drop caps and the document theme (colours, fonts, effects) with
//! paragraph-spacing presets.
//!
//! Everything is written the way Word writes it, so the result opens unchanged in
//! Word and LibreOffice: `w:pgBorders` / `w:lnNumType` in the section, settings
//! flags, a VML text path in a "Watermarks" gallery block in the headers, a
//! "Cover Pages" gallery block at the start of the body, `w:framePr/@w:dropCap`
//! paragraphs, and edits to the theme part and to `w:docDefaults`.

use crate::document::Document;
use crate::fonts::FontDb;
use crate::model::{self, Block, Paragraph};
use crate::opc;
use crate::props::{PPR_ORDER, RPR_ORDER, SECTPR_ORDER, SETTINGS_ORDER};
use crate::xml::{self, Element, Node};

fn el(name: &str) -> Element {
    Element::new(name)
}

fn parse(x: &str) -> Element {
    xml::parse_str(x).expect("built-in XML").root
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    xml::escape_attr(s, &mut o);
    o
}

// ---------------------------------------------------------------------------
// Page borders

/// A box page border (the same line on all four sides).
#[derive(Clone, Debug, PartialEq)]
pub struct PageBorder {
    /// single, double, dotted, dashed, dashSmallGap, dotDash, triple, thickThinSmallGap, thinThickSmallGap…
    pub style: String,
    /// Line width in eighths of a point.
    pub sz: u32,
    /// `RRGGBB` or `auto`.
    pub color: String,
    /// Spacing measured from the page edge (else from the text).
    pub from_page: bool,
    /// Spacing in points: top, left, bottom, right.
    pub space: [u32; 4],
    pub shadow: bool,
}

impl Default for PageBorder {
    fn default() -> Self {
        PageBorder { style: "single".into(), sz: 4, color: "auto".into(), from_page: true, space: [24; 4], shadow: false }
    }
}

/// Which pages a page border applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyTo {
    Document,
    Section,
    SectionFirstPage,
    SectionNotFirstPage,
}

impl PageBorder {
    fn element(&self, display: &str) -> Element {
        let mut pb = el("w:pgBorders");
        if self.from_page {
            pb.set_attr("w:offsetFrom", "page");
        }
        if display != "allPages" {
            pb.set_attr("w:display", display);
        }
        for (i, side) in ["w:top", "w:left", "w:bottom", "w:right"].iter().enumerate() {
            // The spacing attribute is in points (0–31).
            let mut s = el(side)
                .with_attr("w:val", self.style.as_str())
                .with_attr("w:sz", self.sz.to_string())
                .with_attr("w:space", self.space[i].min(31).to_string())
                .with_attr("w:color", self.color.as_str());
            if self.shadow {
                s.set_attr("w:shadow", "1");
            }
            pb.children.push(Node::Element(s));
        }
        pb
    }

    /// The border a section has now (its top side), if any.
    pub fn of(sect: &Element) -> Option<(PageBorder, String)> {
        let pb = sect.child("w:pgBorders")?;
        let side = |n: &str| pb.child(n);
        let top = side("w:top").or_else(|| pb.elements().next())?;
        let val = top.attr("w:val").unwrap_or("none");
        if matches!(val, "none" | "nil") {
            return None;
        }
        let sp = |n: &str| side(n).and_then(|e| e.attr("w:space")).and_then(|v| v.parse().ok()).unwrap_or(0);
        Some((
            PageBorder {
                style: val.to_string(),
                sz: top.attr("w:sz").and_then(|v| v.parse().ok()).unwrap_or(4),
                color: top.attr("w:color").unwrap_or("auto").to_string(),
                from_page: pb.attr("w:offsetFrom") == Some("page"),
                space: [sp("w:top"), sp("w:left"), sp("w:bottom"), sp("w:right")],
                shadow: top.attr("w:shadow").is_some_and(|v| matches!(v, "1" | "true" | "on")),
            },
            pb.attr("w:display").unwrap_or("allPages").to_string(),
        ))
    }
}

impl Document {
    /// Set (or with `None` remove) the page border of the section holding body block
    /// `block`, or of every section.
    pub fn set_page_border(&mut self, block: usize, border: Option<&PageBorder>, apply: ApplyTo) {
        let display = match apply {
            ApplyTo::SectionFirstPage => "firstPage",
            ApplyTo::SectionNotFirstPage => "notFirstPage",
            _ => "allPages",
        };
        let set = |sp: &mut Element| match border {
            Some(b) => sp.set_child(b.element(display), SECTPR_ORDER),
            None => sp.remove_child("w:pgBorders"),
        };
        if apply == ApplyTo::Document {
            for sp in self.sectprs_mut() {
                set(sp);
            }
        } else {
            set(self.sectpr_for_block_mut(block));
        }
    }

    /// Line numbering of the section holding `block`: `None` turns it off, otherwise
    /// `continuous`, `newPage` or `newSection`.
    pub fn set_line_numbers(&mut self, block: usize, restart: Option<&str>) {
        let sp = self.sectpr_for_block_mut(block);
        match restart {
            None => sp.remove_child("w:lnNumType"),
            Some(r) => {
                let mut e = el("w:lnNumType").with_attr("w:countBy", "1");
                if r != "newPage" {
                    e.set_attr("w:restart", r);
                }
                sp.set_child(e, SECTPR_ORDER);
            }
        }
    }

    /// The line-numbering restart mode of the section holding `block`.
    pub fn line_numbers(&self, block: usize) -> Option<String> {
        let sections = self.sections();
        let s = sections.iter().find(|(end, _)| *end >= block).or(sections.last())?;
        s.1.line_numbers.as_ref().map(|l| l.restart.clone())
    }

    /// Turn automatic hyphenation on or off (`w:autoHyphenation` in the settings).
    pub fn set_auto_hyphenation(&mut self, on: bool) {
        let mut root = self.aux_root(opc::REL_SETTINGS);
        if on {
            root.set_child(el("w:autoHyphenation"), SETTINGS_ORDER);
        } else {
            root.remove_child("w:autoHyphenation");
        }
        self.set_aux_root(opc::REL_SETTINGS, &root);
    }
}

// ---------------------------------------------------------------------------
// Watermarks

/// A watermark as set in the Watermark dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum Watermark {
    Text {
        text: String,
        font: String,
        /// Font size in points; `None` = auto (as large as fits).
        size: Option<f32>,
        /// `RRGGBB`.
        color: String,
        semitransparent: bool,
        diagonal: bool,
    },
    Picture {
        bytes: Vec<u8>,
        ext: String,
        /// Scale factor; `None` = auto (fit the text area).
        scale: Option<f32>,
        washout: bool,
    },
}

/// Built-in text watermarks (gallery): (group, text, diagonal).
pub const WATERMARK_PRESETS: &[(&str, &str, bool)] = &[
    ("Confidential", "CONFIDENTIAL", true),
    ("Confidential", "CONFIDENTIAL", false),
    ("Confidential", "DO NOT COPY", true),
    ("Confidential", "DO NOT COPY", false),
    ("Disclaimers", "DRAFT", true),
    ("Disclaimers", "DRAFT", false),
    ("Disclaimers", "SAMPLE", true),
    ("Disclaimers", "SAMPLE", false),
    ("Urgent", "ASAP", true),
    ("Urgent", "ASAP", false),
    ("Urgent", "URGENT", true),
    ("Urgent", "URGENT", false),
];

const TEXT_SHAPETYPE: &str = r##"<v:shapetype id="_x0000_t136" coordsize="21600,21600" o:spt="136" adj="10800" path="m@7,l@8,m@5,21600l@6,21600e"><v:formulas><v:f eqn="sum #0 0 10800"/><v:f eqn="prod #0 2 1"/><v:f eqn="sum 21600 0 @1"/><v:f eqn="sum 0 0 @2"/><v:f eqn="sum 21600 0 @3"/><v:f eqn="if @0 @3 0"/><v:f eqn="if @0 21600 @1"/><v:f eqn="if @0 0 @2"/><v:f eqn="if @0 @4 21600"/><v:f eqn="mid @5 @6"/><v:f eqn="mid @8 @5"/><v:f eqn="mid @7 @8"/><v:f eqn="mid @6 @7"/><v:f eqn="sum @6 0 @5"/></v:formulas><v:path textpathok="t" o:connecttype="custom" o:connectlocs="@9,0;@10,10800;@11,21600;@12,10800" o:connectangles="270,180,90,0"/><v:textpath on="t" fitshape="t"/><v:handles><v:h position="#0,bottomRight" xrange="6629,14971"/></v:handles><o:lock v:ext="edit" text="t" shapetype="t"/></v:shapetype>"##;

const PICTURE_SHAPETYPE: &str = r##"<v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" o:preferrelative="t" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"><v:stroke joinstyle="miter"/><v:formulas><v:f eqn="if lineDrawn pixelLineWidth 0"/><v:f eqn="sum @0 1 0"/><v:f eqn="sum 0 0 @1"/><v:f eqn="prod @2 1 2"/><v:f eqn="prod @3 21600 pixelWidth"/><v:f eqn="prod @3 21600 pixelHeight"/><v:f eqn="sum @0 0 1"/><v:f eqn="prod @6 1 2"/><v:f eqn="prod @7 21600 pixelWidth"/><v:f eqn="sum @8 21600 0"/><v:f eqn="prod @7 21600 pixelHeight"/><v:f eqn="sum @10 21600 0"/></v:formulas><v:path o:extrusionok="f" gradientshapeok="t" o:connecttype="rect"/><o:lock v:ext="edit" aspectratio="t"/></v:shapetype>"##;

const VML_NS: [(&str, &str); 4] = [
    ("xmlns:v", "urn:schemas-microsoft-com:vml"),
    ("xmlns:o", "urn:schemas-microsoft-com:office:office"),
    ("xmlns:w10", "urn:schemas-microsoft-com:office:word"),
    ("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"),
];

/// Is this header block (or run) a watermark?
fn is_watermark_xml(x: &str) -> bool {
    x.contains("PowerPlusWaterMarkObject") || x.contains("WordPictureWatermark") || x.contains(r#"w:docPartGallery w:val="Watermarks""#)
}

/// Text width and height (ascent + descent) at 1pt.
fn text_extent(fonts: &FontDb, family: &str, text: &str) -> (f32, f32) {
    let fm = fonts.resolve(family, false, false);
    let f = &fm.font;
    let w: f32 = text.chars().map(|c| f.glyph(c).1 / f.upm).sum();
    (w.max(0.1), (f.ascent(1.0) + f.descent(1.0)).max(0.1))
}

impl Document {
    /// The text-area size (width, height) of the last section, in points.
    fn text_area(&self) -> (f32, f32) {
        let sections = self.sections();
        let s = &sections.last().expect("final section").1;
        (s.page_w - s.margin_left - s.margin_right - s.gutter, s.page_h - s.margin_top - s.margin_bottom)
    }

    /// Every header of every section, creating a default header when there is none.
    fn all_headers(&mut self) -> Vec<String> {
        let mut rids = self.hf_rids(false);
        if rids.is_empty() {
            rids.push(self.create_hf(false));
        }
        rids
    }

    /// Put a watermark on every page (replacing any existing one), or remove it with `None`.
    pub fn set_watermark(&mut self, wm: Option<&Watermark>, fonts: &FontDb) {
        self.remove_watermark();
        let Some(wm) = wm else { return };
        let (aw, ah) = self.text_area();
        let rids = self.all_headers();
        for (n, rid) in rids.iter().enumerate() {
            let part = self.header_footers[rid].part.clone();
            let spid = 2049 + n;
            let shape = match wm {
                Watermark::Text { text, font, size, color, semitransparent, diagonal } => {
                    let (tw, th) = text_extent(fonts, font, text);
                    let ratio = th / tw;
                    let w = match size {
                        Some(s) => tw * s,
                        None if *diagonal => {
                            // The rotated box must fit the text area: (w + h) / √2 ≤ min side.
                            aw.min(ah) * std::f32::consts::SQRT_2 / (1.0 + ratio) * 0.98
                        }
                        None => aw * 0.98,
                    };
                    let h = w * ratio;
                    let rot = if *diagonal { "rotation:315;" } else { "" };
                    let opacity = if *semitransparent { r#"<v:fill opacity=".5"/>"# } else { "" };
                    format!(
                        r##"{TEXT_SHAPETYPE}<v:shape id="PowerPlusWaterMarkObject{n}" o:spid="_x0000_s{spid}" type="#_x0000_t136" style="position:absolute;margin-left:0;margin-top:0;width:{w:.2}pt;height:{h:.2}pt;{rot}z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" o:allowincell="f" fillcolor="#{color}" stroked="f">{opacity}<v:textpath style="font-family:&quot;{font}&quot;;font-size:1pt" string="{text}"/><w10:wrap anchorx="margin" anchory="margin"/></v:shape>"##,
                        color = esc(color),
                        font = esc(font),
                        text = esc(text),
                    )
                }
                Watermark::Picture { bytes, ext, scale, washout } => {
                    let (iw, ih) = image::load_from_memory(bytes).map(|i| (i.width() as f32 * 0.75, i.height() as f32 * 0.75)).unwrap_or((200.0, 200.0));
                    let k = scale.unwrap_or_else(|| (aw / iw).min(ah / ih));
                    let (w, h) = (iw * k, ih * k);
                    let rid_img = self.add_header_image(&part, bytes, ext);
                    let wash = if *washout { r#" gain="19661f" blacklevel="22938f""# } else { "" };
                    format!(
                        r##"{PICTURE_SHAPETYPE}<v:shape id="WordPictureWatermark{n}" o:spid="_x0000_s{spid}" type="#_x0000_t75" style="position:absolute;margin-left:0;margin-top:0;width:{w:.2}pt;height:{h:.2}pt;z-index:-251655168;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" o:allowincell="f"><v:imagedata r:id="{rid_img}" o:title=""{wash}/><w10:wrap anchorx="margin" anchory="margin"/></v:shape>"##
                    )
                }
            };
            let ns: String = VML_NS.iter().map(|(k, v)| format!(r#" {k}="{v}""#)).collect();
            let block_xml = format!(
                r#"<w:sdt xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"{ns}><w:sdtPr><w:id w:val="{id}"/><w:docPartObj><w:docPartGallery w:val="Watermarks"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr><w:r><w:rPr><w:noProof/></w:rPr><w:pict>{shape}</w:pict></w:r></w:p></w:sdtContent></w:sdt>"#,
                id = -1_000_000 - n as i64,
            );
            let mut e = parse(&block_xml);
            for (k, _) in VML_NS {
                e.remove_attr(k);
            }
            e.remove_attr("xmlns:w");
            let hf = self.header_footers.get_mut(rid).expect("header exists");
            for (k, v) in VML_NS {
                if hf.shell.attr(k).is_none() {
                    hf.shell.set_attr(k, v);
                }
            }
            // A header that is just one empty paragraph keeps it (the watermark goes first).
            hf.blocks.insert(0, model::parse_block(&e));
            hf.dirty = true;
        }
    }

    /// Store a picture for a header part; returns the header's relationship id to it.
    fn add_header_image(&mut self, part: &str, bytes: &[u8], ext: &str) -> String {
        let ext = ext.to_ascii_lowercase();
        let ct = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => "image/png",
        };
        let path = self.package.unique_part_name("word/media", "image", &ext);
        self.package.set(&path, bytes.to_vec());
        self.package.ensure_default_content_type(&ext, ct);
        let rid = self.package.add_rel(part, opc::REL_IMAGE, path.trim_start_matches("word/"), false);
        self.rel_targets.insert((part.to_string(), rid.clone()), (path.clone(), false));
        self.images.insert(path, std::sync::Arc::new(bytes.to_vec()));
        rid
    }

    /// Remove watermarks from every header. Returns true if there was one.
    pub fn remove_watermark(&mut self) -> bool {
        let mut found = false;
        for hf in self.header_footers.values_mut() {
            let mut changed = false;
            let mut blocks = Vec::with_capacity(hf.blocks.len());
            for b in std::mem::take(&mut hf.blocks) {
                let x = model::block_to_xml(&b).to_xml();
                if !is_watermark_xml(&x) {
                    blocks.push(b);
                    continue;
                }
                changed = true;
                // A watermark run inside a header paragraph with other content: drop just the run.
                if let Block::Paragraph(p) = &b
                    && !p.plain_text().trim().is_empty()
                {
                    let mut e = model::block_to_xml(&b);
                    e.children.retain(|n| !matches!(n, Node::Element(r) if r.name == "w:r" && is_watermark_xml(&r.to_xml())));
                    blocks.push(model::parse_block(&e));
                }
            }
            if changed {
                if blocks.is_empty() {
                    blocks.push(Block::Paragraph(Paragraph::new()));
                }
                hf.dirty = true;
                found = true;
            }
            hf.blocks = blocks;
        }
        found
    }

    /// The current text watermark's text, if any (for the dialog).
    pub fn watermark_text(&self) -> Option<String> {
        for hf in self.header_footers.values() {
            for b in &hf.blocks {
                let e = model::block_to_xml(b);
                if !is_watermark_xml(&e.to_xml()) {
                    continue;
                }
                let mut tps = Vec::new();
                e.find_all_local("textpath", &mut tps);
                if let Some(t) = tps.iter().find_map(|t| t.attr("string")) {
                    return Some(t.to_string());
                }
                return Some(String::new());
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Cover pages

/// Built-in cover page designs: (id, name).
pub const COVER_PAGES: &[(&str, &str)] = &[
    ("classic", "Classic"),
    ("band", "Bold Band"),
    ("sidebar", "Sidebar"),
    ("minimal", "Minimal"),
    ("frame", "Frame"),
    ("shaded", "Shaded"),
];

/// A one-cell, full-width table `height` twips high with the given cell shading.
fn band_table(shd: &str, height: u32, inner: &str) -> String {
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="432" w:type="dxa"/><w:right w:w="432" w:type="dxa"/></w:tblCellMar><w:tblLook w:val="04A0" w:firstRow="0" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="1" w:noVBand="1"/></w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val="{height}" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="pct"/>{shd}<w:vAlign w:val="center"/></w:tcPr>{inner}</w:tc></w:tr></w:tbl>"#
    )
}

fn cover_xml(id: &str) -> String {
    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
    let accent = r#"w:color="156082" w:themeColor="accent1""#;
    // Run colours (w:val); `accent`/`dark` above are for border attributes (w:color).
    let acc_c = r#"<w:color w:val="156082" w:themeColor="accent1"/>"#;
    let dark_c = r#"<w:color w:val="0E2841" w:themeColor="text2"/>"#;
    let major = r#"<w:rFonts w:asciiTheme="majorHAnsi" w:hAnsiTheme="majorHAnsi" w:eastAsiaTheme="majorEastAsia" w:cstheme="majorBidi"/>"#;
    // One paragraph: pPr inner XML, run rPr inner XML, text.
    let p = |ppr: &str, rpr: &str, t: &str| format!(r#"<w:p><w:pPr>{ppr}</w:pPr><w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{t}</w:t></w:r></w:p>"#);
    let sz = |pt: u32| format!(r#"<w:sz w:val="{0}"/><w:szCs w:val="{0}"/>"#, pt * 2);
    let sp = |before: u32, after: u32| format!(r#"<w:spacing w:before="{before}" w:after="{after}" w:line="240" w:lineRule="auto"/>"#);
    let title = "[Document title]";
    let subtitle = "[Document subtitle]";
    let author = "[Author name]";
    let date = "[Date]";
    let body = match id {
        "band" => {
            let white = r#"<w:color w:val="FFFFFF" w:themeColor="background1"/>"#;
            format!(
                "{}{}{}{}",
                p(&sp(2880, 0), "", ""),
                band_table(
                    r#"<w:shd w:val="clear" w:color="auto" w:fill="156082" w:themeFill="accent1"/>"#,
                    4320,
                    &format!("{}{}", p(&sp(0, 120), &format!("{major}{white}{}", sz(44)), title), p(&sp(0, 0), &format!("{white}{}", sz(18)), subtitle))
                ),
                p(&sp(4320, 0), &format!("<w:b/>{}", sz(14)), author),
                p(&sp(0, 0), &format!("{dark_c}{}", sz(12)), date),
            )
        }
        "sidebar" => {
            let bar = format!(r#"<w:pBdr><w:left w:val="single" w:sz="48" w:space="18" {accent}/></w:pBdr><w:ind w:left="360"/>"#);
            let block = format!(
                r#"<w:p><w:pPr>{bar}{}</w:pPr><w:r><w:rPr>{major}{acc_c}{}</w:rPr><w:t xml:space="preserve">{title}</w:t></w:r><w:r><w:rPr>{dark_c}{}</w:rPr><w:br/><w:t xml:space="preserve">{subtitle}</w:t></w:r></w:p>"#,
                sp(4320, 0),
                sz(48),
                sz(20)
            );
            format!(
                "{}{}{}",
                block,
                p(&format!(r#"<w:ind w:left="360"/>{}"#, sp(5040, 0)), &format!("<w:b/>{}", sz(14)), author),
                p(&format!(r#"<w:ind w:left="360"/>{}"#, sp(0, 0)), &sz(12), date),
            )
        }
        "minimal" => {
            let rule = format!(r#"<w:pBdr><w:top w:val="single" w:sz="8" w:space="12" {accent}/></w:pBdr>"#);
            format!(
                "{}{}{}{}",
                p(&format!(r#"<w:jc w:val="right"/>{}"#, sp(0, 0)), &format!("{dark_c}{}", sz(12)), date),
                p(&format!("{rule}{}", sp(7920, 120)), &format!("{major}{}", sz(40)), title),
                p(&sp(0, 240), &format!("{acc_c}{}", sz(18)), subtitle),
                p(&sp(0, 0), &sz(12), author),
            )
        }
        "frame" => {
            let b = |s: &str| format!(r#"<w:{s} w:val="double" w:sz="6" w:space="24" {accent}/>"#);
            let frame = format!(r#"<w:pBdr>{}{}{}{}</w:pBdr><w:ind w:left="720" w:right="720"/><w:jc w:val="center"/>"#, b("top"), b("left"), b("bottom"), b("right"));
            // Title and subtitle share one framed paragraph (a line break between them).
            let framed = format!(
                r#"<w:p><w:pPr>{frame}{}</w:pPr><w:r><w:rPr>{major}{acc_c}{}</w:rPr><w:t xml:space="preserve">{title}</w:t></w:r><w:r><w:rPr>{dark_c}{}</w:rPr><w:br/><w:t xml:space="preserve">{subtitle}</w:t></w:r></w:p>"#,
                sp(0, 0),
                sz(40),
                sz(18)
            );
            format!(
                "{}{}{}{}",
                p(&sp(3600, 0), "", ""),
                framed,
                p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(4320, 0)), &sz(14), author),
                p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(0, 0)), &sz(12), date),
            )
        }
        "shaded" => format!(
            "{}{}{}{}",
            p(&sp(2880, 0), "", ""),
            band_table(
                r#"<w:shd w:val="clear" w:color="auto" w:fill="C1E4F5" w:themeFill="accent1" w:themeFillTint="33"/>"#,
                3600,
                &format!(
                    "{}{}",
                    p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(0, 120)), &format!("{major}{dark_c}{}", sz(44)), title),
                    p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(0, 0)), &format!("{acc_c}{}", sz(18)), subtitle)
                )
            ),
            p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(5040, 0)), &format!("<w:b/>{}", sz(14)), author),
            p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(0, 0)), &sz(12), date),
        ),
        _ => {
            let rule = format!(r#"<w:pBdr><w:bottom w:val="single" w:sz="12" w:space="8" {accent}/></w:pBdr><w:jc w:val="center"/>"#);
            format!(
                "{}{}{}{}",
                p(&format!("{rule}{}", sp(3600, 240)), &format!("{major}{acc_c}{}", sz(40)), title),
                p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(0, 0)), &format!("{dark_c}{}", sz(18)), subtitle),
                p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(6480, 0)), &format!("<w:b/>{}", sz(14)), author),
                p(&format!(r#"<w:jc w:val="center"/>{}"#, sp(0, 0)), &sz(12), date),
            )
        }
    };
    format!(
        r#"<w:sdt {W}><w:sdtPr><w:id w:val="-2000001"/><w:docPartObj><w:docPartGallery w:val="Cover Pages"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{body}<w:p><w:pPr>{}</w:pPr><w:r><w:br w:type="page"/></w:r></w:p></w:sdtContent></w:sdt>"#,
        sp(0, 0)
    )
}

/// Put the children of every `w:pPr` and `w:rPr` in schema order.
fn schema_order(e: &mut Element) {
    let order = match e.name.as_str() {
        "w:pPr" => Some(PPR_ORDER),
        "w:rPr" => Some(RPR_ORDER),
        _ => None,
    };
    if let Some(order) = order {
        let rank = |n: &Node| match n {
            Node::Element(c) => order.iter().position(|o| *o == c.name).unwrap_or(order.len()),
            _ => order.len(),
        };
        e.children.sort_by_key(rank);
    }
    for c in e.elements_mut() {
        schema_order(c);
    }
}

/// Is this body block a cover page?
pub fn is_cover_page(b: &Block) -> bool {
    match b {
        Block::Sdt { pr, .. } => pr.find_local("docPartGallery").is_some_and(|g| g.attr("w:val") == Some("Cover Pages")),
        _ => false,
    }
}

impl Document {
    /// Insert a cover page at the start of the document, replacing an existing one.
    pub fn insert_cover_page(&mut self, id: &str) {
        self.remove_cover_page();
        let mut e = parse(&cover_xml(id));
        e.remove_attr("xmlns:w");
        schema_order(&mut e);
        self.body.insert(0, model::parse_block(&e));
    }

    /// Remove the cover page. Returns true if there was one.
    pub fn remove_cover_page(&mut self) -> bool {
        let n = self.body.len();
        self.body.retain(|b| !is_cover_page(b));
        self.ensure_nonempty();
        self.body.len() != n
    }

    pub fn has_cover_page(&self) -> bool {
        self.body.iter().any(is_cover_page)
    }
}

// ---------------------------------------------------------------------------
// Drop caps

/// A paragraph's drop cap: (`drop` or `margin`, lines, distance from text in pt).
pub fn drop_cap_of(p: &Paragraph) -> Option<(String, u32, f32)> {
    let f = p.ppr.as_ref()?.child("w:framePr")?;
    let kind = f.attr("w:dropCap")?;
    if kind == "none" {
        return None;
    }
    Some((kind.to_string(), f.attr("w:lines").and_then(|v| v.parse().ok()).unwrap_or(3), crate::props::pt_attr(f, "w:hSpace").unwrap_or(0.0)))
}

/// Strip the drop-cap sizing from a run's properties.
fn unsize(rpr: &mut Element) {
    for n in ["w:sz", "w:szCs", "w:position", "w:kern"] {
        rpr.remove_child(n);
    }
}

impl Document {
    /// Set the drop cap of the top-level body paragraph at `idx` (`None` removes it).
    /// The caret may be in the cap or in the text paragraph. Returns the body index of
    /// the text paragraph afterwards.
    pub fn set_drop_cap(&mut self, idx: usize, kind: Option<&str>, lines: u32, h_space: f32, fonts: &FontDb) -> usize {
        let is_cap = |d: &Document, i: usize| matches!(d.body.get(i), Some(Block::Paragraph(p)) if drop_cap_of(p).is_some());
        // Find the existing cap/text pair.
        let (cap, text) = if is_cap(self, idx) {
            (Some(idx), idx + 1)
        } else if idx > 0 && is_cap(self, idx - 1) {
            (Some(idx - 1), idx)
        } else {
            (None, idx)
        };
        // Remove the existing cap: its runs go back to the start of the text paragraph.
        let text = if let Some(c) = cap {
            if let Block::Paragraph(cp) = self.body.remove(c) {
                let mut runs = cp.inlines;
                for i in runs.iter_mut() {
                    if let model::Inline::Run(r) = i
                        && let Some(rpr) = r.rpr.as_mut()
                    {
                        unsize(rpr);
                    }
                }
                if let Some(Block::Paragraph(tp)) = self.body.get_mut(text - 1) {
                    runs.append(&mut tp.inlines);
                    tp.inlines = runs;
                }
            }
            text - 1
        } else {
            text
        };
        let Some(kind) = kind else { return text };
        let Some(Block::Paragraph(tp)) = self.body.get(text) else { return text };
        let Some(first) = tp.plain_text().chars().next().filter(|c| !c.is_whitespace() && *c != '\u{FFFC}') else { return text };
        // Size: the cap's top lines up with the first line's capitals and its baseline with line `lines`.
        let res = self.resolver();
        let pp = res.para(tp.ppr.as_ref(), None);
        let rpr = tp.rpr_at(0);
        let rp = res.run(&pp.style_id, rpr.as_ref(), None);
        let fm = fonts.resolve(&rp.font_ascii, rp.bold, rp.italic);
        let f = &fm.font;
        let mult = match pp.line {
            crate::props::LineRule::Auto(m) => m,
            _ => 1.0,
        };
        let lh = match pp.line {
            crate::props::LineRule::Exact(v) | crate::props::LineRule::AtLeast(v) => v.max(f.line_height(rp.size)),
            _ => f.line_height(rp.size) * mult,
        };
        let cap_ratio = |f: &crate::fonts::LoadedFont| {
            use ab_glyph::Font as _;
            let g = f.glyph('H').0;
            f.font.outline(g).map(|o| o.bounds.max.y / f.upm).filter(|v| *v > 0.3).unwrap_or(0.7)
        };
        let span = (lines.max(1) - 1) as f32 * lh + cap_ratio(f) * rp.size;
        let size = (span / cap_ratio(f)).clamp(8.0, 400.0);
        let half = (size * 2.0).round() as u32;
        // Split the first character off into its own paragraph.
        let pos = crate::edit::Pos::body(vec![text], 0);
        let mut first_len = 1;
        if first == '\u{FFFC}' {
            first_len = 0;
        }
        let _ = first_len;
        crate::edit::split_paragraph(self, &crate::edit::Pos::body(vec![text], 1));
        let _ = pos;
        let exact = (lines as f32 * lh * 20.0).round() as i64;
        if let Some(Block::Paragraph(cp)) = self.body.get_mut(text) {
            let ppr = cp.ppr.get_or_insert_with(|| el("w:pPr"));
            ppr.remove_child("w:numPr");
            ppr.remove_child("w:sectPr");
            ppr.set_child(el("w:keepNext"), PPR_ORDER);
            let mut fr = el("w:framePr")
                .with_attr("w:dropCap", kind)
                .with_attr("w:lines", lines.to_string())
                .with_attr("w:wrap", "around")
                .with_attr("w:vAnchor", "text")
                .with_attr("w:hAnchor", if kind == "margin" { "page" } else { "text" });
            if h_space > 0.0 {
                fr.set_attr("w:hSpace", ((h_space * 20.0).round() as i64).to_string());
            }
            ppr.set_child(fr, PPR_ORDER);
            ppr.set_child(
                el("w:spacing").with_attr("w:before", "0").with_attr("w:after", "0").with_attr("w:line", exact.to_string()).with_attr("w:lineRule", "exact"),
                PPR_ORDER,
            );
            ppr.set_child(el("w:textAlignment").with_attr("w:val", "baseline"), PPR_ORDER);
            ppr.remove_child("w:ind");
            for i in cp.inlines.iter_mut() {
                if let model::Inline::Run(r) = i {
                    let rpr = r.rpr.get_or_insert_with(|| el("w:rPr"));
                    rpr.set_child(el("w:sz").with_attr("w:val", half.to_string()), RPR_ORDER);
                    rpr.set_child(el("w:szCs").with_attr("w:val", half.to_string()), RPR_ORDER);
                }
            }
        }
        text + 1
    }
}

// ---------------------------------------------------------------------------
// Themes: colours, fonts, effects, paragraph spacing

/// A colour scheme: dk1, lt1, dk2, lt2, accent1–6, hlink, folHlink.
pub struct ColorScheme {
    pub name: &'static str,
    pub colors: [&'static str; 12],
}

pub const COLOR_SCHEMES: &[ColorScheme] = &[
    ColorScheme { name: "Office", colors: ["000000", "FFFFFF", "0E2841", "E8E8E8", "156082", "E97132", "196B24", "0F9ED5", "A02B93", "4EA72E", "467886", "96607D"] },
    ColorScheme { name: "Office 2013 - 2022", colors: ["000000", "FFFFFF", "44546A", "E7E6E6", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47", "0563C1", "954F72"] },
    ColorScheme { name: "Office 2007 - 2010", colors: ["000000", "FFFFFF", "1F497D", "EEECE1", "4F81BD", "C0504D", "9BBB59", "8064A2", "4BACC6", "F79646", "0000FF", "800080"] },
    ColorScheme { name: "Grayscale", colors: ["000000", "FFFFFF", "262626", "F2F2F2", "404040", "595959", "737373", "8C8C8C", "A6A6A6", "BFBFBF", "404040", "737373"] },
    ColorScheme { name: "Ocean", colors: ["000000", "FFFFFF", "0B2A4A", "E6EEF5", "1F6FB2", "17A2B8", "2E4A7D", "5BC0EB", "0D5C63", "7FB3D5", "1565C0", "6A4C93"] },
    ColorScheme { name: "Forest", colors: ["000000", "FFFFFF", "1E3B26", "EEF3EA", "2E7D32", "8D6E63", "558B2F", "A1887F", "33691E", "C0CA33", "2E7D32", "6D4C41"] },
    ColorScheme { name: "Sunset", colors: ["000000", "FFFFFF", "3E1F1A", "FBEEE6", "D84315", "F9A825", "AD1457", "FF7043", "6D4C41", "FFB300", "C62828", "8E24AA"] },
    ColorScheme { name: "Berry", colors: ["000000", "FFFFFF", "3A1033", "F6E9F2", "8E244D", "C2185B", "6A1B9A", "D81B60", "4A148C", "F06292", "880E4F", "5E35B1"] },
    ColorScheme { name: "Earth", colors: ["000000", "FFFFFF", "3B2F2A", "F3EEE7", "8D5B3A", "B08D57", "6B705C", "A5A58D", "CB997E", "7F5539", "7F5539", "6B705C"] },
    ColorScheme { name: "Slate", colors: ["000000", "FFFFFF", "263238", "ECEFF1", "455A64", "607D8B", "78909C", "90A4AE", "37474F", "B0BEC5", "1E88E5", "5E35B1"] },
    ColorScheme { name: "Citrus", colors: ["000000", "FFFFFF", "2F3A12", "F7F9E8", "9CB21C", "F2C14E", "F78154", "4D9078", "5FAD56", "B4436C", "4D9078", "B4436C"] },
    ColorScheme { name: "Lavender", colors: ["000000", "FFFFFF", "2D2A4A", "F1EEF8", "7E57C2", "9575CD", "5C6BC0", "BA68C8", "4527A0", "B39DDB", "5C6BC0", "8E24AA"] },
    ColorScheme { name: "Marine", colors: ["000000", "FFFFFF", "102A43", "F0F4F8", "0B7285", "1098AD", "364FC7", "F08C00", "2B8A3E", "C2255C", "1971C2", "862E9C"] },
    ColorScheme { name: "Night Owl", colors: ["000000", "FFFFFF", "011627", "D6DEEB", "82AAFF", "C792EA", "7FDBCA", "ECC48D", "F78C6C", "ADDB67", "82AAFF", "C792EA"] },
    ColorScheme { name: "Blueprint", colors: ["000000", "FFFFFF", "0F2F57", "E6F0FA", "E8F4FF", "FFD166", "B5E48C", "F4A6A6", "C3B1E1", "FFFFFF", "BDE0FE", "FFD6A5"] },
    ColorScheme { name: "Chalkboard", colors: ["000000", "FFFFFF", "2B3A32", "EDEDE6", "F6E27F", "F49AC2", "9AD0F5", "B8E986", "FFB570", "D7B9F5", "9AD0F5", "F49AC2"] },
    ColorScheme { name: "Terminal", colors: ["000000", "FFFFFF", "0A0F0A", "C8FFD4", "7CFF9E", "FFB000", "00E5FF", "FF6AD5", "B6FF00", "FFFFFF", "00E5FF", "FF6AD5"] },
    ColorScheme { name: "Starry Night", colors: ["000000", "FFFFFF", "0B1026", "E8E6F5", "C9B8FF", "FFD27F", "7FD1FF", "FF9EC7", "9EFFC9", "FFFFFF", "7FD1FF", "FF9EC7"] },
    ColorScheme { name: "Winter", colors: ["000000", "FFFFFF", "1E3550", "EEF4FA", "3E6E9E", "7FA7C9", "4F7A5A", "C25B6E", "9BB7D4", "A8B8C8", "3E6E9E", "7A5C8E"] },
    ColorScheme { name: "Paper", colors: ["000000", "FFFFFF", "444D26", "FEFAC9", "A5B592", "F3A447", "E7BC29", "D092A7", "9C85C0", "809EC2", "8E58B6", "7F6F6F"] },
];

pub const SCHEME_SLOTS: [&str; 12] = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

/// A font scheme: (name, headings, body).
pub const FONT_SCHEMES: &[(&str, &str, &str)] = &[
    ("Office", "Aptos Display", "Aptos"),
    ("Office 2013 - 2022", "Calibri Light", "Calibri"),
    ("Office 2007 - 2010", "Cambria", "Calibri"),
    ("Arial", "Arial", "Arial"),
    ("Times New Roman", "Times New Roman", "Times New Roman"),
    ("Georgia", "Georgia", "Georgia"),
    ("Liberation", "Liberation Serif", "Liberation Sans"),
    ("DejaVu", "DejaVu Serif", "DejaVu Sans"),
    ("Noto", "Noto Serif", "Noto Sans"),
    ("Verdana", "Verdana", "Verdana"),
    ("Trebuchet", "Trebuchet MS", "Trebuchet MS"),
    ("Garamond", "Garamond", "Garamond"),
    ("Book Antiqua", "Book Antiqua", "Book Antiqua"),
    ("Corbel", "Corbel", "Corbel"),
];

/// Theme effect styles (subtle, moderate, intense `a:effectStyle` contents).
pub const EFFECTS: &[(&str, [&str; 3])] = &[
    ("Office", ["<a:effectLst/>", "<a:effectLst/>", r#"<a:effectLst><a:outerShdw blurRad="57150" dist="19050" dir="5400000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="63000"/></a:srgbClr></a:outerShdw></a:effectLst>"#]),
    ("Subtle Solids", ["<a:effectLst/>", "<a:effectLst/>", "<a:effectLst/>"]),
    (
        "Top Shadow",
        [
            r#"<a:effectLst><a:outerShdw blurRad="40000" dist="20000" dir="5400000" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="38000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
            r#"<a:effectLst><a:outerShdw blurRad="40000" dist="23000" dir="5400000" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="35000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
            r#"<a:effectLst><a:outerShdw blurRad="40000" dist="23000" dir="5400000" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="35000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
        ],
    ),
    (
        "Extreme Shadow",
        [
            r#"<a:effectLst><a:outerShdw blurRad="76200" dist="38100" dir="2700000" algn="tl" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="60000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
            r#"<a:effectLst><a:outerShdw blurRad="114300" dist="63500" dir="2700000" algn="tl" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="60000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
            r#"<a:effectLst><a:outerShdw blurRad="190500" dist="101600" dir="2700000" algn="tl" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="60000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
        ],
    ),
    (
        "Glow Edge",
        [
            r#"<a:effectLst><a:glow rad="63500"><a:schemeClr val="phClr"><a:alpha val="40000"/></a:schemeClr></a:glow></a:effectLst>"#,
            r#"<a:effectLst><a:glow rad="101600"><a:schemeClr val="phClr"><a:alpha val="40000"/></a:schemeClr></a:glow></a:effectLst>"#,
            r#"<a:effectLst><a:glow rad="139700"><a:schemeClr val="phClr"><a:alpha val="40000"/></a:schemeClr></a:glow></a:effectLst>"#,
        ],
    ),
    (
        "Reflection",
        [
            "<a:effectLst/>",
            r#"<a:effectLst><a:reflection blurRad="6350" stA="50000" endA="300" endPos="38500" dist="0" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/></a:effectLst>"#,
            r#"<a:effectLst><a:reflection blurRad="6350" stA="52000" endA="300" endPos="55000" dist="0" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/></a:effectLst>"#,
        ],
    ),
    (
        "Soft Edge",
        [
            r#"<a:effectLst><a:softEdge rad="31750"/></a:effectLst>"#,
            r#"<a:effectLst><a:softEdge rad="63500"/></a:effectLst>"#,
            r#"<a:effectLst><a:softEdge rad="127000"/></a:effectLst>"#,
        ],
    ),
];

/// A theme: (name, colour scheme, font scheme, effects) — indexes into the lists above.
pub const THEMES: &[(&str, usize, usize, usize)] = &[
    ("Office Theme", 0, 0, 0),
    ("Office 2013 - 2022 Theme", 1, 1, 0),
    ("Office 2007 - 2010 Theme", 2, 2, 0),
    ("Ocean", 4, 3, 2),
    ("Forest", 5, 5, 1),
    ("Sunset", 6, 9, 3),
    ("Berry", 7, 11, 4),
    ("Earth", 8, 12, 1),
    ("Slate", 9, 13, 2),
    ("Citrus", 10, 10, 6),
    ("Lavender", 11, 8, 5),
    ("Paper", 13, 6, 1),
];

/// Paragraph spacing presets: (name, before, after, line in 240ths with lineRule auto) in twips.
pub const SPACING_PRESETS: &[(&str, u32, u32, u32)] = &[
    ("No Paragraph Space", 0, 0, 240),
    ("Compact", 0, 80, 240),
    ("Tight", 0, 120, 264),
    ("Open", 0, 200, 276),
    ("Relaxed", 0, 120, 360),
    ("Double", 0, 160, 480),
];

/// The template's own spacing, used by "Default".
pub const DEFAULT_SPACING: (u32, u32, u32) = (0, 160, 278);

impl Document {
    fn edit_theme(&mut self, f: impl FnOnce(&mut Element)) {
        let mut root = self.aux_root(opc::REL_THEME);
        f(&mut root);
        self.set_aux_root(opc::REL_THEME, &root);
    }

    /// Name of the theme's colour scheme, font scheme and effects (for the galleries' ticks).
    pub fn theme_names(&self) -> (String, String, String) {
        let root = self.aux_root(opc::REL_THEME);
        let name = |n: &str| root.find_local(n).and_then(|e| e.attr("name")).unwrap_or("").to_string();
        (name("clrScheme"), name("fontScheme"), name("fmtScheme"))
    }

    /// Bring the RGB values cached next to theme colours in the styles (`w:color/@w:val` beside
    /// `w:themeColor`) up to date with the theme, as Word does when it saves: other programs
    /// (LibreOffice) read only the cached value.
    pub fn refresh_theme_color_cache(&mut self) {
        fn walk(e: &mut Element, tc: &crate::props::ThemeCtx) {
            if e.name == "w:color" && e.attr("w:themeColor").is_some()
                && let Some(Some(c)) = tc.color_of(e, "w:val", "w:themeColor", "w:themeTint", "w:themeShade")
            {
                e.set_attr("w:val", c.to_hex());
            }
            for n in e.children.iter_mut() {
                if let Node::Element(c) = n {
                    walk(c, tc);
                }
            }
        }
        let mut root = self.aux_root(opc::REL_STYLES);
        walk(&mut root, &self.theme_ctx());
        self.set_aux_root(opc::REL_STYLES, &root);
    }

    pub fn apply_color_scheme(&mut self, i: usize) {
        self.apply_color_scheme_only(i);
        self.refresh_theme_color_cache();
    }

    fn apply_color_scheme_only(&mut self, i: usize) {
        let Some(cs) = COLOR_SCHEMES.get(i) else { return };
        self.edit_theme(|root| {
            let Some(scheme) = find_local_mut(root, "clrScheme") else { return };
            let pfx = prefix(&scheme.name);
            scheme.set_attr("name", cs.name);
            scheme.children.clear();
            for (slot, hex) in SCHEME_SLOTS.iter().zip(cs.colors) {
                let mut e = Element::new(format!("{pfx}{slot}"));
                let c = match (*slot, hex) {
                    ("dk1", "000000") => Element::new(format!("{pfx}sysClr")).with_attr("val", "windowText").with_attr("lastClr", "000000"),
                    ("lt1", "FFFFFF") => Element::new(format!("{pfx}sysClr")).with_attr("val", "window").with_attr("lastClr", "FFFFFF"),
                    _ => Element::new(format!("{pfx}srgbClr")).with_attr("val", hex),
                };
                e.children.push(Node::Element(c));
                scheme.children.push(Node::Element(e));
            }
        });
    }

    pub fn apply_font_scheme(&mut self, i: usize) {
        let Some(&(name, major, minor)) = FONT_SCHEMES.get(i) else { return };
        self.edit_theme(|root| {
            let Some(fs) = find_local_mut(root, "fontScheme") else { return };
            fs.set_attr("name", name);
            for (which, face) in [("majorFont", major), ("minorFont", minor)] {
                if let Some(f) = fs.elements_mut().find(|e| e.local() == which)
                    && let Some(l) = f.elements_mut().find(|e| e.local() == "latin")
                {
                    l.set_attr("typeface", face);
                    l.remove_attr("panose");
                }
            }
        });
        // Keep the explicit font names next to theme references in step (for LibreOffice).
        let mut styles = self.aux_root(opc::REL_STYLES);
        rename_theme_fonts(&mut styles, major, minor);
        self.set_aux_root(opc::REL_STYLES, &styles);
    }

    pub fn apply_effects(&mut self, i: usize) {
        let Some((name, styles)) = EFFECTS.get(i) else { return };
        self.edit_theme(|root| {
            let Some(fmt) = find_local_mut(root, "fmtScheme") else { return };
            fmt.set_attr("name", *name);
            let Some(lst) = fmt.elements_mut().find(|e| e.local() == "effectStyleLst") else { return };
            let pfx = prefix(&lst.name);
            for (k, es) in lst.elements_mut().filter(|e| e.local() == "effectStyle").enumerate() {
                let Some(x) = styles.get(k) else { break };
                let inner = parse(&format!(r#"<x xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{}</x>"#, x.replace("a:", &pfx)));
                es.children.retain(|n| !matches!(n, Node::Element(e) if e.local() == "effectLst" || e.local() == "effectDag"));
                for c in inner.elements() {
                    let mut c = c.clone();
                    c.remove_attr("xmlns:a");
                    es.children.insert(0, Node::Element(c));
                }
            }
        });
    }

    /// Apply a whole theme (colours, fonts and effects).
    pub fn apply_theme(&mut self, i: usize) {
        let Some(&(name, c, f, e)) = THEMES.get(i) else { return };
        self.apply_color_scheme(c);
        self.apply_font_scheme(f);
        self.apply_effects(e);
        self.edit_theme(|root| root.set_attr("name", name));
    }

    /// Set the document's default paragraph spacing (before, after in twips; line in 240ths).
    pub fn set_paragraph_spacing(&mut self, before: u32, after: u32, line: u32) {
        let mut root = self.aux_root(opc::REL_STYLES);
        let dd = root.ensure_child("w:docDefaults", &["w:docDefaults", "w:latentStyles", "w:style"]);
        let pd = dd.ensure_child("w:pPrDefault", &["w:rPrDefault", "w:pPrDefault"]);
        let ppr = pd.ensure_child("w:pPr", &["w:pPr"]);
        let sp = ppr.ensure_child("w:spacing", PPR_ORDER);
        sp.set_attr("w:before", before.to_string());
        sp.set_attr("w:after", after.to_string());
        sp.set_attr("w:line", line.to_string());
        sp.set_attr("w:lineRule", "auto");
        // The Normal style must not override the defaults.
        for st in root.elements_mut().filter(|e| e.name == "w:style" && e.attr("w:default") == Some("1") && e.attr("w:type") == Some("paragraph")) {
            if let Some(sp) = st.child_mut("w:pPr").and_then(|p| p.child_mut("w:spacing")) {
                for a in ["w:before", "w:after", "w:line", "w:lineRule", "w:beforeAutospacing", "w:afterAutospacing"] {
                    sp.remove_attr(a);
                }
            }
        }
        self.set_aux_root(opc::REL_STYLES, &root);
    }

    /// The default paragraph spacing (before, after, line) as stored in `w:docDefaults`.
    pub fn paragraph_spacing(&self) -> (u32, u32, u32) {
        let root = self.aux_root(opc::REL_STYLES);
        let sp = root.child("w:docDefaults").and_then(|d| d.child("w:pPrDefault")).and_then(|p| p.child("w:pPr")).and_then(|p| p.child("w:spacing"));
        let v = |n: &str, d: u32| sp.and_then(|s| s.attr(n)).and_then(|v| v.parse().ok()).unwrap_or(d);
        (v("w:before", 0), v("w:after", 0), v("w:line", 240))
    }
}

/// `a:` from `a:clrScheme` (empty when unprefixed).
fn prefix(name: &str) -> String {
    name.split_once(':').map(|(p, _)| format!("{p}:")).unwrap_or_default()
}

fn find_local_mut<'a>(e: &'a mut Element, lname: &str) -> Option<&'a mut Element> {
    if e.local() == lname {
        return Some(e);
    }
    for c in e.elements_mut() {
        if let Some(f) = find_local_mut(c, lname) {
            return Some(f);
        }
    }
    None
}

/// Update `w:ascii`/`w:hAnsi` names that sit next to theme font references.
fn rename_theme_fonts(e: &mut Element, major: &str, minor: &str) {
    if e.name == "w:rFonts" {
        for (theme_attr, attr) in [("w:asciiTheme", "w:ascii"), ("w:hAnsiTheme", "w:hAnsi")] {
            let face = match e.attr(theme_attr) {
                Some(t) if t.starts_with("major") => Some(major),
                Some(t) if t.starts_with("minor") => Some(minor),
                _ => None,
            };
            if let Some(face) = face
                && e.attr(attr).is_some()
            {
                e.set_attr(attr, face);
            }
        }
    }
    for c in e.elements_mut() {
        rename_theme_fonts(c, major, minor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> FontDb {
        FontDb::load_system()
    }

    fn saved(d: &Document) -> Document {
        let pkg = d.to_package();
        let mut buf = std::io::Cursor::new(Vec::new());
        pkg.write(&mut buf).unwrap();
        Document::from_package(crate::opc::Package::from_bytes(buf.into_inner()).unwrap()).unwrap()
    }

    #[test]
    fn page_border_round_trips_and_lays_out() {
        let mut d = Document::new_blank();
        let b = PageBorder { style: "double".into(), sz: 6, color: "156082".into(), ..Default::default() };
        d.set_page_border(0, Some(&b), ApplyTo::Document);
        let d2 = saved(&d);
        let (got, display) = PageBorder::of(&d2.final_sectpr).expect("border kept");
        assert_eq!(got, b);
        assert_eq!(display, "allPages");
        let sp = &d2.sections()[0].1;
        assert!(sp.page_border_from_page && sp.page_borders.len() == 4);
        d.set_page_border(0, None, ApplyTo::Document);
        assert!(d.final_sectpr.child("w:pgBorders").is_none());
    }

    #[test]
    fn line_numbers_appear_in_the_margin() {
        let f = fonts();
        let mut d = Document::new_blank();
        let at = crate::edit::start_of_doc(&d);
        let mut p = crate::edit::insert_text(&mut d, &at, "First line", None);
        p = crate::edit::split_paragraph(&mut d, &p);
        crate::edit::insert_text(&mut d, &p, "Second line", None);
        d.set_line_numbers(0, Some("newPage"));
        assert_eq!(d.line_numbers(0).as_deref(), Some("newPage"));
        let l = crate::layout::layout_document(&d, &f, &Default::default());
        let nums: Vec<String> = l.pages[0]
            .items
            .iter()
            .filter_map(|i| match i {
                crate::layout::Item::Glyphs { chars, glyphs, .. } if glyphs[0].1 < 72.0 => Some(chars.iter().collect()),
                _ => None,
            })
            .collect();
        assert_eq!(nums, vec!["1".to_string(), "2".to_string()]);
    }

    #[test]
    fn hyphenation_breaks_long_words() {
        let f = fonts();
        let mut d = Document::new_blank();
        // A narrow column of long words.
        crate::edit::set_margins(&mut d.final_sectpr, 72.0, 400.0, 72.0, 72.0);
        let at = crate::edit::start_of_doc(&d);
        crate::edit::insert_text(&mut d, &at, "Internationalization responsibilities notwithstanding, extraordinary characteristics", None);
        let count = |d: &Document| {
            let l = crate::layout::layout_document(d, &f, &Default::default());
            l.pages[0].items.iter().filter(|i| matches!(i, crate::layout::Item::Glyphs { chars, .. } if chars.last() == Some(&'-'))).count()
        };
        assert_eq!(count(&d), 0);
        d.set_auto_hyphenation(true);
        assert!(d.settings.auto_hyphenation);
        assert!(count(&d) > 0, "some lines end in a hyphen");
        let d2 = saved(&d);
        assert!(d2.settings.auto_hyphenation);
    }

    #[test]
    fn watermark_goes_into_headers_and_renders() {
        let f = fonts();
        let mut d = Document::new_blank();
        let wm = Watermark::Text { text: "DRAFT".into(), font: "Arial".into(), size: None, color: "C0C0C0".into(), semitransparent: true, diagonal: true };
        d.set_watermark(Some(&wm), &f);
        assert_eq!(d.watermark_text().as_deref(), Some("DRAFT"));
        let d2 = saved(&d);
        assert_eq!(d2.watermark_text().as_deref(), Some("DRAFT"));
        let l = crate::layout::layout_document(&d2, &f, &Default::default());
        assert!(l.pages[0].items.iter().any(|i| matches!(i, crate::layout::Item::TextArt { chars, .. } if chars.iter().collect::<String>() == "DRAFT")));
        // Replacing keeps a single watermark; removing clears it.
        d.set_watermark(Some(&wm), &f);
        let n: usize = d.header_footers.values().map(|h| h.blocks.iter().filter(|b| is_watermark_xml(&model::block_to_xml(b).to_xml())).count()).sum();
        assert_eq!(n, 1);
        assert!(d.remove_watermark());
        assert_eq!(d.watermark_text(), None);
    }

    #[test]
    fn picture_watermark_is_centred_and_washed_out() {
        let f = fonts();
        let mut d = Document::new_blank();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(60, 40, image::Rgba([0, 0, 255, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        d.set_watermark(Some(&Watermark::Picture { bytes: png.into_inner(), ext: "png".into(), scale: None, washout: true }), &f);
        let l = crate::layout::layout_document(&saved(&d), &f, &Default::default());
        let pg = &l.pages[0];
        let img = pg.items.iter().find_map(|i| match i {
            crate::layout::Item::Image { key, x, y, w, h, .. } => Some((key.clone(), *x, *y, *w, *h)),
            _ => None,
        });
        let (key, x, y, w, h) = img.expect("watermark picture laid out");
        assert!(key.ends_with("#washout"), "{key}");
        assert!((x + w / 2.0 - pg.width / 2.0).abs() < 1.0, "centred horizontally: x={x} w={w}");
        assert!((y + h / 2.0 - pg.height / 2.0).abs() < 1.0, "centred vertically: y={y} h={h}");
    }

    #[test]
    fn cover_page_insert_and_remove() {
        let mut d = Document::new_blank();
        let f = fonts();
        for (id, _) in COVER_PAGES {
            d.insert_cover_page(id);
            assert!(d.has_cover_page());
            assert_eq!(d.body.iter().filter(|b| is_cover_page(b)).count(), 1);
            // Each design fills exactly one page (Letter and A4).
            for (w, h) in [(612.0, 792.0), (595.3, 841.9)] {
                crate::edit::set_page_size(&mut d.final_sectpr, w, h, false);
                let l = crate::layout::layout_document(&saved(&d), &f, &Default::default());
                assert_eq!(l.pages.len(), 2, "cover page {id} must take one page");
            }
        }
        assert!(d.remove_cover_page());
        assert!(!d.has_cover_page());
    }

    #[test]
    fn drop_cap_round_trip() {
        let f = fonts();
        let mut d = Document::new_blank();
        let at = crate::edit::start_of_doc(&d);
        crate::edit::insert_text(&mut d, &at, "Once upon a time there was a document with a rather long first paragraph that wraps over several lines of text so the drop cap has room.", None);
        let text = d.set_drop_cap(0, Some("drop"), 3, 0.0, &f);
        assert_eq!(text, 1);
        let Block::Paragraph(cap) = &d.body[0] else { panic!() };
        assert_eq!(drop_cap_of(cap).map(|c| c.0), Some("drop".into()));
        assert_eq!(cap.plain_text(), "O");
        let l = crate::layout::layout_document(&d, &f, &Default::default());
        assert_eq!(l.pages.len(), 1);
        // Removing puts the letter back.
        let text = d.set_drop_cap(1, None, 3, 0.0, &f);
        assert_eq!(text, 0);
        let Block::Paragraph(p) = &d.body[0] else { panic!() };
        assert!(p.plain_text().starts_with("Once upon"));
    }

    #[test]
    fn theme_edits_reparse() {
        let mut d = Document::new_blank();
        d.apply_theme(3);
        let (c, f, e) = d.theme_names();
        assert_eq!((c.as_str(), f.as_str(), e.as_str()), ("Ocean", "Arial", "Top Shadow"));
        assert_eq!(d.theme.minor_latin, "Arial");
        assert_eq!(d.theme.colors.get("accent1").map(|c| c.to_hex()), Some("1F6FB2".to_string()));
        d.set_paragraph_spacing(0, 0, 240);
        assert_eq!(d.paragraph_spacing(), (0, 0, 240));
        let d2 = saved(&d);
        assert_eq!(d2.theme.minor_latin, "Arial");
        assert_eq!(d2.paragraph_spacing(), (0, 0, 240));
    }
}
