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
    /// Soft pastel washes with darker pooled edges in two corners.
    Watercolor,
    /// Brown packing paper with fibres and specks.
    Kraft,
    /// A dark green slate with chalk dust and smudges.
    Chalkboard,
    /// A bullet-journal dot grid (5 mm).
    DotGrid,
    /// Gold sunburst fans in the corners and a stepped double frame.
    ArtDeco,
    /// Leafy vines growing from two corners.
    Botanical,
    /// A dark CRT screen: scanlines and a green glow.
    Terminal,
    /// A cherry branch in blossom and falling petals.
    Sakura,
    /// A night sky: faint nebula and stars.
    StarryNight,
    /// A winter landscape: frosty sky, snowy hills, snow-laden pines, a frosted bare tree, falling snow.
    Winter,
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
    PageStyle {
        id: "watercolor",
        name: "Watercolor",
        paper: "FFFFFF",
        texture: Texture::Watercolor,
        border: None,
        number: Some(("dots", "8E6BB5")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "kraft",
        name: "Kraft Paper",
        paper: "C9A77C",
        texture: Texture::Kraft,
        border: Some(("dashed", 8, "5C4326", 24)),
        number: Some(("pipes", "5C4326")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "chalkboard",
        name: "Chalkboard",
        paper: "2B3A32",
        texture: Texture::Chalkboard,
        border: Some(("single", 48, "7A5230", 4)),
        number: Some(("dashes", "F6E27F")),
        scheme: Some("Chalkboard"),
        ink: Some("EDEDE6"),
    },
    PageStyle {
        id: "dot_grid",
        name: "Dot Grid",
        paper: "FFFFFF",
        texture: Texture::DotGrid,
        border: None,
        number: Some(("circle", "333333")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "art_deco",
        name: "Art Deco",
        paper: "FBF6E9",
        texture: Texture::ArtDeco,
        border: None,
        number: Some(("dashes", "B8933E")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "botanical",
        name: "Botanical",
        paper: "FCFBF5",
        texture: Texture::Botanical,
        border: None,
        number: Some(("dots", "4F7942")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "terminal",
        name: "Retro Terminal",
        paper: "0A0F0A",
        texture: Texture::Terminal,
        border: Some(("single", 6, "2F7F3F", 24)),
        number: Some(("brackets", "39FF14")),
        scheme: Some("Terminal"),
        ink: Some("7CFF9E"),
    },
    PageStyle {
        id: "sakura",
        name: "Sakura",
        paper: "FFF8F8",
        texture: Texture::Sakura,
        border: None,
        number: Some(("circle", "D9708F")),
        scheme: None,
        ink: None,
    },
    PageStyle {
        id: "starry_night",
        name: "Starry Night",
        paper: "0B1026",
        texture: Texture::StarryNight,
        border: None,
        number: Some(("accent_block", "3B3F8F")),
        scheme: Some("Starry Night"),
        ink: Some("E8E6F5"),
    },
    PageStyle {
        id: "winter",
        name: "Winter",
        paper: "F7FAFD",
        texture: Texture::Winter,
        border: None,
        number: Some(("circle", "5B7FA6")),
        scheme: Some("Winter"),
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

pub(crate) fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth value noise in 0..1.
pub(crate) fn noise(x: f32, y: f32, seed: u32) -> f32 {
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
pub(crate) fn fbm(x: f32, y: f32, scale: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0 / scale);
    for o in 0..octaves {
        sum += amp * noise(x * f, y * f, seed + o * 101);
        norm += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / norm
}

pub(crate) fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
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

/// A drawing layer at twice the canvas resolution (smooth edges once shrunk), transparent until
/// painted, laid over the canvas with `composite`. Coordinates are points.
pub(crate) struct Art {
    img: image::RgbaImage,
    s: f32,
}

impl Art {
    fn new(cv: &Canvas) -> Art {
        Art { img: image::RgbaImage::new(cv.img.width() * 2, cv.img.height() * 2), s: cv.s * 2.0 }
    }

    /// A transparent layer for a `w`×`h` pixel picture at `s` pixels per point (drawn at twice that).
    pub(crate) fn blank(w: u32, h: u32, s: f32) -> Art {
        Art { img: image::RgbaImage::new(w * 2, h * 2), s: s * 2.0 }
    }

    /// Shrink to `w`×`h` (premultiplied, so edges stay clean) as a transparent picture.
    pub(crate) fn into_rgba(mut self, w: u32, h: u32) -> image::RgbaImage {
        for p in self.img.pixels_mut() {
            let a = p[3] as f32 / 255.0;
            for i in 0..3 {
                p[i] = (p[i] as f32 * a).round() as u8;
            }
        }
        let mut small = image::imageops::resize(&self.img, w, h, image::imageops::FilterType::Triangle);
        for p in small.pixels_mut() {
            if p[3] > 0 {
                let a = p[3] as f32 / 255.0;
                for i in 0..3 {
                    p[i] = (p[i] as f32 / a).round().min(255.0) as u8;
                }
            }
        }
        small
    }

    /// Paint one pixel: over what's there, or (`max`) keeping the stronger of the two (strokes
    /// made of overlapping discs then don't darken where the discs overlap).
    pub(crate) fn plot(&mut self, x: i64, y: i64, c: [u8; 3], a: f32, max: bool) {
        if x < 0 || y < 0 || x >= self.img.width() as i64 || y >= self.img.height() as i64 || a <= 0.0 {
            return;
        }
        let p = self.img.get_pixel_mut(x as u32, y as u32);
        let da = p[3] as f32 / 255.0;
        if max {
            if a > da {
                *p = image::Rgba([c[0], c[1], c[2], (a * 255.0).round() as u8]);
            }
            return;
        }
        let oa = a + da * (1.0 - a);
        for i in 0..3 {
            p[i] = ((c[i] as f32 * a + p[i] as f32 * da * (1.0 - a)) / oa.max(1e-6)).round() as u8;
        }
        p[3] = (oa * 255.0).round() as u8;
    }

    pub(crate) fn disc(&mut self, cx: f32, cy: f32, r: f32, c: [u8; 3], a: f32, max: bool) {
        let (x, y, rp) = (cx * self.s, cy * self.s, (r * self.s).max(0.5));
        for py in (y - rp - 1.0).floor() as i64..=(y + rp + 1.0).ceil() as i64 {
            for px in (x - rp - 1.0).floor() as i64..=(x + rp + 1.0).ceil() as i64 {
                let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
                self.plot(px, py, c, a * (rp + 0.5 - d).clamp(0.0, 1.0), max);
            }
        }
    }

    /// A polyline `w` points wide (round joins and caps).
    pub(crate) fn stroke(&mut self, pts: &[(f32, f32)], w: f32, c: [u8; 3], a: f32) {
        let step = (w * 0.35).max(0.5 / self.s);
        for seg in pts.windows(2) {
            let ((x0, y0), (x1, y1)) = (seg[0], seg[1]);
            let n = (((x1 - x0).hypot(y1 - y0)) / step).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                self.disc(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, w / 2.0, c, a, true);
            }
        }
    }

    /// A polyline narrowing from `w0` to `w1` points (branches).
    pub(crate) fn taper(&mut self, pts: &[(f32, f32)], w0: f32, w1: f32, c: [u8; 3]) {
        let n = pts.len().max(2) - 1;
        for (i, seg) in pts.windows(2).enumerate() {
            let w = w0 + (w1 - w0) * i as f32 / n as f32;
            self.stroke(seg, w, c, 1.0);
        }
    }

    /// Cut an elliptical window (everything drawn there so far becomes transparent; soft edge).
    pub(crate) fn cut_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) {
        let (x, y, rxp, ryp) = (cx * self.s, cy * self.s, (rx * self.s).max(1.0), (ry * self.s).max(1.0));
        for py in (y - ryp - 2.0).floor().max(0.0) as i64..=((y + ryp + 2.0).ceil() as i64).min(self.img.height() as i64 - 1) {
            for px in (x - rxp - 2.0).floor().max(0.0) as i64..=((x + rxp + 2.0).ceil() as i64).min(self.img.width() as i64 - 1) {
                let (dx, dy) = ((px as f32 + 0.5 - x) / rxp, (py as f32 + 0.5 - y) / ryp);
                // Distance to the edge, roughly in pixels.
                let d = (1.0 - (dx * dx + dy * dy).sqrt()) * rxp.min(ryp);
                let cov = (d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let p = self.img.get_pixel_mut(px as u32, py as u32);
                    p[3] = (p[3] as f32 * (1.0 - cov)).round() as u8;
                }
            }
        }
    }

    /// A filled polygon (even-odd rule).
    pub(crate) fn poly(&mut self, pts: &[(f32, f32)], c: [u8; 3], a: f32) {
        self.poly_with(pts, &|_, _| (c, a));
    }

    /// A filled polygon (even-odd rule) whose colour depends on the point (points): shading.
    pub(crate) fn poly_with(&mut self, pts: &[(f32, f32)], f: &dyn Fn(f32, f32) -> ([u8; 3], f32)) {
        if pts.len() < 3 {
            return;
        }
        let sp: Vec<(f32, f32)> = pts.iter().map(|(x, y)| (x * self.s, y * self.s)).collect();
        let (minx, maxx) = sp.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        let (miny, maxy) = sp.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        for py in miny.floor() as i64..=maxy.ceil() as i64 {
            let yc = py as f32 + 0.5;
            // Crossings of this pixel row.
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..sp.len() {
                let (a0, b0) = (sp[i], sp[(i + 1) % sp.len()]);
                if (a0.1 <= yc) != (b0.1 <= yc) {
                    xs.push(a0.0 + (yc - a0.1) / (b0.1 - a0.1) * (b0.0 - a0.0));
                }
            }
            xs.sort_by(|a, b| a.total_cmp(b));
            for pair in xs.chunks(2) {
                if let [l, r] = pair {
                    for px in (l.round() as i64).max(minx.floor() as i64)..(r.round() as i64).min(maxx.ceil() as i64 + 1) {
                        let (c, a) = f((px as f32 + 0.5) / self.s, yc / self.s);
                        self.plot(px, py, c, a, false);
                    }
                }
            }
        }
    }

    /// A shaded disc (soft edge).
    pub(crate) fn disc_with(&mut self, cx: f32, cy: f32, r: f32, f: &dyn Fn(f32, f32) -> ([u8; 3], f32)) {
        let (x, y, rp) = (cx * self.s, cy * self.s, (r * self.s).max(0.5));
        for py in (y - rp - 1.0).floor() as i64..=(y + rp + 1.0).ceil() as i64 {
            for px in (x - rp - 1.0).floor() as i64..=(x + rp + 1.0).ceil() as i64 {
                let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
                let cov = (rp + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let (c, a) = f((px as f32 + 0.5) / self.s, (py as f32 + 0.5) / self.s);
                    self.plot(px, py, c, a * cov, false);
                }
            }
        }
    }

    /// Shrink to the canvas resolution and lay the layer over it.
    fn composite(mut self, cv: &mut Canvas) {
        // Shrink premultiplied, so transparent pixels (black) don't darken the edges.
        for p in self.img.pixels_mut() {
            let a = p[3] as f32 / 255.0;
            for i in 0..3 {
                p[i] = (p[i] as f32 * a).round() as u8;
            }
        }
        let small = image::imageops::resize(&self.img, cv.img.width(), cv.img.height(), image::imageops::FilterType::Triangle);
        for (x, y, p) in small.enumerate_pixels() {
            if p[3] > 0 {
                let a = p[3] as f32 / 255.0;
                let un = |v: u8| ((v as f32 / a).round().min(255.0)) as u8;
                cv.blend(x, y, [un(p[0]), un(p[1]), un(p[2])], a);
            }
        }
    }
}

/// Points along a cubic Bézier curve.
pub(crate) fn bezier(c: [(f32, f32); 4], n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, cc, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0, a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1)
        })
        .collect()
}

/// A leaf (or petal) outline from `base` to `tip`, `w` points wide at its widest.
pub(crate) fn leaf(base: (f32, f32), tip: (f32, f32), w: f32) -> Vec<(f32, f32)> {
    let (dx, dy) = (tip.0 - base.0, tip.1 - base.1);
    let len = dx.hypot(dy).max(0.01);
    let (nx, ny) = (-dy / len, dx / len);
    let n = 14;
    let side = |sgn: f32| -> Vec<(f32, f32)> {
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let off = sgn * w / 2.0 * (std::f32::consts::PI * t).sin() * (1.0 - 0.25 * t);
                (base.0 + dx * t + nx * off, base.1 + dy * t + ny * off)
            })
            .collect()
    };
    let mut pts = side(1.0);
    pts.extend(side(-1.0).into_iter().rev());
    pts
}

