//! Chapter themes: book-like chapter openers and running page decorations.
//!
//! A theme pack has its own (original) emblem, flourish and page-number band (PNG line art made by
//! `tools/chapters/make_art.py`), fonts and ink colour. Applying a pack to a document writes:
//! - styles: Chapter Emblem / Chapter Label / Chapter Title (outline level 1, so the TOC and the
//!   navigation pane list chapters) / Chapter First Paragraph / Chapter Running Head / Chapter Page Number;
//! - running heads (`w:evenAndOddHeaders` + `w:titlePg` in every section): odd pages show the chapter
//!   title through a `STYLEREF "Chapter Title"` field between two flourishes, even pages the emblem
//!   between flourishes, a chapter's first page none;
//! - footers: the page number between the two halves of the pack's band, on every page;
//! - optionally book typography (justified, first-line indents, no space between paragraphs, the
//!   pack's text font) and a paper tint (page colour).
//!
//! `insert_chapter` starts a chapter: a section break (next or odd page), the emblem, "Chapter N"
//! (`SEQ Chapter`, renumbered on every insert), the title, and a drop cap on the first paragraph.
//! The pack in use is remembered in a document variable (`w:docVar` "RDW.ChapterTheme").

use crate::document::{Document, HeaderFooter};
use crate::edit::{self, Pos};
use crate::fonts::FontDb;
use crate::layout::Story;
use crate::model::{self, Block, Paragraph};
use crate::opc;
use crate::props::{PPR_ORDER, RPR_ORDER, SECTPR_ORDER, SETTINGS_ORDER};
use crate::xml::{self, Element, Node};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const DOC_VAR: &str = "RDW.ChapterTheme";
/// The found-document label's typewriter face (all packs).
const TYPEWRITER: &str = "Courier New";
/// Names of the pictures this module adds (found again to replace them).
const PAPER_NAME: &str = "Chapter Paper";
const DOCUMENT_NAME: &str = "Chapter Document";
const TAPE_NAME: &str = "Chapter Tape";
/// Space above the found-document label (twips).
const LABEL_BEFORE: f32 = 1800.0;
/// The style the running head looks up.
pub const TITLE_STYLE_NAME: &str = "Chapter Title";

/// A chapter theme pack.
pub struct Pack {
    pub id: &'static str,
    pub name: &'static str,
    /// Text colour of the chapter parts (hex).
    pub ink: &'static str,
    /// Page colour for "tinted paper" (hex).
    pub paper: &'static str,
    /// Body text, display (titles, drop caps, page numbers) and label ("Chapter 1", running heads) fonts.
    pub body_font: &'static str,
    pub display_font: &'static str,
    pub label_font: &'static str,
    /// Italic page numbers.
    pub italic_number: bool,
    pub emblem: &'static [u8],
    pub flourish: &'static [u8],
    pub band: &'static [u8],
    /// Page texture (every page) and the full-page "found document" opener (JPEG, A4 proportions).
    pub texture: &'static [u8],
    pub document: &'static [u8],
}

/// A strip of masking tape (the found-document label is taped onto the page).
pub const TAPE: &[u8] = include_bytes!("../assets/chapters/tape.png");

pub const PACKS: &[Pack] = &[
    Pack {
        id: "explorer",
        name: "Explorer's Journal",
        ink: "4A3520",
        paper: "F7F0E1",
        body_font: "Book Antiqua",
        display_font: "Book Antiqua",
        label_font: "Courier New",
        italic_number: true,
        emblem: include_bytes!("../assets/chapters/explorer/emblem.png"),
        flourish: include_bytes!("../assets/chapters/explorer/flourish.png"),
        band: include_bytes!("../assets/chapters/explorer/band.png"),
        texture: include_bytes!("../assets/chapters/explorer/paper.jpg"),
        document: include_bytes!("../assets/chapters/explorer/document.jpg"),
    },
    Pack {
        id: "clockwork",
        name: "Clockwork",
        ink: "3A352D",
        paper: "F6F3EC",
        body_font: "Georgia",
        display_font: "Bookman Old Style",
        label_font: "Bookman Old Style",
        italic_number: false,
        emblem: include_bytes!("../assets/chapters/clockwork/emblem.png"),
        flourish: include_bytes!("../assets/chapters/clockwork/flourish.png"),
        band: include_bytes!("../assets/chapters/clockwork/band.png"),
        texture: include_bytes!("../assets/chapters/clockwork/paper.jpg"),
        document: include_bytes!("../assets/chapters/clockwork/document.jpg"),
    },
    Pack {
        id: "seafarer",
        name: "Seafarer",
        ink: "1E3448",
        paper: "F2F3EE",
        body_font: "Century Schoolbook",
        display_font: "Century Schoolbook",
        label_font: "Courier New",
        italic_number: false,
        emblem: include_bytes!("../assets/chapters/seafarer/emblem.png"),
        flourish: include_bytes!("../assets/chapters/seafarer/flourish.png"),
        band: include_bytes!("../assets/chapters/seafarer/band.png"),
        texture: include_bytes!("../assets/chapters/seafarer/paper.jpg"),
        document: include_bytes!("../assets/chapters/seafarer/document.jpg"),
    },
    Pack {
        id: "keys",
        name: "Keys & Doors",
        ink: "3B2320",
        paper: "F7F1E6",
        body_font: "Georgia",
        display_font: "Book Antiqua",
        label_font: "Book Antiqua",
        italic_number: true,
        emblem: include_bytes!("../assets/chapters/keys/emblem.png"),
        flourish: include_bytes!("../assets/chapters/keys/flourish.png"),
        band: include_bytes!("../assets/chapters/keys/band.png"),
        texture: include_bytes!("../assets/chapters/keys/paper.jpg"),
        document: include_bytes!("../assets/chapters/keys/document.jpg"),
    },
];

