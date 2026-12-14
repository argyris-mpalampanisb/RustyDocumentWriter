//! Design ▸ Page Style: a whole page look in one click — page colour, a generated paper
//! texture, a page border and a matching page number (and, for dark pages, a colour scheme
//! whose accents read on them).
//!
//! Everything is plain Word markup, so the look survives in Word and LibreOffice:
//! - page colour: `w:background/@w:color` (+ `w:displayBackgroundShape` in the settings);
//! - texture: Word's page fill picture (Page Color ▸ Fill Effects ▸ Picture), a VML
//!   `v:background/v:fill type="frame"` inside `w:background`, related from the main part;
//! - border: `w:pgBorders` in every section (`design::PageBorder`);
//! - page number: an Insert ▸ Page Number style in the style's accent colour (`pagenum`).
//!
//! The textures are original art drawn here (noise, rules and grids), sized to the page.
//! The style in use is remembered in a document variable (`w:docVar` "RDW.PageStyle").

use crate::design::{ApplyTo, PageBorder, COLOR_SCHEMES};
use crate::document::Document;
use crate::opc;
use crate::pagenum::{self, Place, Words};
use crate::props::{RPR_ORDER, SETTINGS_ORDER};
use crate::xml::{Element, Node};

const DOC_VAR: &str = "RDW.PageStyle";
const VML_NS: &str = "urn:schemas-microsoft-com:vml";
const OFFICE_NS: &str = "urn:schemas-microsoft-com:office:office";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The generated picture under the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Texture {
    None,
    /// Aged paper: blotches, fibres, darker edges.
    Parchment,
    /// School notebook: blue rules and a red margin line.
    Ruled,
    /// 5 mm graph paper with heavier 2 cm lines.
    Grid,
    /// Blueprint: deep blue with a white grid.
    Blueprint,
    /// Cream paper with a red double margin rule.
    Manuscript,
    /// A coloured band across the top and a thin one at the foot.
    Band,
}

/// A border on all four sides: (`w:val` style, width in eighths of a point, colour, spacing in points from the page edge).
pub type Border = (&'static str, u32, &'static str, u32);

pub struct PageStyle {
    pub id: &'static str,
    pub name: &'static str,
    /// Page colour (hex).
    pub paper: &'static str,
    pub texture: Texture,
    pub border: Option<Border>,
    /// Page number: (`pagenum` style id, accent colour hex).
    pub number: Option<(&'static str, &'static str)>,
    /// Colour scheme (a `design::COLOR_SCHEMES` name) for dark pages, so headings and links read.
    pub scheme: Option<&'static str>,
    /// Default text colour for dark pages (Word draws "automatic" text light on them by itself,
    /// LibreOffice doesn't).
    pub ink: Option<&'static str>,
}

