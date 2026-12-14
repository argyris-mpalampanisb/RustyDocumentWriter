//! Insert → Page Number: styled page-number blocks for headers and footers.
//!
//! The markup mirrors what Word writes for its page-number gallery: a paragraph
//! wrapped in a `w:sdt` carrying `w:docPartObj` (gallery "Page Numbers (Top of
//! Page)" / "Page Numbers (Bottom of Page)"), with a PAGE (and optionally
//! NUMPAGES or STYLEREF) complex field. Most decorations use plain paragraph
//! borders, alignment, tab stops and run formatting rather than drawing shapes, so
//! they survive conversion to other formats (e.g. LibreOffice / ODT) intact. The
//! few that need a shape (Thin Line's taper, Circle, Rounded Tab, the pack
//! flourishes) use generated pictures, never DrawingML shapes.
//!
//! "Book" (and Large Number, when the document has different odd and even pages)
//! puts the number in the outside corner: right on odd pages, left on even ones,
//! through `w:evenAndOddHeaders` and an even-page header/footer.

use crate::document::{Document, HeaderFooter};
use crate::model::{self, Block};
use crate::opc;
use crate::props::{SECTPR_ORDER, SETTINGS_ORDER};
use crate::xml::{self, Element, Node};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
/// Accent 1 of the default Office theme (2023+); used for coloured styles.
const ACCENT: &str = "156082";
const ACCENT_RGB: [u8; 3] = [0x15, 0x60, 0x82];
/// Secondary text ("Page", separators).
const GREY: &str = "7F7F7F";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Top,
    Bottom,
}

impl Place {
    fn gallery(self) -> &'static str {
        match self {
            Place::Top => "Page Numbers (Top of Page)",
            Place::Bottom => "Page Numbers (Bottom of Page)",
        }
    }
    /// The page edge the number sits against; decorative rules go on the side facing the body text.
    fn rule_side(self) -> &'static str {
        match self {
            Place::Top => "bottom",
            Place::Bottom => "top",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
    /// Right on odd pages, left on even pages (when the document has different odd and even pages).
    Outside,
}

/// The gallery's sections.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Simple,
    PageX,
    PageXOfY,
    Decorative,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Simple, Group::PageX, Group::PageXOfY, Group::Decorative];
    pub fn label(self) -> &'static str {
        match self {
            Group::Simple => "Simple",
            Group::PageX => "Page X",
            Group::PageXOfY => "Page X of Y",
            Group::Decorative => "Decorative",
        }
    }
}

/// A gallery entry.
#[derive(Clone, Copy, Debug)]
pub struct PnStyle {
    pub id: &'static str,
    pub name: &'static str,
    pub group: Group,
    pub align: Align,
}

const fn st(id: &'static str, name: &'static str, group: Group, align: Align) -> PnStyle {
    PnStyle { id, name, group, align }
}

/// Word's Thick Line draws a tapered shape above the number; here both rules are
/// paragraph borders so they convert to ODT (LibreOffice has no styled page numbers).
pub const STYLES: &[PnStyle] = &[
    st("plain_left", "Plain Number Left", Group::Simple, Align::Left),
    st("plain_center", "Plain Number Center", Group::Simple, Align::Center),
    st("plain_right", "Plain Number Right", Group::Simple, Align::Right),
    st("brackets", "Brackets", Group::Simple, Align::Center),
    st("dashes", "Dashes", Group::Simple, Align::Center),
    st("dots", "Dots", Group::Simple, Align::Center),
    st("pipes", "Pipes", Group::Simple, Align::Center),
    st("thin_line", "Thin Line", Group::Simple, Align::Center),
    st("thick_line", "Thick Line", Group::Simple, Align::Center),
    st("page_x", "Page X", Group::PageX, Align::Right),
    st("side_bar", "Side Bar", Group::PageX, Align::Right),
    st("running", "Running Title", Group::PageX, Align::Center),
    st("x_of_y_bold", "Bold Numbers", Group::PageXOfY, Align::Center),
    st("x_of_y_accent", "Accent Bar", Group::PageXOfY, Align::Right),
    st("x_slash_y", "Slash", Group::PageXOfY, Align::Center),
    st("circle", "Circle", Group::Decorative, Align::Center),
    st("rounded_tab", "Rounded Tab", Group::Decorative, Align::Right),
    st("accent_block", "Accent Block", Group::Decorative, Align::Right),
    st("big_corner", "Large Number", Group::Decorative, Align::Outside),
    st("book", "Book (Outside Corners)", Group::Decorative, Align::Outside),
    st("flourish_explorer", "Flourish: Explorer's Journal", Group::Decorative, Align::Center),
    st("flourish_clockwork", "Flourish: Clockwork", Group::Decorative, Align::Center),
    st("flourish_seafarer", "Flourish: Seafarer", Group::Decorative, Align::Center),
    st("flourish_keys", "Flourish: Keys & Doors", Group::Decorative, Align::Center),
];

pub fn style(id: &str) -> Option<&'static PnStyle> {
    STYLES.iter().find(|s| s.id == id)
}

impl PnStyle {
    /// The chapter theme pack whose band frames the number (the Flourish styles).
    pub fn pack(&self) -> Option<&'static crate::chapters::Pack> {
        crate::chapters::pack(self.id.strip_prefix("flourish_")?)
    }
}

/// Number formats offered by "Format Page Numbers": (w:fmt value, label).
pub const FORMATS: &[(&str, &str)] = &[
    ("decimal", "1, 2, 3, …"),
    ("numberInDash", "- 1 -, - 2 -, …"),
    ("decimalZero", "01, 02, 03, …"),
    ("lowerRoman", "i, ii, iii, …"),
    ("upperRoman", "I, II, III, …"),
    ("lowerLetter", "a, b, c, …"),
    ("upperLetter", "A, B, C, …"),
    ("ordinal", "1st, 2nd, 3rd, …"),
    ("cardinalText", "One, Two, Three, …"),
];

/// Words the styles write into the document, in the interface language.
#[derive(Clone, Debug)]
pub struct Words {
    pub page: String,
    pub of: String,
}