pub fn pack(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.id == id)
}

/// What applying a theme changes besides the chapter styles.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeOptions {
    pub running_heads: bool,
    pub page_numbers: bool,
    pub typography: bool,
    pub paper: bool,
    /// A paper texture behind every page (a picture in the headers, like a watermark).
    pub texture: bool,
}

impl Default for ThemeOptions {
    fn default() -> Self {
        ThemeOptions { running_heads: true, page_numbers: true, typography: true, paper: true, texture: true }
    }
}

/// How a chapter starts.
#[derive(Clone, Debug, PartialEq)]
pub struct ChapterOptions {
    pub title: String,
    /// The word before the number ("Chapter", "Κεφάλαιο").
    pub label: String,
    /// Start on an odd (right-hand) page instead of the next page.
    pub odd_page: bool,
    pub emblem: bool,
    pub drop_cap: bool,
    /// A full-page "found document" opener (aged paper, taped label, large emblem); the text starts
    /// on the next page. Otherwise the opener sits at the top of the chapter's first page.
    pub full_page: bool,
}

// ---------------------------------------------------------------------------
// Pictures

/// Pixel size of a PNG.
fn png_size(bytes: &[u8]) -> (f32, f32) {
    if bytes.len() > 24 && &bytes[1..4] == b"PNG" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return (w.max(1) as f32, h.max(1) as f32);
    }
    if let Ok(img) = image::load_from_memory(bytes) {
        return (img.width().max(1) as f32, img.height().max(1) as f32);
    }
    (1.0, 1.0)
}

/// The picture flipped left to right (the left-hand flourish and band).
fn mirrored(bytes: &[u8]) -> Vec<u8> {
    let Ok(img) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png) else { return bytes.to_vec() };
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::imageops::flip_horizontal(&img.to_rgba8())).write_to(&mut out, image::ImageFormat::Png).expect("png encode");
    out.into_inner()
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    xml::escape_text(s, &mut o);
    o
}

fn parse_block(x: &str) -> Block {
    let mut root = xml::parse_str(&format!("<x {W_NS}>{x}</x>")).expect("chapter template must parse").root;
    let e = root.children.drain(..).find_map(|n| if let Node::Element(e) = n { Some(e) } else { None }).expect("one block");
    model::parse_block(&e)
}