pub const STYLES: &[PageStyle] = &[
    PageStyle {
        id: "night_owl",
        name: "Night Owl",
        paper: "011627",
        texture: Texture::None,
        border: Some(("single", 6, "5F7E97", 24)),
        number: Some(("accent_block", "7E57C2")),
        scheme: Some("Night Owl"),
        ink: Some("D6DEEB"),
    },
    PageStyle {
        id: "night_owl_print",
        name: "Night Owl (Print)",
        paper: "FFFFFF",
        texture: Texture::None,
        border: Some(("single", 12, "011627", 24)),
        number: Some(("accent_block", "011627")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "parchment",
        name: "Parchment",
        paper: "EFE2C4",
        texture: Texture::Parchment,
        border: Some(("double", 6, "7A5A32", 24)),
        number: Some(("flourish_explorer", "7A5A32")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "notebook",
        name: "Notebook",
        paper: "FFFFFF",
        texture: Texture::Ruled,
        border: None,
        number: Some(("plain_right", "4A86C5")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "graph",
        name: "Graph Paper",
        paper: "FFFFFF",
        texture: Texture::Grid,
        border: None,
        number: Some(("x_slash_y", "3B7EA1")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "blueprint",
        name: "Blueprint",
        paper: "1D4E89",
        texture: Texture::Blueprint,
        border: Some(("single", 8, "FFFFFF", 20)),
        number: Some(("x_of_y_accent", "FFFFFF")),
        scheme: Some("Blueprint"),
        ink: Some("FFFFFF"),
    },
    PageStyle {
        id: "manuscript",
        name: "Manuscript",
        paper: "FBF7EE",
        texture: Texture::Manuscript,
        border: None,
        number: Some(("dashes", "8B2E2E")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "modern_band",
        name: "Modern Band",
        paper: "FFFFFF",
        texture: Texture::Band,
        border: None,
        number: Some(("rounded_tab", "156082")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "elegant_frame",
        name: "Elegant Frame",
        paper: "FFFDF8",
        texture: Texture::None,
        border: Some(("thickThinSmallGap", 18, "8C7853", 24)),
        number: Some(("dots", "8C7853")),
        scheme: None,
        ink: None,
    },
];

pub fn style(id: &str) -> Option<&'static PageStyle> {
    STYLES.iter().find(|s| s.id == id)
}

fn hex_rgb(hex: &str) -> [u8; 3] {
    crate::props::Color::from_hex(hex).map(|c| [c.0, c.1, c.2]).unwrap_or([255, 255, 255])
}

// ---------------------------------------------------------------------------
// Texture art

/// The page the texture is drawn for (points): size and margins (top, right, bottom, left).
#[derive(Clone, Copy, Debug)]
pub struct PageBox {
    pub w: f32,
    pub h: f32,
    pub margins: (f32, f32, f32, f32),
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth value noise in 0..1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (s(fx), s(fy));
    let (xi, yi) = (x0 as i32, y0 as i32);
    let a = hash(xi, yi, seed) + (hash(xi + 1, yi, seed) - hash(xi, yi, seed)) * sx;
    let b = hash(xi, yi + 1, seed) + (hash(xi + 1, yi + 1, seed) - hash(xi, yi + 1, seed)) * sx;
    a + (b - a) * sy
}

/// Fractal noise: `octaves` layers of value noise, base wavelength `scale` pixels.
fn fbm(x: f32, y: f32, scale: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0 / scale);
    for o in 0..octaves {
        sum += amp * noise(x * f, y * f, seed + o * 101);
        norm += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / norm
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn rgbf(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32, c[1] as f32, c[2] as f32]
}

struct Canvas {
    img: image::RgbImage,
    /// Pixels per point.
    s: f32,
}

impl Canvas {
    fn new(page: &PageBox, dpi: f32, f: impl Fn(u32, u32) -> [f32; 3]) -> Canvas {
        let s = dpi / 72.0;
        let (w, h) = ((page.w * s).round().max(1.0) as u32, (page.h * s).round().max(1.0) as u32);
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            let c = f(x, y);
            image::Rgb([c[0].round().clamp(0.0, 255.0) as u8, c[1].round().clamp(0.0, 255.0) as u8, c[2].round().clamp(0.0, 255.0) as u8])
        });
        Canvas { img, s }
    }

    fn blend(&mut self, x: u32, y: u32, c: [u8; 3], a: f32) {
        if x >= self.img.width() || y >= self.img.height() {
            return;
        }
        let p = self.img.get_pixel_mut(x, y);
        for i in 0..3 {
            p[i] = (p[i] as f32 + (c[i] as f32 - p[i] as f32) * a.clamp(0.0, 1.0)).round() as u8;
        }
    }

    /// A horizontal line `t` points thick centred on `y` points, from x0 to x1 points (anti-aliased in y).
    fn hline(&mut self, y: f32, x0: f32, x1: f32, t: f32, c: [u8; 3], a: f32) {
        let (top, bot) = ((y - t / 2.0) * self.s, (y + t / 2.0) * self.s);
        let (px0, px1) = ((x0 * self.s).max(0.0) as u32, (x1 * self.s).min(self.img.width() as f32) as u32);
        for py in top.floor().max(0.0) as u32..=(bot.ceil() as u32).min(self.img.height().saturating_sub(1)) {
            let cov = (bot.min(py as f32 + 1.0) - top.max(py as f32)).clamp(0.0, 1.0);
            for px in px0..px1 {
                self.blend(px, py, c, a * cov);
            }
        }
    }

    fn vline(&mut self, x: f32, y0: f32, y1: f32, t: f32, c: [u8; 3], a: f32) {
        let (l, r) = ((x - t / 2.0) * self.s, (x + t / 2.0) * self.s);
        let (py0, py1) = ((y0 * self.s).max(0.0) as u32, (y1 * self.s).min(self.img.height() as f32) as u32);
        for px in l.floor().max(0.0) as u32..=(r.ceil() as u32).min(self.img.width().saturating_sub(1)) {
            let cov = (r.min(px as f32 + 1.0) - l.max(px as f32)).clamp(0.0, 1.0);
            for py in py0..py1 {
                self.blend(px, py, c, a * cov);
            }
        }
    }

    /// A grid over the whole page: lines every `step` points, every `major`-th one heavier.
    fn grid(&mut self, page: &PageBox, step: f32, major: u32, minor_c: ([u8; 3], f32, f32), major_c: ([u8; 3], f32, f32)) {
        for (horizontal, len, extent) in [(true, page.w, page.h), (false, page.h, page.w)] {
            let mut i = 0;
            let mut p = 0.0;
            while p <= extent {
                let (c, a, t) = if i % major == 0 { major_c } else { minor_c };
                if horizontal {
                    self.hline(p, 0.0, len, t, c, a);
                } else {
                    self.vline(p, 0.0, len, t, c, a);
                }
                i += 1;
                p += step;
            }
        }
    }

    fn png(self) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(self.img).write_to(&mut out, image::ImageFormat::Png).expect("png encode");
        out.into_inner()
    }

    fn jpeg(self, quality: u8) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&self.img).expect("jpeg encode");
        out
    }
}