impl Default for Words {
    fn default() -> Self {
        Words { page: "Page".into(), of: "of".into() }
    }
}

/// Everything a style needs besides its id and place.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    /// This is the even-page header/footer of a document with different odd and even pages.
    pub even: bool,
    /// Text width of the section (points): tab stops and picture positions.
    pub text_w: f32,
    /// Picture runs (`<w:r>…</w:r>` or a drawing element for Thin Line) the style places.
    pub pics: Vec<String>,
    pub words: Words,
    /// Running Title: the style STYLEREF looks up, and the text shown until the fields update.
    pub title_style: String,
    pub title_cached: String,
    /// Colour of the accented parts (hex); None = the theme's Accent 1 of the default Office theme.
    pub accent: Option<String>,
}

fn run(rpr: &str, inner: &str) -> String {
    format!("<w:r>{}{inner}</w:r>", if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") })
}

fn text(rpr: &str, t: &str) -> String {
    run(rpr, &format!(r#"<w:t xml:space="preserve">{}</w:t>"#, xml_escape(t)))
}

fn xml_escape(s: &str) -> String {
    let mut o = String::new();
    xml::escape_text(s, &mut o);
    o
}

/// A complex field (begin / instr / separate / cached result / end), as Word writes it.
fn field(rpr: &str, instr: &str, cached: &str) -> String {
    [
        run(rpr, r#"<w:fldChar w:fldCharType="begin"/>"#),
        run(rpr, &format!(r#"<w:instrText xml:space="preserve"> {} \* MERGEFORMAT </w:instrText>"#, xml_escape(instr))),
        run(rpr, r#"<w:fldChar w:fldCharType="separate"/>"#),
        text(rpr, cached),
        run(rpr, r#"<w:fldChar w:fldCharType="end"/>"#),
    ]
    .concat()
}

fn border(side: &str, sz: u32, color: &str) -> String {
    format!(r#"<w:{side} w:val="single" w:sz="{sz}" w:space="4" w:color="{color}"/>"#)
}

fn color(hex: &str) -> String {
    format!(r#"<w:color w:val="{hex}"/>"#)
}

fn size(half_pts: u32) -> String {
    format!(r#"<w:sz w:val="{half_pts}"/><w:szCs w:val="{half_pts}"/>"#)
}

fn fonts(face: &str) -> String {
    let f = xml_escape(face);
    format!(r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:cs="{f}"/>"#)
}

const BOLD: &str = "<w:b/><w:bCs/>";
const ITALIC: &str = "<w:i/><w:iCs/>";

/// Thin Line's tapered rule. Thickness in points at the ends and at the centre.
const TAPER_END_PT: f32 = 0.25;
const TAPER_MID_PT: f32 = 1.0;
/// Raster resolution of the generated pictures (print quality).
const PIC_DPI: f32 = 600.0;
const TAPER_RGB: [u8; 3] = [0xA6, 0xA6, 0xA6];
pub const TAPER_PART: &str = "word/media/pagenum-thin-line.png";
pub const CIRCLE_PART: &str = "word/media/pagenum-circle.png";
pub const TAB_PART: &str = "word/media/pagenum-tab.png";
/// Circle diameter and the rounded tab's size (points).
const CIRCLE_PT: f32 = 22.0;
const TAB_W_PT: f32 = 40.0;
const TAB_H_PT: f32 = 20.0;
/// The number line of the Circle and Rounded Tab styles has this exact height (points); the
/// picture is centred on it.
const BADGE_LINE_PT: f32 = 14.0;

/// Height of the taper image in points (a little more than the thickest point, for anti-aliasing).
pub fn taper_height_pt() -> f32 {
    TAPER_MID_PT + 0.2
}

fn png(img: image::RgbaImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).expect("png encode");
    out.into_inner()
}

/// Render the tapered rule as an anti-aliased PNG on a transparent background.
/// The thickness swells smoothly (a sine profile) from `TAPER_END_PT` at both ends
/// to `TAPER_MID_PT` in the middle.
pub fn taper_png(w_pt: f32) -> Vec<u8> {
    let px_per_pt = PIC_DPI / 72.0;
    let w = (w_pt * px_per_pt).round().max(2.0) as u32;
    let h = (taper_height_pt() * px_per_pt).ceil() as u32;
    let cy = h as f32 / 2.0;
    // Transparent pixels carry the line colour (not black) so scaling never darkens the edges.
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([TAPER_RGB[0], TAPER_RGB[1], TAPER_RGB[2], 0]));
    for x in 0..w {
        let t = (x as f32 + 0.5) / w as f32;
        let thick = (TAPER_END_PT + (TAPER_MID_PT - TAPER_END_PT) * (std::f32::consts::PI * t).sin()) * px_per_pt;
        let (top, bot) = (cy - thick / 2.0, cy + thick / 2.0);
        for y in 0..h {
            // Coverage = overlap of the pixel row with [top, bot].
            let cov = ((bot.min(y as f32 + 1.0) - top.max(y as f32)).clamp(0.0, 1.0) * 255.0).round() as u8;
            img.get_pixel_mut(x, y)[3] = cov;
        }
    }
    png(img)
}

/// A filled rounded rectangle (`r_pt` = half the height: a pill; a square with r = half: a circle),
/// anti-aliased, on a transparent background.
pub fn badge_png(w_pt: f32, h_pt: f32, r_pt: f32, rgb: [u8; 3]) -> Vec<u8> {
    let s = PIC_DPI / 72.0;
    let (w, h) = ((w_pt * s).round() as u32, (h_pt * s).round() as u32);
    let (hx, hy, r) = (w as f32 / 2.0, h as f32 / 2.0, (r_pt * s).min(w.min(h) as f32 / 2.0));
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([rgb[0], rgb[1], rgb[2], 0]));
    for y in 0..h {
        for x in 0..w {
            // Signed distance to the rounded rectangle (negative inside).
            let qx = (x as f32 + 0.5 - hx).abs() - (hx - r);
            let qy = (y as f32 + 0.5 - hy).abs() - (hy - r);
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            img.get_pixel_mut(x, y)[3] = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    png(img)
}

/// A floating picture behind the text, aligned (`left`/`center`/`right`) in the margins and
/// `v_off` points below the top of its paragraph. Never wraps text.
fn float_pic(rid: &str, w_pt: f32, h_pt: f32, id: u32, name: &str, h_align: &str, v_off: f32) -> String {
    let emu = |pt: f32| (pt * 12700.0).round() as i64;
    let (cx, cy) = (emu(w_pt), emu(h_pt));
    let name = xml_escape(name);
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{z}" behindDoc="1" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:align>{h_align}</wp:align></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="{name}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#,
        emu(v_off),
        z = 251_658_240 + id,
    )
}

/// A paragraph holding just the tapered rule (`drawing`, an inline picture), centred, with a tiny
/// font so the line box is barely taller than the picture.
fn taper_para(drawing: &str, h_pt: f32, place: Place) -> String {
    let gap = 80;
    // Exact line height a little above the picture's height, so Word and LibreOffice agree:
    // LibreOffice ignores the tiny font size on a picture-only line and would use the default size.
    let line = ((h_pt + 1.8) * 20.0).round() as i32;
    let spacing = match place {
        Place::Bottom => format!(r#"<w:spacing w:before="0" w:after="{gap}" w:line="{line}" w:lineRule="exact"/>"#),
        Place::Top => format!(r#"<w:spacing w:before="{gap}" w:after="0" w:line="{line}" w:lineRule="exact"/>"#),
    };
    let tiny = size(2);
    format!(r#"<w:p><w:pPr>{spacing}<w:jc w:val="center"/><w:rPr>{tiny}</w:rPr></w:pPr><w:r><w:rPr>{tiny}</w:rPr>{drawing}</w:r></w:p>"#)
}

/// The `w:sdt` block for one gallery entry. Styles with pictures take them from `c.pics`
/// (Thin Line falls back to a plain border without one).
pub fn block_xml(st: &PnStyle, place: Place, c: &Ctx) -> String {
    let align = match st.align {
        Align::Outside if c.even => Align::Left,
        Align::Outside => Align::Right,
        a => a,
    };
    let jc = match align {
        Align::Left => "left",
        Align::Center => "center",
        _ => "right",
    };
    let side = place.rule_side();
    let acc = c.accent.as_deref().unwrap_or(ACCENT);
    let pic = |i: usize| c.pics.get(i).cloned().unwrap_or_default();
    let taper = (st.id == "thin_line").then(|| c.pics.first()).flatten();
    let pbdr = match st.id {
        "thin_line" if taper.is_none() => border(side, 4, "A6A6A6"),
        "thick_line" => border(side, 24, acc),
        "x_of_y_accent" => border(side, 18, acc),
        "book" => border(side, 4, "BFBFBF"),
        _ => String::new(),
    };
    let pbdr = if pbdr.is_empty() { pbdr } else { format!("<w:pBdr>{pbdr}</w:pBdr>") };
    // Borders span indent to indent: the fallback Thin Line is inset 1" (1440 twips) on each side.
    let ind = if st.id == "thin_line" && taper.is_none() { r#"<w:ind w:left="1440" w:right="1440"/>"# } else { "" };
    let badge = matches!(st.id, "circle" | "rounded_tab");
    let line = if badge { format!(r#"w:line="{}" w:lineRule="exact""#, (BADGE_LINE_PT * 20.0) as i32) } else { r#"w:line="240" w:lineRule="auto""#.to_string() };
    // Rounded Tab: the number is centred on the tab with a centre tab stop.
    let (jc, tabs) = if st.id == "rounded_tab" {
        let pos = ((c.text_w - TAB_W_PT / 2.0).max(36.0) * 20.0).round() as i32;
        ("left", format!(r#"<w:tabs><w:tab w:val="center" w:pos="{pos}"/></w:tabs>"#))
    } else {
        (jc, String::new())
    };
    let ppr = format!(r#"<w:pPr>{pbdr}{tabs}<w:spacing w:before="0" w:after="0" {line}/>{ind}<w:jc w:val="{jc}"/></w:pPr>"#);
    let page = |rpr: &str| field(rpr, "PAGE", "1");
    let pages = |rpr: &str| field(rpr, "NUMPAGES", "1");
    let grey = color(GREY);
    let accent = color(acc);
    let white_bold = format!("{BOLD}{}{}", color("FFFFFF"), size(20));
    let w = &c.words;
    let body = match st.id {
        "brackets" => format!("{}{}{}", text("", "["), page(""), text("", "]")),
        "dashes" => format!("{}{}{}", text("", "— "), page(""), text("", " —")),
        "dots" => format!("{}{}{}", text(&grey, "•  "), page(""), text(&grey, "  •")),
        "pipes" => format!("{}{}{}", text(&grey, "|  "), page(""), text(&grey, "  |")),
        "thick_line" => page(&format!("{BOLD}{accent}")),
        "page_x" => format!("{}{}", text("", &format!("{} ", w.page)), page("")),
        "side_bar" => format!("{}{}{}", text(&grey, &w.page), text(&format!("{BOLD}{accent}"), "  |  "), page(BOLD)),
        "running" => format!(
            "{}{}{}",
            field(&format!("{ITALIC}{grey}"), &format!("STYLEREF  \"{}\"", c.title_style), &c.title_cached),
            text(&grey, "  ·  "),
            page("")
        ),
        "x_of_y_bold" => format!("{}{}{}{}", text("", &format!("{} ", w.page)), page(BOLD), text("", &format!(" {} ", w.of)), pages(BOLD)),
        "x_of_y_accent" => format!("{}{}{}{}", text(&accent, &format!("{} ", w.page)), page(&format!("{BOLD}{accent}")), text(&accent, &format!(" {} ", w.of)), pages(&accent)),
        "x_slash_y" => format!("{}{}{}", page(""), text(&grey, " / "), pages("")),
        "circle" => format!("{}{}", pic(0), page(&white_bold)),
        "rounded_tab" => format!("{}{}{}", pic(0), run("", "<w:tab/>"), page(&white_bold)),
        "accent_block" => {
            let rpr = format!(r#"{BOLD}{}<w:shd w:val="clear" w:color="auto" w:fill="{acc}"/>"#, color("FFFFFF"));
            format!("{}{}{}", text(&rpr, "\u{a0}\u{a0}"), page(&rpr), text(&rpr, "\u{a0}\u{a0}"))
        }
        "big_corner" => page(&format!("{accent}{}", size(56))),
        "book" => page(&format!("{}{}", color("404040"), size(22))),
        id if id.starts_with("flourish_") => {
            let rpr = match st.pack() {
                Some(pk) => format!("{}{}{}{}", fonts(pk.display_font), if pk.italic_number { ITALIC } else { "" }, color(pk.ink), size(24)),
                None => String::new(),
            };
            format!("{}{}{}{}{}", pic(0), text("", "  "), page(&rpr), text("", "  "), pic(1))
        }
        _ => page(""),
    };
    let number = format!("<w:p>{ppr}{body}</w:p>");
    let content = match taper {
        Some(d) => {
            let t = taper_para(d, taper_height_pt(), place);
            match place {
                // The rule faces the body text: above a footer number, below a header number.
                Place::Bottom => format!("{t}{number}"),
                Place::Top => format!("{number}{t}"),
            }
        }
        None => number,
    };
    format!(
        r#"<w:sdt {W_NS}><w:sdtPr><w:docPartObj><w:docPartGallery w:val="{}"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{content}</w:sdtContent></w:sdt>"#,
        place.gallery()
    )
}

pub fn block(st: &PnStyle, place: Place, c: &Ctx) -> Block {
    let mut root = xml::parse_str(&block_xml(st, place, c)).expect("page number template must parse").root;
    root.remove_attr("xmlns:w");
    model::parse_block(&root)
}

/// True if this block is (or contains) a page number: a PAGE field or a page-number gallery part.
pub fn is_page_number_block(b: &Block) -> bool {
    let x = model::block_to_xml(b);
    let mut gal = Vec::new();
    x.find_all_local("docPartGallery", &mut gal);
    if gal.iter().any(|g| g.attr("w:val").is_some_and(|v| v.starts_with("Page Numbers"))) {
        return true;
    }
    let mut instr = Vec::new();
    x.find_all_local("instrText", &mut instr);
    let mut simple = Vec::new();
    x.find_all_local("fldSimple", &mut simple);
    let is_page = |s: &str| {
        let kw = s.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
        kw == "PAGE" || kw == "NUMPAGES" || kw == "SECTIONPAGES"
    };
    instr.iter().any(|e| is_page(&e.text())) || simple.iter().any(|e| e.attr("w:instr").is_some_and(is_page))
}

impl Document {
    /// Every sectPr in the document, in order (body section breaks, then the final one).
    pub(crate) fn sectprs_mut(&mut self) -> Vec<&mut Element> {
        let mut out: Vec<&mut Element> = Vec::new();
        for b in self.body.iter_mut() {
            if let Block::Paragraph(p) = b {
                if let Some(sp) = p.ppr.as_mut().and_then(|pp| pp.child_mut("w:sectPr")) {
                    out.push(sp);
                }
            }
        }
        out.push(&mut self.final_sectpr);
        out
    }

    /// rIds of the default (odd/all pages), first-page and even-page headers or footers
    /// referenced anywhere in the document.
    pub(crate) fn hf_rids(&mut self, footer: bool) -> Vec<String> {
        let tag = if footer { "w:footerReference" } else { "w:headerReference" };
        let mut out: Vec<String> = Vec::new();
        for sp in self.sectprs_mut() {
            for r in sp.children_named(tag) {
                if let Some(id) = r.attr("r:id") {
                    if !out.iter().any(|x| x == id) {
                        out.push(id.to_string());
                    }
                }
            }
        }
        out.retain(|id| self.header_footers.contains_key(id));
        out
    }

    /// Create an empty header/footer part and reference it as the default one of the first section.
    pub(crate) fn create_hf(&mut self, footer: bool) -> String {
        let (stem, root_tag, rel, ct) = if footer {
            ("footer", "w:ftr", opc::REL_FOOTER, "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml")
        } else {
            ("header", "w:hdr", opc::REL_HEADER, "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml")
        };
        let path = self.package.unique_part_name("word", stem, "xml");
        let shell = xml::parse_str(&format!("<{root_tag} {}/>", crate::template::NS_DECLS)).expect("hdr/ftr shell").root;
        // Reserve the part name right away with valid (empty) content.
        let mut placeholder = shell.clone();
        placeholder.children.push(Node::Element(Element::new("w:p")));
        self.package.set(&path, xml::serialize_document(&placeholder, None));
        self.package.ensure_override_content_type(&path, ct);
        let main = self.main_part.clone();
        let rid = self.package.add_rel(&main, rel, path.trim_start_matches("word/"), false);
        self.rel_targets.insert((main, rid.clone()), (path.clone(), false));
        self.header_footers.insert(rid.clone(), HeaderFooter { part: path, shell, decl: None, blocks: Vec::new(), dirty: true });
        // The document root must declare the r: prefix used by the reference.
        if self.shell.attr("xmlns:r").is_none() {
            self.shell.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
        }
        let tag = if footer { "w:footerReference" } else { "w:headerReference" };
        let reference = Element::new(tag).with_attr("w:type", "default").with_attr("r:id", rid.as_str());
        let first = self.sectprs_mut().into_iter().next().expect("final sectPr always exists");
        // References lead the sectPr; headers before footers.
        let idx = first
            .children
            .iter()
            .rposition(|n| matches!(n, Node::Element(e) if e.name == "w:headerReference" || (footer && e.name == "w:footerReference")))
            .map(|i| i + 1)
            .unwrap_or(0);
        first.children.insert(idx, Node::Element(reference));
        rid
    }

    /// The headers (or footers) referenced anywhere in the document with their kind
    /// (`default`, `first`, `even`), each part once (its first reference wins).
    fn hf_refs(&mut self, footer: bool) -> Vec<(String, String)> {
        let tag = if footer { "w:footerReference" } else { "w:headerReference" };
        let mut out: Vec<(String, String)> = Vec::new();
        for sp in self.sectprs_mut() {
            for r in sp.children_named(tag) {
                if let Some(id) = r.attr("r:id")
                    && !out.iter().any(|x| x.0 == id)
                {
                    out.push((id.to_string(), r.attr("w:type").unwrap_or("default").to_string()));
                }
            }
        }
        out.retain(|(id, _)| self.header_footers.contains_key(id));
        out
    }

    /// Does the document have different odd and even pages (`w:evenAndOddHeaders`)?
    pub fn even_and_odd_pages(&self) -> bool {
        self.aux_root(opc::REL_SETTINGS).child("w:evenAndOddHeaders").is_some_and(|e| e.attr("w:val").is_none_or(|v| !matches!(v, "0" | "false" | "off")))
    }

    /// Turn on different odd and even pages, keeping what the pages showed: every section that has
    /// a default header (or footer) of the other kind and no even one shows the same part on even pages.
    /// For `footer`'s own kind, sections get an even part of their own (a copy of the default part's
    /// text, without its pictures), which the caller then fills.
    fn turn_on_even_pages(&mut self, footer: bool) {
        let mut s = self.aux_root(opc::REL_SETTINGS);
        s.set_child(Element::new("w:evenAndOddHeaders"), SETTINGS_ORDER);
        self.set_aux_root(opc::REL_SETTINGS, &s);
        for own in [false, true] {
            let ftr = if own { footer } else { !footer };
            let tag = if ftr { "w:footerReference" } else { "w:headerReference" };
            // default rId → even rId made for it (one per default part).
            let mut made: Vec<(String, String)> = Vec::new();
            let n = self.sectprs_mut().len();
            for i in 0..n {
                let (default, even) = {
                    let v = self.sectprs_mut();
                    let sp = &*v[i];
                    let of = |kind: &str| sp.children_named(tag).find(|r| r.attr("w:type").unwrap_or("default") == kind).and_then(|r| r.attr("r:id")).map(str::to_string);
                    (of("default"), of("even"))
                };
                let Some(default) = default else { continue };
                if even.as_ref().is_some_and(|e| !own || *e != default) {
                    continue;
                }
                let rid = if !own {
                    default.clone()
                } else if let Some((_, r)) = made.iter().find(|(d, _)| *d == default) {
                    r.clone()
                } else {
                    let r = self.new_hf_part(ftr);
                    // Text-only content of the default part (no relationships to copy).
                    let keep: Vec<Block> = self.header_footers.get(&default).map(|hf| {
                        hf.blocks
                            .iter()
                            .filter(|b| !is_page_number_block(b))
                            .filter(|b| {
                                let x = model::block_to_xml(b).to_xml();
                                !x.contains("r:embed") && !x.contains("r:id") && !x.contains("r:link")
                            })
                            .cloned()
                            .collect()
                    }).unwrap_or_default();
                    if let Some(hf) = self.header_footers.get_mut(&r) {
                        hf.blocks = keep;
                    }
                    made.push((default.clone(), r.clone()));
                    r
                };
                let mut v = self.sectprs_mut();
                let sp = &mut *v[i];
                sp.children.retain(|n| !matches!(n, Node::Element(e) if e.name == tag && e.attr("w:type") == Some("even")));
                let at = sp.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == tag)).unwrap_or(0);
                sp.children.insert(at, Node::Element(Element::new(tag).with_attr("w:type", "even").with_attr("r:id", rid.as_str())));
            }
        }
    }

    /// Insert a page number in the given style at the top or bottom of every page.
    /// Replaces any existing page number in those headers/footers; other content is kept.
    pub fn insert_page_number(&mut self, st: &PnStyle, place: Place) {
        self.insert_page_number_with(st, place, &Words::default());
    }

    /// `insert_page_number` with the words ("Page", "of") in the interface language.
    pub fn insert_page_number_with(&mut self, st: &PnStyle, place: Place, words: &Words) {
        self.insert_page_number_colored(st, place, words, None);
    }

    /// `insert_page_number_with` in an accent colour of its own (hex), e.g. a page style's.
    pub fn insert_page_number_colored(&mut self, st: &PnStyle, place: Place, words: &Words, accent: Option<&str>) {
        let accent_rgb = accent.and_then(crate::props::Color::from_hex).map(|c| [c.0, c.1, c.2]).unwrap_or(ACCENT_RGB);
        let footer = place == Place::Bottom;
        // A page number lives in one place: clear numbers from the other side first.
        self.remove_page_numbers_in(!footer);
        if self.hf_refs(footer).is_empty() {
            self.create_hf(footer);
        }
        if st.id == "book" {
            self.turn_on_even_pages(footer);
        }
        let even_odd = self.even_and_odd_pages();
        let text_w = {
            let sect = self.sections();
            let s = &sect.last().expect("final section").1;
            (s.page_w - s.margin_left - s.margin_right - s.gutter).max(72.0)
        };
        // 2" shorter than the text width (1" trimmed from each end), never under 1".
        let taper_w = (text_w - 144.0).max(72.0);
        let (title_style, title_cached) = self.running_title();
        let mut id = self.next_drawing_id();
        for (rid, kind) in self.hf_refs(footer) {
            let part = self.header_footers[&rid].part.clone();
            let mut pics = Vec::new();
            match st.id {
                "thin_line" => {
                    let r = self.ensure_media(&part, TAPER_PART, taper_png(taper_w));
                    let mut d = crate::edit::image_drawing(&r, taper_w, taper_height_pt(), id, "Thin Line");
                    d.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
                    pics.push(d.to_xml());
                    id += 1;
                }
                "circle" => {
                    let r = self.ensure_media(&part, CIRCLE_PART, badge_png(CIRCLE_PT, CIRCLE_PT, CIRCLE_PT / 2.0, accent_rgb));
                    pics.push(float_pic(&r, CIRCLE_PT, CIRCLE_PT, id, "Page Number Circle", "center", (BADGE_LINE_PT - CIRCLE_PT) / 2.0));
                    id += 1;
                }
                "rounded_tab" => {
                    let r = self.ensure_media(&part, TAB_PART, badge_png(TAB_W_PT, TAB_H_PT, 6.0, accent_rgb));
                    pics.push(float_pic(&r, TAB_W_PT, TAB_H_PT, id, "Page Number Tab", "right", (BADGE_LINE_PT - TAB_H_PT) / 2.0));
                    id += 1;
                }
                _ => {
                    if let Some(pk) = st.pack() {
                        let band_w = ((text_w - 60.0) / 2.0).min(110.0);
                        let band_h = band_w * 60.0 / 600.0;
                        let lower = -(band_h / 2.0 - 3.4);
                        pics.push(self.piece_run(&part, pk, "band-left", band_w, lower, &mut id));
                        pics.push(self.piece_run(&part, pk, "band", band_w, lower, &mut id));
                    }
                }
            }
            let c = Ctx { even: even_odd && kind == "even", text_w, pics, words: words.clone(), title_style: title_style.clone(), title_cached: title_cached.clone(), accent: accent.map(str::to_string) };
            let hf = self.header_footers.get_mut(&rid).expect("rid checked");
            hf.blocks.retain(|b| !is_page_number_block(b));
            // Drop leftover empty paragraphs so the footer doesn't grow with each insert.
            hf.blocks.retain(|b| !matches!(b, Block::Paragraph(p) if p.plain_text().trim().is_empty() && !model::block_to_xml(b).to_xml().contains("w:drawing")));
            let blk = block(st, place, &c);
            match place {
                Place::Top => hf.blocks.insert(0, blk),
                Place::Bottom => hf.blocks.push(blk),
            }
            hf.dirty = true;
        }
    }

    /// What Running Title looks up: the chapter titles of a chapter-themed document, otherwise
    /// Heading 1; and the first such title (shown until the fields update).
    fn running_title(&self) -> (String, String) {
        let chapters = self.chapter_titles();
        if self.chapter_theme().is_some() || !chapters.is_empty() {
            return (crate::chapters::TITLE_STYLE_NAME.to_string(), chapters.into_iter().next().unwrap_or_default());
        }
        let first = self.body.iter().find_map(|b| match b {
            Block::Paragraph(p) if p.style_id() == Some("Heading1") => Some(p.plain_text().trim().to_string()),
            _ => None,
        });
        ("Heading 1".to_string(), first.unwrap_or_default())
    }

    /// Store a generated picture at `media` and make sure `part` has a relationship to it.
    fn ensure_media(&mut self, part: &str, media: &str, bytes: Vec<u8>) -> String {
        self.package.set(media, bytes.clone());
        self.package.ensure_default_content_type("png", "image/png");
        self.images.insert(media.to_string(), std::sync::Arc::new(bytes));
        let existing = self
            .package
            .rels(part)
            .into_iter()
            .find(|r| r.rel_type == opc::REL_IMAGE && !r.external && opc::Package::resolve_target(part, &r.target) == media);
        let rid = match existing {
            Some(r) => r.id,
            None => {
                // Header/footer parts live in word/, next to media/.
                let target = media.trim_start_matches("word/");
                self.package.add_rel(part, opc::REL_IMAGE, target, false)
            }
        };
        self.rel_targets.insert((part.to_string(), rid.clone()), (media.to_string(), false));
        rid
    }

    fn remove_page_numbers_in(&mut self, footer: bool) -> usize {
        let mut n = 0;
        for rid in self.hf_rids(footer) {
            let hf = self.header_footers.get_mut(&rid).expect("rid checked");
            let before = hf.blocks.len();
            hf.blocks.retain(|b| !is_page_number_block(b));
            if hf.blocks.len() != before {
                n += before - hf.blocks.len();
                hf.dirty = true;
            }
            if hf.blocks.is_empty() {
                hf.blocks.push(Block::Paragraph(model::Paragraph::new()));
            }
        }
        n
    }

    /// Remove page numbers from all headers and footers. Returns how many blocks were removed.
    pub fn remove_page_numbers(&mut self) -> usize {
        self.remove_page_numbers_in(true) + self.remove_page_numbers_in(false)
    }

    /// Set the page-number format (w:pgNumType/@w:fmt) of every section.
    pub fn set_page_number_format(&mut self, fmt: &str) {
        for sp in self.sectprs_mut() {
            let el = sp.ensure_child("w:pgNumType", SECTPR_ORDER);
            if fmt == "decimal" {
                el.remove_attr("w:fmt");
            } else {
                el.set_attr("w:fmt", fmt);
            }
        }
    }

    /// The page-number format of the last section (what the UI shows as current).
    pub fn page_number_format(&self) -> String {
        self.final_sectpr.child("w:pgNumType").and_then(|e| e.attr("w:fmt")).unwrap_or("decimal").to_string()
    }

    /// Does any header or footer contain a page number?
    pub fn has_page_numbers(&self) -> bool {
        self.header_footers.values().any(|hf| hf.blocks.iter().any(is_page_number_block))
    }
}

impl Document {
    /// The number the pages of the section holding body block `idx` start at, if it restarts
    /// (`w:pgNumType/@w:start`); None = continue from the previous section.
    pub fn page_number_start(&self, idx: usize) -> Option<i32> {
        let secs = self.sections();
        secs.iter().find(|(end, _)| *end >= idx).unwrap_or(secs.last().expect("final section")).1.pg_num_start
    }

    /// Restart the page numbers of the section holding body block `idx` at `start`, or continue
    /// from the previous section (None).
    pub fn set_page_number_start(&mut self, idx: usize, start: Option<i32>) {
        let sp = self.sectpr_for_block_mut(idx);
        match start {
            Some(n) => {
                sp.ensure_child("w:pgNumType", SECTPR_ORDER).set_attr("w:start", n.max(0).to_string());
            }
            None => {
                if let Some(e) = sp.child_mut("w:pgNumType") {
                    e.remove_attr("w:start");
                }
                // An empty pgNumType says nothing: drop it.
                sp.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "w:pgNumType" && e.attrs.is_empty() && e.children.is_empty()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_ctx() -> Ctx {
        Ctx { text_w: 468.0, pics: vec![r#"<w:r><w:t>pic</w:t></w:r>"#.into(), r#"<w:r><w:t>pic</w:t></w:r>"#.into()], ..Default::default() }
    }

    #[test]
    fn every_style_parses_and_is_detected() {
        for st in STYLES {
            for place in [Place::Top, Place::Bottom] {
                let b = block(st, place, &dummy_ctx());
                assert!(is_page_number_block(&b), "{} {:?}", st.id, place);
            }
        }
        // Ids are unique; every flourish has its pack.
        for (i, a) in STYLES.iter().enumerate() {
            assert!(STYLES[i + 1..].iter().all(|b| b.id != a.id), "duplicate {}", a.id);
            assert_eq!(a.id.starts_with("flourish_"), a.pack().is_some(), "{}", a.id);
        }
    }

    #[test]
    fn every_style_inserts_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("rdw-pn-all-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for st in STYLES {
            for place in [Place::Top, Place::Bottom] {
                let mut d = Document::new_blank();
                d.insert_page_number(st, place);
                assert!(d.has_page_numbers(), "{}", st.id);
                let path = dir.join(format!("{}.docx", st.id));
                d.save_as(&path).unwrap();
                let back = Document::open(&path).unwrap();
                assert!(back.has_page_numbers(), "{} after save", st.id);
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn insert_into_blank_creates_footer_and_survives_save() {
        let mut d = Document::new_blank();
        d.insert_page_number(style("thin_line").unwrap(), Place::Bottom);
        assert!(d.has_page_numbers());
        let ftr = d.final_sectpr.child("w:footerReference").expect("footer reference added");
        assert_eq!(ftr.attr("w:type"), Some("default"));
        let rid = ftr.attr("r:id").unwrap().to_string();
        // Re-inserting replaces rather than stacks.
        d.insert_page_number(style("brackets").unwrap(), Place::Bottom);
        assert_eq!(d.header_footers[&rid].blocks.iter().filter(|b| is_page_number_block(b)).count(), 1);
        // Round-trip through a saved package.
        let dir = std::env::temp_dir().join(format!("rdw-pn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pn.docx");
        d.save_as(&path).unwrap();
        let back = Document::open(&path).unwrap();
        assert!(back.has_page_numbers());
        let mut back = back;
        assert_eq!(back.remove_page_numbers(), 1);
        assert!(!back.has_page_numbers());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn top_moves_number_out_of_footer() {
        let mut d = Document::new_blank();
        d.insert_page_number(style("brackets").unwrap(), Place::Bottom);
        d.insert_page_number(style("thin_line").unwrap(), Place::Top);
        assert!(d.final_sectpr.child("w:headerReference").is_some());
        let ftr = d.final_sectpr.child("w:footerReference").unwrap().attr("r:id").unwrap().to_string();
        assert!(!d.header_footers[&ftr].blocks.iter().any(is_page_number_block));
        // Header reference must precede the footer reference in the sectPr.
        let names: Vec<&str> = d.final_sectpr.elements().map(|e| e.name.as_str()).collect();
        assert!(names.iter().position(|n| *n == "w:headerReference") < names.iter().position(|n| *n == "w:footerReference"));
    }

    #[test]
    fn thin_line_taper_is_an_image_in_the_footer_part() {
        let mut d = Document::new_blank();
        d.insert_page_number(style("thin_line").unwrap(), Place::Bottom);
        let rid = d.final_sectpr.child("w:footerReference").unwrap().attr("r:id").unwrap().to_string();
        let part = d.header_footers[&rid].part.clone();
        let rel = d.package.rels(&part).into_iter().find(|r| r.rel_type == opc::REL_IMAGE).expect("image rel on footer part");
        assert_eq!(opc::Package::resolve_target(&part, &rel.target), TAPER_PART);
        // Re-inserting reuses the relationship instead of adding another.
        d.insert_page_number(style("thin_line").unwrap(), Place::Bottom);
        assert_eq!(d.package.rels(&part).into_iter().filter(|r| r.rel_type == opc::REL_IMAGE).count(), 1);
        // The image swells: more opaque pixels in the middle column than at the ends.
        let img = image::load_from_memory(d.package.get(TAPER_PART).unwrap()).unwrap().to_rgba8();
        let ink = |x: u32| (0..img.height()).map(|y| img.get_pixel(x, y)[3] as u32).sum::<u32>();
        assert!(ink(img.width() / 2) > 3 * ink(0));
    }

    #[test]
    fn book_puts_numbers_in_outside_corners() {
        let mut d = Document::new_blank();
        // An existing header must stay on even pages too.
        d.insert_page_number(style("page_x").unwrap(), Place::Top);
        let head = d.final_sectpr.child("w:headerReference").unwrap().attr("r:id").unwrap().to_string();
        d.insert_page_number(style("book").unwrap(), Place::Bottom);
        assert!(d.even_and_odd_pages());
        let of = |d: &Document, tag: &str, kind: &str| {
            d.final_sectpr.children_named(tag).find(|r| r.attr("w:type") == Some(kind)).and_then(|r| r.attr("r:id")).map(str::to_string)
        };
        assert_eq!(of(&d, "w:headerReference", "even").as_deref(), Some(head.as_str()), "the header is shared with even pages");
        let odd = of(&d, "w:footerReference", "default").unwrap();
        let even = of(&d, "w:footerReference", "even").expect("even footer");
        assert_ne!(odd, even);
        let jc = |rid: &str| model::block_to_xml(d.header_footers[rid].blocks.iter().find(|b| is_page_number_block(b)).unwrap()).to_xml();
        assert!(jc(&odd).contains(r#"w:jc w:val="right""#));
        assert!(jc(&even).contains(r#"w:jc w:val="left""#));
        // Inserting again reuses the even footer.
        d.insert_page_number(style("book").unwrap(), Place::Bottom);
        assert_eq!(of(&d, "w:footerReference", "even"), Some(even));
        // The reference order still validates: headers lead footers.
        let names: Vec<&str> = d.final_sectpr.elements().map(|e| e.name.as_str()).collect();
        let last_head = names.iter().rposition(|n| *n == "w:headerReference").unwrap();
        let first_foot = names.iter().position(|n| *n == "w:footerReference").unwrap();
        assert!(last_head < first_foot, "{names:?}");
    }

    #[test]
    fn flourish_uses_the_pack_band() {
        let mut d = Document::new_blank();
        d.insert_page_number(style("flourish_clockwork").unwrap(), Place::Bottom);
        let rid = d.final_sectpr.child("w:footerReference").unwrap().attr("r:id").unwrap().to_string();
        let part = d.header_footers[&rid].part.clone();
        let imgs = d.package.rels(&part).into_iter().filter(|r| r.rel_type == opc::REL_IMAGE).count();
        assert_eq!(imgs, 2, "left and right band");
    }

    #[test]
    fn running_title_follows_heading_1() {
        let mut d = Document::new_blank();
        let (style, _) = d.running_title();
        assert_eq!(style, "Heading 1");
        d.insert_page_number(style_of("running"), Place::Top);
        let rid = d.final_sectpr.child("w:headerReference").unwrap().attr("r:id").unwrap().to_string();
        let x = model::block_to_xml(&d.header_footers[&rid].blocks[0]).to_xml();
        assert!(x.contains("STYLEREF  &quot;Heading 1&quot;") || x.contains(r#"STYLEREF  "Heading 1""#), "{x}");
    }

    fn style_of(id: &str) -> &'static PnStyle {
        style(id).unwrap()
    }

    #[test]
    fn format_sets_pgnumtype() {
        let mut d = Document::new_blank();
        d.set_page_number_format("lowerRoman");
        assert_eq!(d.page_number_format(), "lowerRoman");
        d.set_page_number_format("decimal");
        assert_eq!(d.page_number_format(), "decimal");
        assert_eq!(crate::props::format_number(7, "numberInDash"), "- 7 -");
    }

    #[test]
    fn start_at_and_continue() {
        let mut d = Document::new_blank();
        assert_eq!(d.page_number_start(0), None);
        d.set_page_number_start(0, Some(5));
        assert_eq!(d.page_number_start(0), Some(5));
        d.set_page_number_start(0, None);
        assert_eq!(d.page_number_start(0), None);
        assert!(d.final_sectpr.child("w:pgNumType").is_none());
        // The format survives a restart being removed.
        d.set_page_number_format("upperRoman");
        d.set_page_number_start(0, Some(3));
        d.set_page_number_start(0, None);
        assert_eq!(d.page_number_format(), "upperRoman");
    }

    /// Page numbers made by Word (a text box shape with mc:AlternateContent, a simple field,
    /// switches) survive a footer that is re-serialized, and a new page number on the other side.
    #[test]
    fn word_made_page_numbers_survive_editing() {
        let ftr = concat!(
            r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
            r#"<w:p><w:fldSimple w:instr=" PAGE \* roman "><w:r><w:t>i</w:t></w:r></w:fldSimple></w:p>"#,
            r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:align>right</wp:align></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="457200" cy="457200"/><wp:wrapNone/><wp:docPr id="70" name="Oval 1"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:spPr><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r></w:p>"#,
            "</w:ftr>"
        );
        let mut d = Document::new_blank();
        let rid = d.create_hf(true);
        let root = xml::parse_str(ftr).unwrap().root;
        d.header_footers.get_mut(&rid).unwrap().blocks = model::parse_blocks(&root);
        // The new footer is written from the model (dirty): everything Word wrote must come back.
        let dir = std::env::temp_dir().join(format!("rdw-pn-word-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("w.docx");
        d.save_as(&path).unwrap();
        let back = Document::open(&path).unwrap();
        let part = back.header_footers.values().map(|h| h.part.clone()).next().unwrap();
        let x = String::from_utf8_lossy(back.package.get(&part).unwrap()).to_string();
        for needle in ["mc:AlternateContent", "w:txbxContent", "w:fldSimple", r"PAGE \* roman", "mc:Fallback"] {
            assert!(x.contains(needle), "{needle} lost: {x}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn field_switches_format_numbers() {
        use crate::layout::para::field_number;
        assert_eq!(field_number(4, r" PAGE \* roman \* MERGEFORMAT ", "decimal"), "iv");
        assert_eq!(field_number(4, r"PAGE \* ROMAN", "decimal"), "IV");
        assert_eq!(field_number(2, r"PAGE \* ArabicDash", "decimal"), "- 2 -");
        assert_eq!(field_number(21, r"PAGE \* CardText", "decimal"), "twenty-one");
        assert_eq!(field_number(21, r"PAGE \* OrdText \* FirstCap", "decimal"), "Twenty-first");
        assert_eq!(field_number(12, r"PAGE \* OrdText", "decimal"), "twelfth");
        assert_eq!(field_number(3, r"PAGE \* Ordinal", "decimal"), "3rd");
        assert_eq!(field_number(28, r"PAGE \* alphabetic", "decimal"), "bb");
        assert_eq!(field_number(7, r#"PAGE \# "000""#, "decimal"), "007");
        assert_eq!(field_number(255, r"PAGE \* Hex", "decimal"), "FF");
        assert_eq!(field_number(3, r"PAGE \* CardText \* Upper", "decimal"), "THREE");
        // No switch: the section's format.
        assert_eq!(field_number(9, "PAGE", "upperRoman"), "IX");
        assert_eq!(field_number(9, r"PAGE \* MERGEFORMAT", "lowerLetter"), "i");
    }
}