/// A complex field as Word writes it.
fn field(rpr: &str, instr: &str, cached: &str) -> String {
    let r = |inner: &str| format!("<w:r>{}{inner}</w:r>", if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") });
    [
        r(r#"<w:fldChar w:fldCharType="begin"/>"#),
        r(&format!(r#"<w:instrText xml:space="preserve"> {} </w:instrText>"#, esc(instr))),
        r(r#"<w:fldChar w:fldCharType="separate"/>"#),
        r(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(cached))),
        r(r#"<w:fldChar w:fldCharType="end"/>"#),
    ]
    .concat()
}

fn text_run(rpr: &str, t: &str) -> String {
    format!(r#"<w:r>{}<w:t xml:space="preserve">{}</w:t></w:r>"#, if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") }, esc(t))
}

fn fonts_xml(font: &str) -> String {
    let f = esc(font);
    format!(r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:cs="{f}" w:eastAsia="{f}"/>"#)
}

impl Document {
    /// Store `bytes` as `word/media/<name>` (once) and relate it to `part`; returns the rId.
    fn chapter_image(&mut self, part: &str, name: &str, bytes: &[u8]) -> String {
        let path = format!("word/media/{name}");
        if self.package.get(&path).is_none_or(|b| b != bytes) {
            self.package.set(&path, bytes.to_vec());
        }
        if name.ends_with(".jpg") {
            self.package.ensure_default_content_type("jpg", "image/jpeg");
        } else {
            self.package.ensure_default_content_type("png", "image/png");
        }
        self.images.insert(path.clone(), std::sync::Arc::new(bytes.to_vec()));
        let existing = self.package.rels(part).into_iter().find(|r| r.rel_type == opc::REL_IMAGE && !r.external && opc::Package::resolve_target(part, &r.target) == path);
        let rid = match existing {
            Some(r) => r.id,
            None => self.package.add_rel(part, opc::REL_IMAGE, path.trim_start_matches("word/"), false),
        };
        self.rel_targets.insert((part.to_string(), rid.clone()), (path, false));
        rid
    }

    /// An inline picture run of one of the pack's pieces, `w_pt` wide, raised by `raise_pt`.
    /// `id` is the next free drawing id (advanced here: one paragraph can hold several pictures).
    fn piece_run(&mut self, part: &str, pk: &Pack, piece: &str, w_pt: f32, raise_pt: f32, id: &mut u32) -> String {
        let (bytes, name) = match piece {
            "emblem" => (pk.emblem.to_vec(), "Emblem"),
            "flourish" => (pk.flourish.to_vec(), "Flourish"),
            "flourish-left" => (mirrored(pk.flourish), "Flourish"),
            "band" => (pk.band.to_vec(), "Band"),
            _ => (mirrored(pk.band), "Band"),
        };
        let (pw, ph) = png_size(&bytes);
        let h_pt = w_pt * ph / pw;
        let rid = self.chapter_image(part, &format!("chapter-{}-{piece}.png", pk.id), &bytes);
        let mut d = edit::image_drawing(&rid, w_pt, h_pt, *id, &format!("{} {name}", pk.name));
        *id += 1;
        d.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
        let pos = (raise_pt * 2.0).round() as i32;
        let rpr = if pos != 0 { format!(r#"<w:rPr><w:position w:val="{pos}"/></w:rPr>"#) } else { String::new() };
        format!("<w:r>{rpr}{}</w:r>", d.to_xml())
    }

    /// A floating picture run: `bytes` stored as `media`, `w`×`h` points at (`x`, `y`) from `h_rel`/`v_rel`
    /// (`page`, `margin`, `paragraph`…), rotated `rot` degrees, behind or in front of the text, no wrapping.
    #[allow(clippy::too_many_arguments)]
    fn float_run(&mut self, part: &str, media: &str, bytes: &[u8], name: &str, (x, y, w, h): (f32, f32, f32, f32), (h_rel, v_rel): (&str, &str), rot: f32, behind: bool, id: &mut u32) -> String {
        let rid = self.chapter_image(part, media, bytes);
        let emu = |pt: f32| ((pt * 12700.0).round() as i64).to_string();
        let (cx, cy) = (emu(w), emu(h));
        let rot = ((rot * 60000.0).round() as i64).rem_euclid(21_600_000);
        let n = *id;
        *id += 1;
        let behind = if behind { "1" } else { "0" };
        let z = if behind == "1" { 251_658_240 + n } else { 251_659_264 + n };
        format!(
            r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{z}" behindDoc="{behind}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{h_rel}"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="{v_rel}"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{n}" name="{}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="{}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm rot="{rot}"><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#,
            emu(x),
            emu(y),
            esc(name),
            esc(name)
        )
    }

    /// The page size of the section holding body block `idx` (points).
    fn page_size_at(&self, idx: usize) -> (f32, f32) {
        let secs = self.sections();
        let s = secs.iter().find(|(end, _)| *end >= idx).unwrap_or(secs.last().expect("final section"));
        (s.1.page_w, s.1.page_h)
    }

    /// The narrowest text width of the document's sections (points).
    fn min_text_width(&self) -> f32 {
        self.sections().iter().map(|(_, s)| s.page_w - s.margin_left - s.margin_right - s.gutter).fold(f32::MAX, f32::min).clamp(144.0, 1000.0)
    }
}

// ---------------------------------------------------------------------------
// Styles

fn style_xml(pk: &Pack) -> Vec<(&'static str, String)> {
    let ink = format!(r#"<w:color w:val="{}"/>"#, pk.ink);
    let disp = fonts_xml(pk.display_font);
    let label = fonts_xml(pk.label_font);
    let st = |id: &str, name: &str, next: &str, extra: &str, ppr: &str, rpr: &str| {
        format!(
            r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="{next}"/>{extra}<w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"#
        )
    };
    let centered = r#"<w:ind w:left="0" w:right="0" w:firstLine="0"/><w:jc w:val="center"/>"#;
    vec![
        ("ChapterEmblem", st("ChapterEmblem", "Chapter Emblem", "ChapterLabel", "", &format!(r#"<w:keepNext/><w:spacing w:before="1080" w:after="240" w:line="240" w:lineRule="auto"/>{centered}"#), "")),
        (
            "ChapterLabel",
            st("ChapterLabel", "Chapter Label", "ChapterTitle", "", &format!(r#"<w:keepNext/><w:spacing w:before="120" w:after="120" w:line="240" w:lineRule="auto"/>{centered}"#), &format!(r#"{label}{ink}<w:spacing w:val="30"/><w:sz w:val="22"/><w:szCs w:val="22"/>"#)),
        ),
        (
            "ChapterTitle",
            st(
                "ChapterTitle",
                TITLE_STYLE_NAME,
                "ChapterFirstParagraph",
                "",
                &format!(r#"<w:keepNext/><w:keepLines/><w:spacing w:before="0" w:after="1200" w:line="240" w:lineRule="auto"/>{centered}<w:outlineLvl w:val="0"/>"#),
                &format!(r#"{disp}<w:caps/>{ink}<w:spacing w:val="20"/><w:sz w:val="34"/><w:szCs w:val="34"/>"#),
            ),
        ),
        (
            "ChapterDocLabel",
            st("ChapterDocLabel", "Chapter Document Label", "ChapterTitle", "", &format!(r#"<w:keepNext/><w:spacing w:before="{}" w:after="0" w:line="240" w:lineRule="auto"/>{centered}"#, LABEL_BEFORE), &format!(r#"{}{ink}<w:sz w:val="24"/><w:szCs w:val="24"/>"#, fonts_xml(TYPEWRITER))),
        ),
        ("ChapterFirstParagraph", st("ChapterFirstParagraph", "Chapter First Paragraph", "Normal", "", r#"<w:ind w:firstLine="0"/>"#, "")),
        (
            "ChapterRunningHead",
            st("ChapterRunningHead", "Chapter Running Head", "ChapterRunningHead", "", &format!(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>{centered}"#), &format!(r#"{label}<w:caps/>{ink}<w:spacing w:val="24"/><w:sz w:val="17"/><w:szCs w:val="17"/>"#)),
        ),
        (
            "ChapterPageNumber",
            st(
                "ChapterPageNumber",
                "Chapter Page Number",
                "ChapterPageNumber",
                "",
                &format!(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>{centered}"#),
                &format!(r#"{disp}{}{ink}<w:sz w:val="20"/><w:szCs w:val="20"/>"#, if pk.italic_number { "<w:i/><w:iCs/>" } else { "" }),
            ),
        ),
    ]
}

/// Does this run hold a drawing named `name`?
fn run_has_drawing(i: &model::Inline, names: &[&str]) -> bool {
    let model::Inline::Run(r) = i else { return false };
    r.items.iter().any(|it| matches!(it, model::RunItem::Drawing(d) if d.find_local("docPr").and_then(|p| p.attr("name")).is_some_and(|n| names.contains(&n))))
}

fn inlines_of(x: &str) -> Vec<model::Inline> {
    match parse_block(&format!("<w:p>{x}</w:p>")) {
        Block::Paragraph(p) => p.inlines,
        _ => Vec::new(),
    }
}

fn style_id_of(e: &Element) -> Option<&str> {
    (e.name == "w:style").then(|| e.attr("w:styleId")).flatten()
}

impl Document {
    /// The chapter theme pack in use, if any.
    pub fn chapter_theme(&self) -> Option<&'static Pack> {
        let settings = self.aux_root(opc::REL_SETTINGS);
        let vars = settings.child("w:docVars")?;
        let v = vars.elements().find(|e| e.name == "w:docVar" && e.attr("w:name") == Some(DOC_VAR))?;
        pack(v.attr("w:val")?)
    }

    fn write_chapter_styles(&mut self, pk: &Pack, typography: bool) {
        let mut root = self.aux_root(opc::REL_STYLES);
        for (id, x) in style_xml(pk) {
            root.children.retain(|n| !matches!(n, Node::Element(e) if style_id_of(e) == Some(id)));
            let mut wrapped = xml::parse_str(&format!("<x {W_NS}>{x}</x>")).expect("chapter style").root;
            let e = wrapped.children.drain(..).find_map(|n| if let Node::Element(e) = n { Some(e) } else { None }).expect("style");
            root.children.push(Node::Element(e));
        }
        if typography {
            for n in root.children.iter_mut() {
                let Node::Element(e) = n else { continue };
                match style_id_of(e) {
                    Some("Normal") => {
                        let ppr = e.ensure_child("w:pPr", &["w:name", "w:aliases", "w:basedOn", "w:next", "w:link", "w:autoRedefine", "w:hidden", "w:uiPriority", "w:semiHidden", "w:unhideWhenUsed", "w:qFormat", "w:locked", "w:personal", "w:personalCompose", "w:personalReply", "w:rsid", "w:pPr", "w:rPr", "w:tblPr", "w:trPr", "w:tcPr", "w:tblStylePr"]);
                        ppr.set_child(Element::new("w:spacing").with_attr("w:before", "0").with_attr("w:after", "0").with_attr("w:line", "264").with_attr("w:lineRule", "auto"), PPR_ORDER);
                        ppr.set_child(Element::new("w:ind").with_attr("w:firstLine", "284"), PPR_ORDER);
                        ppr.set_child(Element::new("w:jc").with_attr("w:val", "both"), PPR_ORDER);
                        let rpr = e.ensure_child("w:rPr", &["w:name", "w:aliases", "w:basedOn", "w:next", "w:link", "w:autoRedefine", "w:hidden", "w:uiPriority", "w:semiHidden", "w:unhideWhenUsed", "w:qFormat", "w:locked", "w:personal", "w:personalCompose", "w:personalReply", "w:rsid", "w:pPr", "w:rPr", "w:tblPr", "w:trPr", "w:tcPr", "w:tblStylePr"]);
                        let f = xml::parse_str(&format!("<x {W_NS}>{}</x>", fonts_xml(pk.body_font))).expect("fonts").root;
                        if let Some(rf) = f.elements().next() {
                            rpr.set_child(rf.clone(), RPR_ORDER);
                        }
                    }
                    // Headings and other paragraph styles based on Normal keep their own first line.
                    Some(id) if id.starts_with("Heading") || id == "Title" || id == "Subtitle" || id.starts_with("TOC") || id == "Caption" || id == "Header" || id == "Footer" => {
                        let order = ["w:name", "w:aliases", "w:basedOn", "w:next", "w:link", "w:autoRedefine", "w:hidden", "w:uiPriority", "w:semiHidden", "w:unhideWhenUsed", "w:qFormat", "w:locked", "w:personal", "w:personalCompose", "w:personalReply", "w:rsid", "w:pPr", "w:rPr", "w:tblPr", "w:trPr", "w:tcPr", "w:tblStylePr"];
                        let ppr = e.ensure_child("w:pPr", &order);
                        let mut ind = ppr.child("w:ind").cloned().unwrap_or_else(|| Element::new("w:ind"));
                        if ind.attr("w:hanging").is_none() {
                            ind.set_attr("w:firstLine", "0");
                        }
                        ppr.set_child(ind, PPR_ORDER);
                    }
                    _ => {}
                }
            }
        }
        self.set_aux_root(opc::REL_STYLES, &root);
    }

    fn set_chapter_var(&mut self, id: &str, even_odd: bool) {
        let mut s = self.aux_root(opc::REL_SETTINGS);
        if even_odd {
            s.set_child(Element::new("w:evenAndOddHeaders"), SETTINGS_ORDER);
        }
        let vars = s.ensure_child("w:docVars", SETTINGS_ORDER);
        vars.children.retain(|n| !matches!(n, Node::Element(e) if e.attr("w:name") == Some(DOC_VAR)));
        vars.children.push(Node::Element(Element::new("w:docVar").with_attr("w:name", DOC_VAR).with_attr("w:val", id)));
        self.set_aux_root(opc::REL_SETTINGS, &s);
    }
}

// ---------------------------------------------------------------------------
// Running heads and page numbers

impl Document {
    /// A new, empty header or footer part (not referenced yet).
    fn new_hf_part(&mut self, footer: bool) -> String {
        let (stem, root_tag, rel, ct) = if footer {
            ("footer", "w:ftr", opc::REL_FOOTER, "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml")
        } else {
            ("header", "w:hdr", opc::REL_HEADER, "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml")
        };
        let path = self.package.unique_part_name("word", stem, "xml");
        let shell = xml::parse_str(&format!("<{root_tag} {}/>", crate::template::NS_DECLS)).expect("hdr/ftr shell").root;
        let mut placeholder = shell.clone();
        placeholder.children.push(Node::Element(Element::new("w:p")));
        self.package.set(&path, xml::serialize_document(&placeholder, None));
        self.package.ensure_override_content_type(&path, ct);
        let main = self.main_part.clone();
        let rid = self.package.add_rel(&main, rel, path.trim_start_matches("word/"), false);
        self.rel_targets.insert((main, rid.clone()), (path.clone(), false));
        self.header_footers.insert(rid.clone(), HeaderFooter { part: path, shell, decl: None, blocks: Vec::new(), dirty: true });
        if self.shell.attr("xmlns:r").is_none() {
            self.shell.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
        }
        rid
    }

    /// The header (or footer) of `kind` (default/first/even) the first section uses, created if needed,
    /// and referenced from every section.
    fn shared_hf(&mut self, footer: bool, kind: &str) -> String {
        let tag = if footer { "w:footerReference" } else { "w:headerReference" };
        let existing = self.sectprs_mut().into_iter().find_map(|sp| sp.children_named(tag).find(|r| r.attr("w:type").unwrap_or("default") == kind).and_then(|r| r.attr("r:id")).map(str::to_string));
        let rid = match existing.filter(|r| self.header_footers.contains_key(r)) {
            Some(r) => r,
            None => self.new_hf_part(footer),
        };
        for sp in self.sectprs_mut() {
            sp.children.retain(|n| !matches!(n, Node::Element(e) if e.name == tag && e.attr("w:type").unwrap_or("default") == kind));
            // References lead the sectPr.
            sp.children.insert(0, Node::Element(Element::new(tag).with_attr("w:type", kind).with_attr("r:id", rid.as_str())));
            sp.set_child(Element::new("w:titlePg"), SECTPR_ORDER);
        }
        rid
    }

    /// Replace a header/footer's content (its watermark stays).
    fn set_hf_blocks(&mut self, rid: &str, blocks: Vec<Block>) {
        if let Some(hf) = self.header_footers.get_mut(rid) {
            hf.blocks.retain(|b| model::block_to_xml(b).to_xml().contains("Watermarks"));
            hf.blocks.extend(blocks);
            hf.dirty = true;
        }
    }

    fn running_heads(&mut self, pk: &Pack) {
        let mut id = self.next_drawing_id();
        let tw = self.min_text_width();
        let fl_w = (tw * 0.24).min(100.0);
        // Odd pages: the chapter title between flourishes (flourish line at the capitals' middle).
        let odd = self.shared_hf(false, "default");
        let part = self.header_footers[&odd].part.clone();
        let fl_h = fl_w * 80.0 / 600.0;
        let lower = -(fl_h / 2.0 - 3.0);
        let first_title = self.chapter_titles().into_iter().next().unwrap_or_default();
        let p = format!(
            r#"<w:p><w:pPr><w:pStyle w:val="ChapterRunningHead"/></w:pPr>{}{}{}{}{}</w:p>"#,
            self.piece_run(&part, pk, "flourish-left", fl_w, lower, &mut id),
            text_run("", "   "),
            field("", &format!("STYLEREF  \"{TITLE_STYLE_NAME}\" \\* MERGEFORMAT"), &first_title),
            text_run("", "   "),
            self.piece_run(&part, pk, "flourish", fl_w, lower, &mut id),
        );
        self.set_hf_blocks(&odd, vec![parse_block(&p)]);
        // Even pages: the emblem between flourishes.
        let even = self.shared_hf(false, "even");
        let part = self.header_footers[&even].part.clone();
        let em = 24.0;
        let raise = em / 2.0 - fl_h / 2.0;
        let p = format!(
            r#"<w:p><w:pPr><w:pStyle w:val="ChapterRunningHead"/></w:pPr>{}{}{}{}{}</w:p>"#,
            self.piece_run(&part, pk, "flourish-left", fl_w, raise, &mut id),
            text_run("", " "),
            self.piece_run(&part, pk, "emblem", em, 0.0, &mut id),
            text_run("", " "),
            self.piece_run(&part, pk, "flourish", fl_w, raise, &mut id),
        );
        self.set_hf_blocks(&even, vec![parse_block(&p)]);
        // A chapter's first page: nothing.
        let first = self.shared_hf(false, "first");
        self.set_hf_blocks(&first, vec![parse_block(r#"<w:p><w:pPr><w:pStyle w:val="ChapterRunningHead"/></w:pPr></w:p>"#)]);
    }

    fn page_number_bands(&mut self, pk: &Pack) {
        let mut id = self.next_drawing_id();
        let tw = self.min_text_width();
        let band_w = ((tw - 60.0) / 2.0).min(130.0);
        let band_h = band_w * 60.0 / 600.0;
        let lower = -(band_h / 2.0 - 3.4);
        for kind in ["default", "even", "first"] {
            let rid = self.shared_hf(true, kind);
            let part = self.header_footers[&rid].part.clone();
            let p = format!(
                r#"<w:p><w:pPr><w:pStyle w:val="ChapterPageNumber"/></w:pPr>{}{}{}{}{}</w:p>"#,
                self.piece_run(&part, pk, "band-left", band_w, lower, &mut id),
                text_run("", "  "),
                field("", "PAGE \\* MERGEFORMAT", "1"),
                text_run("", "  "),
                self.piece_run(&part, pk, "band", band_w, lower, &mut id),
            );
            // A page-number gallery part, so Insert ▸ Page Number ▸ Remove finds it.
            let sdt = format!(r#"<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Page Numbers (Bottom of Page)"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{p}</w:sdtContent></w:sdt>"#);
            self.set_hf_blocks(&rid, vec![parse_block(&sdt)]);
        }
    }

    /// The paper texture: a page-sized picture behind the text in every header (or none).
    fn paper_texture(&mut self, pk: &Pack, on: bool) {
        for hf in self.header_footers.values_mut() {
            for b in hf.blocks.iter_mut() {
                if let Block::Paragraph(p) = b {
                    let n = p.inlines.len();
                    p.inlines.retain(|i| !run_has_drawing(i, &[PAPER_NAME]));
                    hf.dirty |= p.inlines.len() != n;
                }
            }
        }
        if !on {
            return;
        }
        let (pw, ph) = self.page_size_at(0);
        let mut id = self.next_drawing_id();
        for kind in ["default", "even", "first"] {
            let rid = self.shared_hf(false, kind);
            let part = self.header_footers[&rid].part.clone();
            let run = self.float_run(&part, &format!("chapter-{}-paper.jpg", pk.id), pk.texture, PAPER_NAME, (0.0, 0.0, pw, ph), ("page", "page"), 0.0, true, &mut id);
            let runs = inlines_of(&run);
            let hf = self.header_footers.get_mut(&rid).expect("shared header");
            let at = hf.blocks.iter().position(|b| matches!(b, Block::Paragraph(_)) && !model::block_to_xml(b).to_xml().contains("Watermarks"));
            match at {
                Some(k) => {
                    if let Block::Paragraph(p) = &mut hf.blocks[k] {
                        for (j, r) in runs.into_iter().enumerate() {
                            p.inlines.insert(j, r);
                        }
                    }
                }
                None => {
                    let mut p = Paragraph::with_style("ChapterRunningHead");
                    p.inlines = runs;
                    hf.blocks.push(Block::Paragraph(p));
                }
            }
            hf.dirty = true;
        }
    }

    /// The found-document opener's pictures: the aged page behind everything and two strips of tape
    /// over the label's top corners (`ind` = the label's left/right indent, `tw` = text width, points).
    fn document_runs(&mut self, pk: &Pack, idx: usize, ind: f32, tw: f32, id: &mut u32) -> String {
        let main = self.main_part.clone();
        let (pw, ph) = self.page_size_at(idx);
        let art = self.float_run(&main, &format!("chapter-{}-document.jpg", pk.id), pk.document, DOCUMENT_NAME, (0.0, 0.0, pw, ph), ("page", "page"), 0.0, true, id);
        // The label opens its page (a new section), LABEL_BEFORE below the top margin: positions from the
        // margin agree in Word, LibreOffice and here (paragraph-relative ones don't).
        let (tw_, th) = (66.0, 20.0);
        let top = LABEL_BEFORE / 20.0;
        let t1 = self.float_run(&main, "chapter-tape.png", TAPE, TAPE_NAME, (ind - tw_ * 0.45, top - 15.0, tw_, th), ("margin", "margin"), -13.0, false, id);
        let t2 = self.float_run(&main, "chapter-tape.png", TAPE, TAPE_NAME, (tw - ind - tw_ * 0.55, top - 13.0, tw_, th), ("margin", "margin"), 11.0, false, id);
        format!("{art}{t1}{t2}")
    }

    /// The text width of the section holding body block `idx` (points).
    fn text_width_at(&self, idx: usize) -> f32 {
        let secs = self.sections();
        let s = &secs.iter().find(|(end, _)| *end >= idx).unwrap_or(secs.last().expect("final section")).1;
        (s.page_w - s.margin_left - s.margin_right - s.gutter).max(144.0)
    }

    /// Apply a chapter theme pack: styles, running heads, page numbers, typography, paper.
    pub fn apply_chapter_theme(&mut self, pk: &Pack, opts: &ThemeOptions) {
        self.write_chapter_styles(pk, opts.typography);
        self.set_chapter_var(pk.id, opts.running_heads);
        if opts.running_heads {
            self.running_heads(pk);
        }
        if opts.page_numbers {
            self.page_number_bands(pk);
        }
        self.paper_texture(pk, opts.texture);
        if opts.paper {
            self.shell.set_child(Element::new("w:background").with_attr("w:color", pk.paper), &["w:background", "w:body"]);
            // Word (and LibreOffice) show a page colour only with this setting.
            let mut st = self.aux_root(opc::REL_SETTINGS);
            st.set_child(Element::new("w:displayBackgroundShape"), SETTINGS_ORDER);
            self.set_aux_root(opc::REL_SETTINGS, &st);
        }
        // Emblems already in the chapters follow the new pack.
        self.restyle_chapter_emblems(pk);
    }

    /// Replace the pictures in Chapter Emblem paragraphs with the pack's emblem.
    fn restyle_chapter_emblems(&mut self, pk: &Pack) {
        let main = self.main_part.clone();
        let mut id = self.next_drawing_id();
        let idx: Vec<usize> = self.body.iter().enumerate().filter(|(_, b)| matches!(b, Block::Paragraph(p) if p.style_id() == Some("ChapterEmblem"))).map(|(i, _)| i).collect();
        for i in idx {
            // Keep each emblem's size (found-document openers use a larger one).
            let w = model::block_to_xml(&self.body[i]).find_local("extent").and_then(|e| e.attr("cx")).and_then(|v| v.parse::<f32>().ok()).map(|cx| cx / 12700.0).unwrap_or(100.0);
            let run = self.piece_run(&main, pk, "emblem", w, 0.0, &mut id);
            let p = format!(r#"<w:p><w:pPr><w:pStyle w:val="ChapterEmblem"/></w:pPr>{run}</w:p>"#);
            let mut nb = parse_block(&p);
            if let (Block::Paragraph(np), Some(Block::Paragraph(old))) = (&mut nb, self.body.get(i)) {
                np.ppr = old.ppr.clone();
            }
            self.body[i] = nb;
        }
        // Found-document labels: the aged page and the tape follow the pack too.
        let labels: Vec<usize> = self.body.iter().enumerate().filter(|(_, b)| matches!(b, Block::Paragraph(p) if p.style_id() == Some("ChapterDocLabel"))).map(|(i, _)| i).collect();
        for i in labels {
            let Some(Block::Paragraph(p)) = self.body.get(i) else { continue };
            let ind = p.ppr.as_ref().and_then(|pp| pp.child("w:ind")).and_then(|e| e.attr("w:left")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / 20.0;
            let tw = self.text_width_at(i);
            let runs = inlines_of(&self.document_runs(pk, i, ind, tw, &mut id));
            if let Some(Block::Paragraph(p)) = self.body.get_mut(i) {
                p.inlines.retain(|x| !run_has_drawing(x, &[DOCUMENT_NAME, TAPE_NAME]));
                for (j, r) in runs.into_iter().enumerate() {
                    p.inlines.insert(j, r);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Chapters

fn is_seq_chapter(instr: &str) -> bool {
    let mut w = instr.split_whitespace();
    w.next().is_some_and(|k| k.eq_ignore_ascii_case("SEQ")) && w.next().is_some_and(|a| a.trim_matches('"').eq_ignore_ascii_case("Chapter"))
}

impl Document {
    /// The titles of the chapters (Chapter Title paragraphs), in order.
    pub fn chapter_titles(&self) -> Vec<String> {
        edit::para_paths(&self.body)
            .into_iter()
            .filter_map(|path| edit::para(self, &Pos::body(path, 0)).filter(|p| p.style_id() == Some("ChapterTitle")).map(|p| p.plain_text().replace('\u{FFFC}', "").trim().to_string()))
            .collect()
    }

    /// Renumber the `SEQ Chapter` fields in document order.
    pub fn renumber_chapters(&mut self) {
        let mut n = 0u32;
        for path in edit::para_paths(&self.body) {
            let Some(p) = edit::para_mut(self, &Story::Body, &path) else { continue };
            let count = crate::references::para_fields(p).iter().filter(|f| is_seq_chapter(f)).count();
            if count == 0 {
                continue;
            }
            let start = n;
            let k = std::cell::Cell::new(0u32);
            crate::references::set_field_results(p, &|instr| {
                is_seq_chapter(instr).then(|| {
                    k.set(k.get() + 1);
                    (start + k.get()).to_string()
                })
            });
            n += count as u32;
        }
    }

    /// Start a chapter at `pos`: section break, emblem, "Chapter N", title, first paragraph with a
    /// drop cap. Applies the pack first if the document has no chapter theme. Returns the caret
    /// position at the start of the chapter's text.
    pub fn insert_chapter(&mut self, pos: &Pos, pk: &Pack, opts: &ChapterOptions, fonts: &FontDb) -> Pos {
        if self.chapter_theme().map(|p| p.id) != Some(pk.id) {
            if self.chapter_theme().is_none() {
                self.apply_chapter_theme(pk, &ThemeOptions::default());
            } else {
                self.write_chapter_styles(pk, false);
            }
        }
        let pos = if pos.story == Story::Body { edit::clamp(self, pos) } else { edit::start_of_doc(self) };
        // The chapter starts at a top-level paragraph: split at the caret if it's inside one.
        let mut i = pos.path[0];
        if pos.path.len() == 1 && pos.off > 0 {
            let next = edit::split_paragraph(self, &pos);
            i = next.path[0];
        }
        // Section break before the chapter (not at the start of the document).
        let kind = if opts.odd_page { "oddPage" } else { "nextPage" };
        if i > 0 {
            let has_sect = |b: Option<&Block>| matches!(b, Some(Block::Paragraph(p)) if p.ppr.as_ref().is_some_and(|pp| pp.child("w:sectPr").is_some()));
            if !has_sect(self.body.get(i - 1)) {
                let sp = self.sectpr_for_block_mut(i).clone();
                if !matches!(self.body.get(i - 1), Some(Block::Paragraph(_))) {
                    self.body.insert(i, Block::Paragraph(Paragraph::new()));
                    i += 1;
                }
                if let Some(Block::Paragraph(p)) = self.body.get_mut(i - 1) {
                    p.ppr_mut().set_child(sp, PPR_ORDER);
                }
            }
            let cur = self.sectpr_for_block_mut(i);
            cur.set_child(Element::new("w:type").with_attr("w:val", kind), SECTPR_ORDER);
            cur.set_child(Element::new("w:titlePg"), SECTPR_ORDER);
        }
        // The opener.
        let main = self.main_part.clone();
        let mut id = self.next_drawing_id();
        let mut blocks = Vec::new();
        if opts.full_page {
            // A taped typewriter label on aged paper, the emblem below it; the text starts on the next page.
            let tw = self.text_width_at(i);
            let box_w = (tw * 0.62).min(270.0);
            let ind = (tw - box_w) / 2.0;
            let tw20 = (ind * 20.0).round() as i64;
            let edge = |side: &str| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="8" w:color="B9A98A"/>"#);
            let boxed = format!(
                r#"<w:pBdr>{}{}{}{}</w:pBdr><w:shd w:val="clear" w:color="auto" w:fill="FFFDF6"/>"#,
                edge("top"),
                edge("left"),
                edge("bottom"),
                edge("right")
            );
            let ind_xml = format!(r#"<w:ind w:left="{tw20}" w:right="{tw20}" w:firstLine="0"/>"#);
            let pics = self.document_runs(pk, i, ind, tw, &mut id);
            let label = format!(
                r#"<w:p><w:pPr><w:pStyle w:val="ChapterDocLabel"/>{boxed}{ind_xml}</w:pPr>{pics}{}{}{}</w:p>"#,
                text_run("", &format!("{} (", opts.label.trim())),
                field("", "SEQ Chapter \\* ARABIC", "1"),
                text_run("", ")")
            );
            blocks.push(parse_block(&label));
            let tt = format!(r#"{}<w:sz w:val="26"/><w:szCs w:val="26"/>"#, fonts_xml(TYPEWRITER));
            blocks.push(parse_block(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="ChapterTitle"/>{boxed}<w:spacing w:before="0" w:after="0"/>{ind_xml}</w:pPr>{}</w:p>"#,
                text_run(&tt, opts.title.trim())
            )));
            let title_at = i + 1;
            if opts.emblem {
                let run = self.piece_run(&main, pk, "emblem", 150.0, 0.0, &mut id);
                blocks.push(parse_block(&format!(r#"<w:p><w:pPr><w:pStyle w:val="ChapterEmblem"/><w:spacing w:before="1440"/></w:pPr>{run}</w:p>"#)));
            }
            return self.finish_chapter(i, blocks, title_at, pk, opts, fonts, true);
        }
        if opts.emblem {
            let run = self.piece_run(&main, pk, "emblem", 100.0, 0.0, &mut id);
            blocks.push(parse_block(&format!(r#"<w:p><w:pPr><w:pStyle w:val="ChapterEmblem"/></w:pPr>{run}</w:p>"#)));
        }
        let label_ppr = if opts.emblem { "" } else { r#"<w:spacing w:before="2160"/>"# };
        let label = format!(
            r#"<w:p><w:pPr><w:pStyle w:val="ChapterLabel"/>{label_ppr}</w:pPr>{}{}</w:p>"#,
            text_run("", &format!("{} ", opts.label.trim())),
            field("", "SEQ Chapter \\* ARABIC", "1")
        );
        blocks.push(parse_block(&label));
        blocks.push(parse_block(&format!(r#"<w:p><w:pPr><w:pStyle w:val="ChapterTitle"/></w:pPr>{}</w:p>"#, text_run("", opts.title.trim()))));
        let title_at = i + blocks.len() - 1;
        self.finish_chapter(i, blocks, title_at, pk, opts, fonts, false)
    }

    /// Put the opener `blocks` at `i`, style the first paragraph after them, renumber, drop cap.
    #[allow(clippy::too_many_arguments)]
    fn finish_chapter(&mut self, i: usize, blocks: Vec<Block>, title_at: usize, pk: &Pack, opts: &ChapterOptions, fonts: &FontDb, new_page: bool) -> Pos {
        let n = blocks.len();
        for (k, b) in blocks.into_iter().enumerate() {
            self.body.insert(i + k, b);
        }
        let first = i + n;
        if first >= self.body.len() || !matches!(self.body.get(first), Some(Block::Paragraph(_))) {
            self.body.insert(first, Block::Paragraph(Paragraph::new()));
        }
        if let Some(Block::Paragraph(p)) = self.body.get_mut(first) {
            p.ppr_mut().set_child(Element::new("w:pStyle").with_attr("w:val", "ChapterFirstParagraph"), PPR_ORDER);
            if new_page {
                p.ppr_mut().set_child(Element::new("w:pageBreakBefore"), PPR_ORDER);
            }
        }
        self.renumber_chapters();
        let has_text = matches!(self.body.get(first), Some(Block::Paragraph(p)) if p.plain_text().chars().next().is_some_and(|c| !c.is_whitespace() && c != '\u{FFFC}'));
        if opts.drop_cap && has_text {
            let text = self.set_drop_cap(first, Some("drop"), 3, 0.0, fonts);
            // The cap paragraph starts the page; the text beside it must not break again.
            if let Some(Block::Paragraph(tp)) = self.body.get_mut(text) {
                tp.ppr_mut().remove_child("w:pageBreakBefore");
            }
            // The cap in the pack's display face and ink.
            if let Some(Block::Paragraph(cap)) = self.body.get_mut(text - 1) {
                for it in cap.inlines.iter_mut() {
                    if let model::Inline::Run(r) = it {
                        let rpr = r.rpr.get_or_insert_with(|| Element::new("w:rPr"));
                        let f = xml::parse_str(&format!("<x {W_NS}>{}</x>", fonts_xml(pk.display_font))).expect("fonts").root;
                        if let Some(rf) = f.elements().next() {
                            rpr.set_child(rf.clone(), RPR_ORDER);
                        }
                        rpr.set_child(Element::new("w:color").with_attr("w:val", pk.ink), RPR_ORDER);
                    }
                }
            }
            return Pos::body(vec![text], 0);
        }
        if opts.title.trim().is_empty() {
            return Pos::body(vec![title_at], 0);
        }
        Pos::body(vec![first], 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_have_art() {
        for p in PACKS {
            for b in [p.emblem, p.flourish, p.band] {
                let (w, h) = png_size(b);
                assert!(w > 100.0 && h > 10.0, "{}", p.id);
            }
        }
    }

    #[test]
    fn seq_chapter_is_recognised() {
        assert!(is_seq_chapter("SEQ Chapter \\* ARABIC"));
        assert!(is_seq_chapter(" seq \"Chapter\" "));
        assert!(!is_seq_chapter("SEQ Figure"));
    }
}