/// The texture picture for `page`: (bytes, file extension). None for `Texture::None`.
pub fn texture_image(t: Texture, page: &PageBox, paper: &str) -> Option<(Vec<u8>, &'static str)> {
    let base = rgbf(hex_rgb(paper));
    let (mt, _mr, mb, ml) = page.margins;
    Some(match t {
        Texture::None => return None,
        Texture::Parchment => {
            let dpi = 100.0;
            let s = dpi / 72.0;
            let (cw, ch) = (page.w * s, page.h * s);
            let stain = [222.0, 198.0, 156.0];
            let edge = [176.0, 140.0, 92.0];
            let cv = Canvas::new(page, dpi, |x, y| {
                let (xf, yf) = (x as f32, y as f32);
                let blot = fbm(xf, yf, 220.0, 4, 7);
                let fibre = fbm(xf * 0.25, yf * 3.0, 6.0, 2, 19) - 0.5;
                let mut c = mix(base, stain, (blot - 0.45).max(0.0) * 1.6);
                // Darker, uneven edges.
                let (dx, dy) = ((xf / cw - 0.5) * 2.0, (yf / ch - 0.5) * 2.0);
                let d = (dx.abs().powf(6.0) + dy.abs().powf(6.0)).powf(1.0 / 6.0) + (fbm(xf, yf, 60.0, 3, 31) - 0.5) * 0.12;
                c = mix(c, edge, ((d - 0.78) / 0.3).clamp(0.0, 1.0).powf(1.6) * 0.75);
                [c[0] + fibre * 10.0, c[1] + fibre * 9.0, c[2] + fibre * 7.0]
            });
            (cv.jpeg(84), "jpg")
        }
        Texture::Ruled => {
            let mut cv = Canvas::new(page, 150.0, |_, _| base);
            let blue = [0x9C, 0xBF, 0xE0];
            let mut y = mt;
            while y <= page.h - mb + 0.1 {
                cv.hline(y, 0.0, page.w, 0.6, blue, 1.0);
                y += 18.0;
            }
            // The red margin line just left of the text.
            let red = [0xE0, 0x6C, 0x6C];
            cv.vline(ml - 12.0, 0.0, page.h, 0.9, red, 1.0);
            (cv.png(), "png")
        }
        Texture::Grid => {
            let mut cv = Canvas::new(page, 150.0, |_, _| base);
            let mm = 72.0 / 25.4;
            cv.grid(page, 5.0 * mm, 4, ([0x7F, 0xB2, 0xCF], 0.35, 0.5), ([0x4F, 0x8F, 0xB5], 0.55, 0.8));
            (cv.png(), "png")
        }
        Texture::Blueprint => {
            let deep = mix(base, [10.0, 35.0, 70.0], 1.0);
            let mut cv = Canvas::new(page, 120.0, |x, y| {
                let n = fbm(x as f32, y as f32, 160.0, 3, 5);
                let c = mix(base, deep, (n - 0.5).max(0.0) * 0.5);
                let grain = (hash(x as i32, y as i32, 77) - 0.5) * 6.0;
                [c[0] + grain, c[1] + grain, c[2] + grain]
            });
            let mm = 72.0 / 25.4;
            cv.grid(page, 5.0 * mm, 5, ([0xFF, 0xFF, 0xFF], 0.10, 0.5), ([0xFF, 0xFF, 0xFF], 0.24, 0.8));
            (cv.jpeg(88), "jpg")
        }
        Texture::Manuscript => {
            let mut cv = Canvas::new(page, 150.0, |x, y| {
                let n = fbm(x as f32, y as f32, 300.0, 3, 11) - 0.5;
                [base[0] + n * 8.0, base[1] + n * 8.0, base[2] + n * 10.0]
            });
            let red = [0xA8, 0x3A, 0x3A];
            cv.vline(ml - 16.0, 0.0, page.h, 0.7, red, 0.85);
            cv.vline(ml - 13.0, 0.0, page.h, 0.7, red, 0.85);
            cv.hline(mt - 18.0, 0.0, page.w, 0.6, red, 0.6);
            (cv.jpeg(88), "jpg")
        }
        Texture::Band => {
            let mut cv = Canvas::new(page, 150.0, |_, _| base);
            let accent = [0x15, 0x60, 0x82];
            let light = [0x4F, 0xA3, 0xC7];
            let band = (mt * 0.45).clamp(18.0, 40.0);
            for k in 0..((band * cv.s) as u32) {
                cv.hline(k as f32 / cv.s + 0.5 / cv.s, 0.0, page.w, 1.0 / cv.s, accent, 1.0);
            }
            cv.hline(band + 3.0, 0.0, page.w, 2.0, light, 1.0);
            cv.hline(page.h - 6.0, 0.0, page.w, 4.0, accent, 1.0);
            (cv.png(), "png")
        }
    })
}