/// A vine along a Bézier stem with leaves on alternate sides (`seed` varies the leaves).
pub(crate) fn vine(art: &mut Art, c: [(f32, f32); 4], seed: u32) {
    let stem = bezier(c, 48);
    art.taper(&stem, 1.8, 0.6, [0x4F, 0x79, 0x42]);
    let greens = [[0x6B, 0x9A, 0x5B], [0x8D, 0xB2, 0x7A], [0x5A, 0x86, 0x4C]];
    for (k, i) in (4..stem.len() - 2).step_by(5).enumerate() {
        let (p, q) = (stem[i], stem[i + 1]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l = dx.hypot(dy).max(0.01);
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let len = 11.0 + 6.0 * hash(k as i32, 0, seed);
        // Leaves point forward and out.
        let (ux, uy) = (dx / l, dy / l);
        let (ox, oy) = (-uy * side, ux * side);
        let tip = (p.0 + (ux * 0.6 + ox) * len, p.1 + (uy * 0.6 + oy) * len);
        art.poly(&leaf(p, tip, len * 0.42), greens[k % 3], 0.92);
        art.stroke(&[p, ((p.0 + tip.0) / 2.0, (p.1 + tip.1) / 2.0)], 0.35, [0x3F, 0x63, 0x34], 0.7);
    }
}

/// A snow-laden pine: tiers of dark needles, each capped with snow, on a short trunk.
pub(crate) fn pine(art: &mut Art, x: f32, base: f32, ht: f32) {
    let needles = [0x2E, 0x4A, 0x4C];
    let shade = [0x24, 0x3B, 0x3E];
    art.poly(&[(x - ht * 0.03, base), (x + ht * 0.03, base), (x + ht * 0.03, base - ht * 0.14), (x - ht * 0.03, base - ht * 0.14)], [0x4A, 0x36, 0x2A], 1.0);
    let tiers = 5;
    for t in 0..tiers {
        let f = t as f32 / tiers as f32;
        let bottom = base - ht * (0.1 + f * 0.78);
        let top = bottom - ht * 0.34;
        let half = ht * 0.3 * (1.0 - f * 0.72);
        art.poly(&[(x - half, bottom), (x, top), (x + half, bottom)], needles, 1.0);
        art.poly(&[(x, top), (x + half, bottom), (x + half * 0.2, bottom)], shade, 0.6);
        // Snow on the tier: a scalloped cap along both slopes.
        let cap: Vec<(f32, f32)> = (0..=16)
            .map(|i| {
                let u = i as f32 / 16.0;
                let px = x - half * 0.92 + half * 1.84 * u;
                let edge = top + (bottom - top) * ((px - x).abs() / half).min(1.0);
                (px, edge - 1.0)
            })
            .chain((0..=16).rev().map(|i| {
                let u = i as f32 / 16.0;
                let px = x - half * 0.92 + half * 1.84 * u;
                let edge = top + (bottom - top) * ((px - x).abs() / half).min(1.0);
                let droop = ht * 0.045 * (1.0 + (u * 9.0).sin().abs());
                (px, (edge + droop).min(bottom - 0.5))
            }))
            .collect();
        art.poly(&cap, [0xFF, 0xFF, 0xFF], 0.97);
    }
    // A little snow piled at the foot.
    art.poly(&leaf((x - ht * 0.22, base), (x + ht * 0.22, base), ht * 0.07), [0xFF, 0xFF, 0xFF], 1.0);
}

/// A bare tree with frosted branches (branches split twice per level).
fn frosted_tree(art: &mut Art, x: f32, base: f32, ht: f32) {
    #[allow(clippy::too_many_arguments)]
    fn branch(art: &mut Art, x: f32, y: f32, ang: f32, len: f32, w: f32, depth: u32, seed: i32) {
        let (x1, y1) = (x + len * ang.cos(), y + len * ang.sin());
        art.stroke(&[(x, y), (x1, y1)], w, [0x5E, 0x6E, 0x7E], 1.0);
        // Frost along the top of the branch.
        art.stroke(&[(x, y - w * 0.3), (x1, y1 - w * 0.3)], (w * 0.45).max(0.35), [0xF4, 0xF8, 0xFF], 0.9);
        if depth == 0 {
            return;
        }
        let spread = 0.45 + 0.2 * hash(seed, depth as i32, 530);
        for (k, d) in [-spread, spread * 0.8].into_iter().enumerate() {
            let s = seed * 3 + k as i32;
            branch(art, x1, y1, ang + d, len * (0.62 + 0.15 * hash(s, 1, 531)), w * 0.62, depth - 1, s);
        }
        if depth > 2 {
            branch(art, x1, y1, ang + 0.08, len * 0.55, w * 0.55, depth - 2, seed * 7 + 5);
        }
    }
    branch(art, x, base, -std::f32::consts::FRAC_PI_2, ht * 0.38, ht * 0.05, 5, 1);
}

/// A six-armed snow crystal.
pub(crate) fn crystal(art: &mut Art, x: f32, y: f32, r: f32) {
    let c = [0x8F, 0xB0, 0xD3];
    for k in 0..6 {
        let a = k as f32 * std::f32::consts::TAU / 6.0;
        let (ex, ey) = (x + r * a.cos(), y + r * a.sin());
        art.stroke(&[(x, y), (ex, ey)], 0.7, c, 0.9);
        for f in [0.45, 0.7] {
            let (bx, by) = (x + r * f * a.cos(), y + r * f * a.sin());
            for d in [-0.7f32, 0.7] {
                let l = r * 0.28 * (1.2 - f);
                art.stroke(&[(bx, by), (bx + l * (a + d).cos(), by + l * (a + d).sin())], 0.55, c, 0.9);
            }
        }
    }
}

/// A five-petal blossom of radius `r` turned by `rot` radians.
pub(crate) fn flower(art: &mut Art, x: f32, y: f32, r: f32, rot: f32) {
    for k in 0..5 {
        let a = rot + k as f32 * std::f32::consts::TAU / 5.0;
        let tip = (x + r * a.cos(), y + r * a.sin());
        art.poly(&leaf((x, y), tip, r * 0.85), [0xF7, 0xB7, 0xC8], 0.95);
        art.stroke(&[(x, y), (x + r * 0.55 * a.cos(), y + r * 0.55 * a.sin())], 0.35, [0xE0, 0x7A, 0x98], 0.8);
    }
    art.disc(x, y, r * 0.18, [0xD9, 0x5D, 0x80], 1.0, false);
    for k in 0..5 {
        let a = rot + 0.6 + k as f32 * std::f32::consts::TAU / 5.0;
        art.disc(x + r * 0.32 * a.cos(), y + r * 0.32 * a.sin(), r * 0.06, [0xC7, 0x4A, 0x6E], 1.0, false);
    }
}

/// The texture picture for `page`: (bytes, file extension). None for `Texture::None`.
pub fn texture_image(t: Texture, page: &PageBox, paper: &str) -> Option<(Vec<u8>, &'static str)> {
    texture_image_scaled(t, page, paper, 1.0)
}

/// `texture_image` at `q` times the print resolution (gallery thumbnails use a fraction).
pub fn texture_image_scaled(t: Texture, page: &PageBox, paper: &str, q: f32) -> Option<(Vec<u8>, &'static str)> {
    let base = rgbf(hex_rgb(paper));
    let (mt, _mr, mb, ml) = page.margins;
    Some(match t {
        Texture::None => return None,
        Texture::Parchment => {
            let dpi = 100.0 * q;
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
            let mut cv = Canvas::new(page, 150.0 * q, |_, _| base);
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
            let mut cv = Canvas::new(page, 150.0 * q, |_, _| base);
            let mm = 72.0 / 25.4;
            cv.grid(page, 5.0 * mm, 4, ([0x7F, 0xB2, 0xCF], 0.35, 0.5), ([0x4F, 0x8F, 0xB5], 0.55, 0.8));
            (cv.png(), "png")
        }
        Texture::Blueprint => {
            let deep = mix(base, [10.0, 35.0, 70.0], 1.0);
            let mut cv = Canvas::new(page, 120.0 * q, |x, y| {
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
            let mut cv = Canvas::new(page, 150.0 * q, |x, y| {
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
            let mut cv = Canvas::new(page, 150.0 * q, |_, _| base);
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
        Texture::Watercolor => {
            let dpi = 100.0 * q;
            let washes: [((f32, f32), f32, [f32; 3]); 4] = [
                ((0.0, 0.0), 0.34, [0x7F as f32, 0xC8 as f32, 0xC9 as f32]),
                ((1.0, 1.0), 0.40, [0xF2 as f32, 0xA7 as f32, 0xB8 as f32]),
                ((1.0, 0.0), 0.22, [0xC9 as f32, 0xB6 as f32, 0xE4 as f32]),
                ((0.0, 1.0), 0.18, [0xF6 as f32, 0xD3 as f32, 0x8E as f32]),
            ];
            let cv = Canvas::new(page, dpi, |x, y| {
                let s = dpi / 72.0;
                let (px, py) = (x as f32 / s, y as f32 / s);
                let grain = (fbm(px, py, 3.0, 2, 3) - 0.5) * 6.0;
                let mut c = [base[0] + grain, base[1] + grain, base[2] + grain];
                for (k, ((cx, cy), r, pig)) in washes.iter().enumerate() {
                    let (dx, dy) = (px - cx * page.w, py - cy * page.h);
                    let r = r * page.w;
                    let d = (dx * dx + dy * dy).sqrt() / r + (fbm(px, py, 55.0, 4, 40 + k as u32) - 0.5) * 0.7;
                    let body = ((1.0 - d) / 0.25).clamp(0.0, 1.0) * (0.55 + 0.45 * fbm(px, py, 20.0, 3, 90 + k as u32));
                    let edge = (-((d - 0.97) / 0.035).powi(2)).exp() * 0.5;
                    let a = (body * 0.45 + edge).min(0.85);
                    for i in 0..3 {
                        c[i] *= 1.0 - a * (1.0 - pig[i] / 255.0);
                    }
                }
                c
            });
            (cv.jpeg(86), "jpg")
        }
        Texture::Kraft => {
            let dpi = 110.0 * q;
            let cv = Canvas::new(page, dpi, |x, y| {
                let s = dpi / 72.0;
                let (px, py) = (x as f32 / s, y as f32 / s);
                let cloud = fbm(px, py, 90.0, 4, 12) - 0.5;
                let fibre = fbm(px * 0.15, py * 2.5, 4.0, 3, 13) - 0.5;
                let speck = if hash(x as i32, y as i32, 5) > 0.9985 { -38.0 } else { 0.0 };
                let v = cloud * 22.0 + fibre * 14.0 + speck;
                [base[0] + v, base[1] + v * 0.9, base[2] + v * 0.75]
            });
            (cv.jpeg(86), "jpg")
        }
        Texture::Chalkboard => {
            let dpi = 110.0 * q;
            let smudge = [0x55 as f32, 0x66 as f32, 0x5C as f32];
            let cv = Canvas::new(page, dpi, |x, y| {
                let s = dpi / 72.0;
                let (px, py) = (x as f32 / s, y as f32 / s);
                let n = fbm(px, py, 120.0, 4, 21);
                // Wiped arcs: streaks along a slow wave.
                let wipe = (fbm(px * 0.6 + py * 0.15, py * 0.6, 40.0, 3, 22) - 0.55).max(0.0) * 1.6;
                let mut c = mix(base, smudge, (n - 0.5).max(0.0) * 0.9 + wipe * 0.5);
                let dust = hash(x as i32, y as i32, 23);
                if dust > 0.993 {
                    c = mix(c, [235.0, 235.0, 225.0], (dust - 0.993) * 60.0);
                }
                let grain = (hash(x as i32, y as i32, 24) - 0.5) * 5.0;
                [c[0] + grain, c[1] + grain, c[2] + grain]
            });
            (cv.jpeg(86), "jpg")
        }
        Texture::DotGrid => {
            let mut cv = Canvas::new(page, 150.0 * q, |_, _| base);
            let mut art = Art::new(&cv);
            let step = 5.0 * 72.0 / 25.4;
            let mut y = step;
            while y < page.h {
                let mut x = step;
                while x < page.w {
                    art.disc(x, y, 0.55, [0x8A, 0x8A, 0x8A], 1.0, false);
                    x += step;
                }
                y += step;
            }
            art.composite(&mut cv);
            (cv.png(), "png")
        }
        Texture::ArtDeco => {
            let mut cv = Canvas::new(page, 150.0 * q, |_, _| base);
            let mut art = Art::new(&cv);
            let gold = [0xB8, 0x93, 0x3E];
            let (w, h) = (page.w, page.h);
            // Sunburst fans: arcs and rays from each corner (mirrored).
            for (cx, cy, sx, sy) in [(0.0, 0.0, 1.0, 1.0), (w, 0.0, -1.0, 1.0), (0.0, h, 1.0, -1.0), (w, h, -1.0, -1.0)] {
                for k in 0..5 {
                    let r = 26.0 + k as f32 * 9.0;
                    let arc: Vec<(f32, f32)> = (0..=24).map(|i| {
                        let a = i as f32 / 24.0 * std::f32::consts::FRAC_PI_2;
                        (cx + sx * r * a.cos(), cy + sy * r * a.sin())
                    }).collect();
                    art.stroke(&arc, if k == 4 { 1.4 } else { 0.7 }, gold, 1.0);
                }
                for i in 1..9 {
                    let a = i as f32 / 9.0 * std::f32::consts::FRAC_PI_2;
                    art.stroke(&[(cx + sx * 26.0 * a.cos(), cy + sy * 26.0 * a.sin()), (cx + sx * 62.0 * a.cos(), cy + sy * 62.0 * a.sin())], 0.6, gold, 1.0);
                }
            }
            // A stepped double frame.
            for (inset, t) in [(24.0, 1.4), (29.0, 0.6)] {
                let (x0, y0, x1, y1) = (inset, inset, w - inset, h - inset);
                let st = 10.0;
                let pts = vec![
                    (x0 + st * 2.0, y0), (x1 - st * 2.0, y0), (x1 - st * 2.0, y0 + st), (x1 - st, y0 + st), (x1 - st, y0 + st * 2.0), (x1, y0 + st * 2.0),
                    (x1, y1 - st * 2.0), (x1 - st, y1 - st * 2.0), (x1 - st, y1 - st), (x1 - st * 2.0, y1 - st), (x1 - st * 2.0, y1),
                    (x0 + st * 2.0, y1), (x0 + st * 2.0, y1 - st), (x0 + st, y1 - st), (x0 + st, y1 - st * 2.0), (x0, y1 - st * 2.0),
                    (x0, y0 + st * 2.0), (x0 + st, y0 + st * 2.0), (x0 + st, y0 + st), (x0 + st * 2.0, y0 + st), (x0 + st * 2.0, y0),
                ];
                art.stroke(&pts, t, gold, 1.0);
            }
            art.composite(&mut cv);
            (cv.png(), "png")
        }
        Texture::Botanical => {
            let mut cv = Canvas::new(page, 150.0 * q, |x, y| {
                let n = fbm(x as f32, y as f32, 200.0, 2, 61) - 0.5;
                [base[0] + n * 5.0, base[1] + n * 5.0, base[2] + n * 4.0]
            });
            let mut art = Art::new(&cv);
            let (w, h) = (page.w, page.h);
            vine(&mut art, [(0.0, 40.0), (70.0, 20.0), (120.0, 70.0), (190.0, 30.0)], 3);
            vine(&mut art, [(-5.0, 30.0), (40.0, 90.0), (10.0, 150.0), (45.0, 210.0)], 5);
            vine(&mut art, [(w, h - 40.0), (w - 70.0, h - 20.0), (w - 120.0, h - 70.0), (w - 190.0, h - 30.0)], 7);
            vine(&mut art, [(w + 5.0, h - 30.0), (w - 40.0, h - 90.0), (w - 10.0, h - 150.0), (w - 45.0, h - 210.0)], 9);
            art.composite(&mut cv);
            (cv.jpeg(88), "jpg")
        }
        Texture::Terminal => {
            let dpi = 110.0 * q;
            let cv = Canvas::new(page, dpi, |x, y| {
                let s = dpi / 72.0;
                let (px, py) = (x as f32 / s, y as f32 / s);
                let (dx, dy) = (px / page.w - 0.5, py / page.h - 0.5);
                let glow = (1.0 - (dx * dx * 2.2 + dy * dy * 1.6).sqrt() * 1.4).max(0.0);
                let scan = if (py / 2.4).fract() < 0.5 { 1.0 } else { 0.72 };
                let c = [base[0] + glow * 10.0, base[1] + glow * 34.0, base[2] + glow * 14.0];
                [c[0] * scan, c[1] * scan, c[2] * scan]
            });
            (cv.jpeg(90), "jpg")
        }
        Texture::Sakura => {
            let mut cv = Canvas::new(page, 150.0 * q, |_, _| base);
            let mut art = Art::new(&cv);
            let w = page.w;
            let bark = [0x5B, 0x3A, 0x29];
            // The branch from the top right corner, with twigs.
            let main = bezier([(w + 4.0, 18.0), (w - 90.0, 10.0), (w - 150.0, 70.0), (w - 250.0, 52.0)], 40);
            art.taper(&main, 4.2, 1.0, bark);
            let twigs = [
                [(w - 70.0, 22.0), (w - 85.0, 50.0), (w - 100.0, 62.0), (w - 112.0, 88.0)],
                [(w - 150.0, 55.0), (w - 165.0, 30.0), (w - 185.0, 22.0), (w - 205.0, 12.0)],
                [(w - 200.0, 60.0), (w - 215.0, 80.0), (w - 230.0, 92.0), (w - 236.0, 110.0)],
            ];
            for t in twigs {
                let pts = bezier(t, 20);
                art.taper(&pts, 1.8, 0.5, bark);
            }
            let blossoms = [
                (w - 60.0, 30.0, 9.0), (w - 112.0, 90.0, 8.0), (w - 140.0, 58.0, 10.0), (w - 205.0, 14.0, 7.5), (w - 236.0, 112.0, 8.5),
                (w - 250.0, 52.0, 9.5), (w - 95.0, 14.0, 6.5), (w - 175.0, 75.0, 7.0), (w - 30.0, 45.0, 7.0),
            ];
            for (k, (x, y, r)) in blossoms.iter().enumerate() {
                flower(&mut art, *x, *y, *r, k as f32 * 0.7);
            }
            // Falling petals down the page.
            for k in 0..14 {
                let x = w * (0.08 + 0.85 * hash(k, 1, 301));
                let y = 140.0 + (page.h - 200.0) * hash(k, 2, 302);
                let a = hash(k, 3, 303) * std::f32::consts::TAU;
                let r = 6.0 + 4.0 * hash(k, 4, 304);
                art.poly(&leaf((x, y), (x + r * a.cos(), y + r * a.sin()), r * 0.6), [0xF4, 0xA6, 0xBC], 0.8);
            }
            art.composite(&mut cv);
            (cv.png(), "png")
        }
        Texture::Winter => {
            let (w, h) = (page.w, page.h);
            let sky = [0xC4 as f32, 0xD9 as f32, 0xEE as f32];
            let mut cv = Canvas::new(page, 150.0 * q, |x, y| {
                let s = 150.0 * q / 72.0;
                let (px, py) = (x as f32 / s, y as f32 / s);
                // Frosty sky fading into the paper, and a cold glow behind the hills.
                let top = (1.0 - py / 150.0).clamp(0.0, 1.0).powf(1.5);
                let low = ((py - (h - 230.0)) / 120.0).clamp(0.0, 1.0) * 0.55;
                let haze = (fbm(px, py, 140.0, 3, 501) - 0.5) * 0.25;
                mix(base, sky, (top + low + haze * (top + low)).clamp(0.0, 1.0))
            });
            let mut art = Art::new(&cv);
            // Rolling snow hills, back to front.
            let hill = |y0: f32, amp: f32, phase: f32, seed: u32| -> Vec<(f32, f32)> {
                let mut pts: Vec<(f32, f32)> = (0..=60)
                    .map(|i| {
                        let x = w * i as f32 / 60.0;
                        let y = y0 - amp * ((x / w * 2.4 + phase).sin() * 0.6 + (x / w * 5.1 + phase * 2.0).sin() * 0.25) - (fbm(x, 0.0, 30.0, 2, seed) - 0.5) * 8.0;
                        (x, y)
                    })
                    .collect();
                pts.push((w, h + 2.0));
                pts.push((0.0, h + 2.0));
                pts
            };
            art.poly(&hill(h - 105.0, 38.0, 0.4, 511), [0xCB, 0xDB, 0xEC], 1.0);
            // Pines on the back hill, at the sides.
            for (x, base, ht) in [(40.0, h - 92.0, 120.0), (78.0, h - 98.0, 88.0), (112.0, h - 96.0, 64.0), (w - 46.0, h - 100.0, 132.0), (w - 88.0, h - 96.0, 96.0), (w - 122.0, h - 92.0, 70.0), (w - 152.0, h - 90.0, 50.0)] {
                pine(&mut art, x, base, ht);
            }
            art.poly(&hill(h - 58.0, 26.0, 2.1, 512), [0xE2, 0xEC, 0xF6], 1.0);
            frosted_tree(&mut art, w - 215.0, h - 62.0, 150.0);
            for (x, base, ht) in [(150.0, h - 52.0, 70.0), (22.0, h - 46.0, 96.0)] {
                pine(&mut art, x, base, ht);
            }
            art.poly(&hill(h - 22.0, 12.0, 4.0, 513), [0xFA, 0xFC, 0xFF], 1.0);
            // Falling snow: soft flakes everywhere, fewer over the text; crystals at the top.
            let (mt, mr, mb, ml) = page.margins;
            for k in 0..420 {
                let x = w * hash(k, 1, 520);
                let y = (h - 40.0) * hash(k, 2, 521);
                let in_text = x > ml && x < w - mr && y > mt && y < h - mb;
                if in_text && hash(k, 3, 522) > 0.08 {
                    continue;
                }
                let r = 0.6 + 1.6 * hash(k, 4, 523).powi(2);
                art.disc(x, y, r + 0.5, [0x9F, 0xB9, 0xD3], 0.35, false);
                art.disc(x, y, r, [0xFF, 0xFF, 0xFF], 0.95, false);
            }
            for (x, y, r) in [(34.0, 30.0, 11.0), (w - 40.0, 40.0, 14.0), (w * 0.62, 22.0, 7.0), (w * 0.3, 52.0, 6.0), (w - 110.0, 70.0, 8.0)] {
                crystal(&mut art, x, y, r);
            }
            art.composite(&mut cv);
            (cv.jpeg(90), "jpg")
        }
        Texture::StarryNight => {
            let dpi = 110.0 * q;
            let violet = [0x3A as f32, 0x2A as f32, 0x6E as f32];
            let teal = [0x12 as f32, 0x3F as f32, 0x6B as f32];
            let mut cv = Canvas::new(page, dpi, |x, y| {
                let s = dpi / 72.0;
                let (px, py) = (x as f32 / s, y as f32 / s);
                let n1 = (fbm(px, py, 160.0, 5, 71) - 0.52).max(0.0) * 1.3;
                let n2 = (fbm(px + 300.0, py, 120.0, 5, 72) - 0.55).max(0.0) * 1.3;
                let c = mix(base, violet, n1);
                mix(c, teal, n2)
            });
            let mut art = Art::new(&cv);
            let cell = 14.0;
            let (nx, ny) = ((page.w / cell) as i32 + 1, (page.h / cell) as i32 + 1);
            for j in 0..ny {
                for i in 0..nx {
                    let x = (i as f32 + hash(i, j, 82)) * cell;
                    let y = (j as f32 + hash(i, j, 83)) * cell;
                    // Fewer stars behind the text.
                    let (mt, mr, mb, ml) = page.margins;
                    let in_text = x > ml - 6.0 && x < page.w - mr + 6.0 && y > mt - 6.0 && y < page.h - mb + 6.0;
                    if hash(i, j, 81) > if in_text { 0.12 } else { 0.42 } {
                        continue;
                    }
                    let m = hash(i, j, 84).powi(3);
                    let r = 0.25 + m * 1.1;
                    art.disc(x, y, r * 3.0, [0xB8, 0xC4, 0xFF], 0.12, false);
                    art.disc(x, y, r, [0xFF, 0xFF, 0xF4], 0.95, false);
                    if m > 0.6 {
                        art.stroke(&[(x - r * 5.0, y), (x + r * 5.0, y)], 0.3, [0xFF, 0xFF, 0xF4], 0.7);
                        art.stroke(&[(x, y - r * 5.0), (x, y + r * 5.0)], 0.3, [0xFF, 0xFF, 0xF4], 0.7);
                    }
                }
            }
            art.composite(&mut cv);
            (cv.jpeg(90), "jpg")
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