// ---------------------------------------------------------------------------
// Applying

impl Document {
    /// The page style in use, if any.
    pub fn page_style(&self) -> Option<&'static PageStyle> {
        let settings = self.aux_root(opc::REL_SETTINGS);
        let v = settings.child("w:docVars")?.elements().find(|e| e.name == "w:docVar" && e.attr("w:name") == Some(DOC_VAR))?;
        style(v.attr("w:val")?)
    }

    fn set_page_style_var(&mut self, id: Option<&str>) {
        let mut s = self.aux_root(opc::REL_SETTINGS);
        if let Some(vars) = s.child_mut("w:docVars") {
            vars.children.retain(|n| !matches!(n, Node::Element(e) if e.attr("w:name") == Some(DOC_VAR)));
        }
        if let Some(id) = id {
            let vars = s.ensure_child("w:docVars", SETTINGS_ORDER);
            vars.children.push(Node::Element(Element::new("w:docVar").with_attr("w:name", DOC_VAR).with_attr("w:val", id)));
        }
        s.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "w:docVars" && e.children.is_empty()));
        self.set_aux_root(opc::REL_SETTINGS, &s);
    }

    /// The page the textures are drawn for: the last section's.
    fn page_box(&self) -> PageBox {
        let secs = self.sections();
        let s = &secs.last().expect("final section").1;
        PageBox { w: s.page_w, h: s.page_h, margins: (s.margin_top, s.margin_right, s.margin_bottom, s.margin_left) }
    }

    /// Remove the page fill picture (its relationship and, when nothing else uses it, its part).
    fn remove_page_fill(&mut self) {
        let rid = self.shell.child("w:background").and_then(|b| b.find_local("fill")).and_then(|f| f.attr("r:id")).map(str::to_string);
        if let Some(bg) = self.shell.child_mut("w:background") {
            bg.children.retain(|n| !matches!(n, Node::Element(e) if e.local() == "background"));
        }
        let Some(rid) = rid else { return };
        let main = self.main_part.clone();
        if let Some((target, _)) = self.rel_targets.remove(&(main.clone(), rid.clone())) {
            self.package.remove_rel(&main, &rid);
            let used = self.rel_targets.values().any(|(t, _)| *t == target);
            if !used {
                self.package.remove(&target);
                self.images.remove(&target);
            }
        }
    }

    /// Set the page colour and fill picture (`texture`: bytes and extension).
    fn set_page_fill(&mut self, paper: &str, texture: Option<(Vec<u8>, &str)>, title: &str) {
        self.remove_page_fill();
        let mut bg = Element::new("w:background").with_attr("w:color", paper);
        if let Some((bytes, ext)) = texture {
            let rid = self.add_image(bytes, ext);
            for (k, v) in [("xmlns:v", VML_NS), ("xmlns:o", OFFICE_NS), ("xmlns:r", REL_NS)] {
                if self.shell.attr(k).is_none() {
                    self.shell.set_attr(k, v);
                }
            }
            let fill = Element::new("v:fill").with_attr("r:id", rid.as_str()).with_attr("o:title", title).with_attr("recolor", "t").with_attr("type", "frame");
            let mut vbg = Element::new("v:background")
                .with_attr("id", "_x0000_s1025")
                .with_attr("o:bwmode", "white")
                .with_attr("fillcolor", format!("#{paper}").as_str())
                .with_attr("o:targetscreensize", "1024,768");
            vbg.children.push(Node::Element(fill));
            bg.children.push(Node::Element(vbg));
        }
        self.shell.set_child(bg, &["w:background", "w:body"]);
        // Word (and LibreOffice) show a page colour only with this setting.
        let mut st = self.aux_root(opc::REL_SETTINGS);
        st.set_child(Element::new("w:displayBackgroundShape"), SETTINGS_ORDER);
        self.set_aux_root(opc::REL_SETTINGS, &st);
    }

    /// Set (or remove) the document's default text colour (`w:docDefaults/w:rPrDefault`). Only a
    /// colour a page style set is removed.
    fn set_default_ink(&mut self, ink: Option<&str>) {
        let mut root = self.aux_root(opc::REL_STYLES);
        let defaults = root.ensure_child("w:docDefaults", &["w:docDefaults", "w:latentStyles", "w:style"]);
        let rpr = defaults.ensure_child("w:rPrDefault", &["w:rPrDefault", "w:pPrDefault"]).ensure_child("w:rPr", &["w:rPr"]);
        let ours = rpr.child("w:color").and_then(|c| c.attr("w:val")).is_some_and(|v| STYLES.iter().any(|s| s.ink.is_some_and(|i| i.eq_ignore_ascii_case(v))));
        match ink {
            Some(hex) => rpr.set_child(Element::new("w:color").with_attr("w:val", hex), RPR_ORDER),
            None if ours => rpr.remove_child("w:color"),
            None => return,
        }
        self.set_aux_root(opc::REL_STYLES, &root);
    }

    /// Colour schemes the page styles bring for dark pages.
    fn dark_scheme_in_use(&self) -> bool {
        let (scheme, _, _) = self.theme_names();
        STYLES.iter().any(|s| s.scheme == Some(scheme.as_str()))
    }

    /// Apply a page style to the whole document. `words` are the page-number words in the
    /// interface language.
    pub fn apply_page_style(&mut self, ps: &PageStyle, words: &Words) {
        let texture = texture_image(ps.texture, &self.page_box(), ps.paper);
        self.set_page_fill(ps.paper, texture, ps.name);
        match ps.border {
            Some((val, sz, color, space)) => {
                let b = PageBorder { style: val.into(), sz, color: color.into(), from_page: true, space: [space; 4], shadow: false };
                self.set_page_border(0, Some(&b), ApplyTo::Document);
            }
            None => self.set_page_border(0, None, ApplyTo::Document),
        }
        if let Some((id, accent)) = ps.number
            && let Some(st) = pagenum::style(id)
        {
            self.insert_page_number_colored(st, Place::Bottom, words, Some(accent));
        }
        match ps.scheme.and_then(|n| COLOR_SCHEMES.iter().position(|c| c.name == n)) {
            Some(i) => self.apply_color_scheme(i),
            // Leaving a dark page: back to the default colours.
            None if self.dark_scheme_in_use() => self.apply_color_scheme(0),
            None => {}
        }
        self.set_default_ink(ps.ink);
        self.set_page_style_var(Some(ps.id));
    }

    /// Remove the page style's colour, texture, border and dark colour scheme (page numbers stay).
    pub fn remove_page_style(&mut self) {
        self.remove_page_fill();
        self.shell.remove_child("w:background");
        if self.page_style().is_some_and(|ps| ps.border.is_some()) {
            self.set_page_border(0, None, ApplyTo::Document);
        }
        if self.dark_scheme_in_use() {
            self.apply_color_scheme(0);
        }
        self.set_default_ink(None);
        self.set_page_style_var(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: PageBox = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };

    #[test]
    fn every_texture_draws() {
        for ps in STYLES {
            match texture_image(ps.texture, &LETTER, ps.paper) {
                Some((bytes, ext)) => {
                    let img = image::load_from_memory(&bytes).unwrap();
                    assert!(img.width() > 500 && img.height() > 600, "{}", ps.id);
                    assert!(ext == "png" || ext == "jpg");
                    // Not a flat colour.
                    let rgb = img.to_rgb8();
                    let first = *rgb.get_pixel(0, 0);
                    assert!(rgb.pixels().any(|p| *p != first), "{} is flat", ps.id);
                }
                None => assert_eq!(ps.texture, Texture::None),
            }
        }
    }

    #[test]
    fn every_style_applies_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("rdw-ps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for ps in STYLES {
            let mut d = Document::new_blank();
            d.apply_page_style(ps, &Words::default());
            assert_eq!(d.page_style().map(|s| s.id), Some(ps.id));
            assert!(d.has_page_numbers());
            let path = dir.join(format!("{}.docx", ps.id));
            d.save_as(&path).unwrap();
            let back = Document::open(&path).unwrap();
            assert_eq!(back.page_style().map(|s| s.id), Some(ps.id));
            let bg = back.shell.child("w:background").expect("page colour");
            assert_eq!(bg.attr("w:color"), Some(ps.paper));
            assert_eq!(bg.find_local("fill").is_some(), ps.texture != Texture::None, "{}", ps.id);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn switching_styles_replaces_the_texture() {
        let mut d = Document::new_blank();
        d.apply_page_style(style("parchment").unwrap(), &Words::default());
        d.apply_page_style(style("graph").unwrap(), &Words::default());
        let main = d.main_part.clone();
        let imgs = d.package.rels(&main).into_iter().filter(|r| r.rel_type == opc::REL_IMAGE).count();
        assert_eq!(imgs, 1, "the parchment picture's relationship is gone");
        // The parchment picture itself is gone (Graph Paper's is a PNG; the footer keeps its band art).
        assert!(!d.package.parts.iter().any(|p| p.name.starts_with("word/media/") && p.name.ends_with(".jpg")));
        // A dark style's scheme is undone by a light one, and by removing the style.
        d.apply_page_style(style("night_owl").unwrap(), &Words::default());
        assert_eq!(d.theme_names().0, "Night Owl");
        let styles = String::from_utf8_lossy(d.package.get("word/styles.xml").unwrap()).to_string();
        assert!(styles.contains(r#"<w:color w:val="D6DEEB"/>"#), "light default text");
        assert!(!styles.contains(r#"w:val="0F4761""#), "heading colours follow the scheme");
        d.apply_page_style(style("notebook").unwrap(), &Words::default());
        assert_eq!(d.theme_names().0, "Office");
        d.apply_page_style(style("blueprint").unwrap(), &Words::default());
        d.remove_page_style();
        assert_eq!(d.theme_names().0, "Office");
        assert!(d.shell.child("w:background").is_none());
        assert!(d.page_style().is_none());
        assert!(d.final_sectpr.child("w:pgBorders").is_none());
        assert!(d.has_page_numbers(), "page numbers stay");
        assert!(!String::from_utf8_lossy(d.package.get("word/styles.xml").unwrap()).contains(r#"<w:color w:val="FFFFFF"/>"#), "the default ink is gone");
    }
}
