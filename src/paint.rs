//! The Styling Brush: art painted onto a page, behind the text, that stays on its page.
//!
//! Painting marks areas; effects come after. Each page keeps **layers** in a document variable
//! (`w:docVar` "RDW.Paint.<page>", page = 0-based physical page): a layer is the brush strokes
//! that drew its area (radius + points in page coordinates; erasing strokes remove) and the
//! effect assigned to it, if any (a page style whose look fills the area). Layers never
//! overlap: where a newer layer covers an older one, the newer one has that spot. Layers
//! without an effect are only shown in the editor (as coloured highlights); the page's picture
//! shows every layer that has an effect, with soft edges.
//!
//! The picture is an ordinary floating picture behind the text, positioned from the page's
//! corner (`wp:anchor`, `relativeFrom="page"`, `behindDoc="1"`, named "RDW Page Paint <page>"),
//! so Word and LibreOffice show it where it was painted. Its anchor is a character in the first
//! text line of its page; `sync_paint` moves the anchor whenever the text reflows, so the art
//! never travels with the text. Text, pictures and the pointer can't select or delete it: only
//! the brush changes it (a deleted anchor is put back from the strokes).

use crate::document::Document;
use crate::edit;
use crate::layout::{Layout, Story};
use crate::model::{Block, Inline, RunItem};
use crate::opc;
use crate::pagestyle::{self, PageBox, Texture};
use crate::props::SETTINGS_ORDER;
use crate::xml::{self, Element, Node};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const VAR_PREFIX: &str = "RDW.Paint.";
pub const NAME_PREFIX: &str = "RDW Page Paint ";
/// Resolution of the painted pictures (dots per inch).
const DPI: f32 = 150.0;
/// Soft edge of a brush stroke (pixels).
const FEATHER: f32 = 1.6;

/// A page's painted picture: PNG bytes and where it goes (x, y, w, h in points).
pub type Rendered = (Vec<u8>, (f32, f32, f32, f32));
type LookCache = Mutex<HashMap<(String, u32, u32), std::sync::Arc<image::RgbImage>>>;

/// One brush stroke: its radius and path (points); `erase` strokes remove from the area.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub erase: bool,
    pub r: f32,
    pub pts: Vec<(f32, f32)>,
}

/// A painted area and its effect (a page style id), if one is assigned.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layer {
    pub effect: Option<String>,
    pub strokes: Vec<Stroke>,
}

/// Layers as text: `effect:stroke;stroke…` per layer (`-` = no effect), layers separated by `#`,
/// a stroke = `[!]r x,y x,y …` (`!` erases).
pub fn encode(layers: &[Layer]) -> String {
    layers
        .iter()
        .map(|l| {
            let strokes: Vec<String> = l
                .strokes
                .iter()
                .map(|s| {
                    let pts: Vec<String> = s.pts.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
                    format!("{}{:.1} {}", if s.erase { "!" } else { "" }, s.r, pts.join(" "))
                })
                .collect();
            format!("{}:{}", l.effect.as_deref().unwrap_or("-"), strokes.join(";"))
        })
        .collect::<Vec<_>>()
        .join("#")
}

pub fn decode(s: &str) -> Vec<Layer> {
    s.split('#')
        .filter_map(|part| {
            // Effect ids may hold a colon themselves (`serpent:basilisk`); strokes never do.
            let (effect, strokes) = part.rsplit_once(':')?;
            let strokes: Vec<Stroke> = strokes
                .split(';')
                .filter_map(|st| {
                    let mut it = st.split_whitespace();
                    let r0 = it.next()?;
                    let (erase, r) = match r0.strip_prefix('!') {
                        Some(r) => (true, r),
                        None => (false, r0),
                    };
                    let pts: Vec<(f32, f32)> = it
                        .filter_map(|p| {
                            let (x, y) = p.split_once(',')?;
                            Some((x.parse().ok()?, y.parse().ok()?))
                        })
                        .collect();
                    (!pts.is_empty()).then_some(Stroke { erase, r: r.parse().ok()?, pts })
                })
                .collect();
            (!strokes.is_empty()).then(|| Layer { effect: (effect != "-" && !effect.is_empty()).then(|| effect.to_string()), strokes })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Drawing

/// The look an effect paints, as RGB pixels at `dpi` for the page (cached).
fn effect_pixels(effect: &str, page: &PageBox, dpi: f32) -> std::sync::Arc<image::RgbImage> {
    static CACHE: OnceLock<LookCache> = OnceLock::new();
    let (w, h) = ((page.w * dpi / 72.0).round().max(1.0) as u32, (page.h * dpi / 72.0).round().max(1.0) as u32);
    let key = (effect.to_string(), w, h);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(img) = cache.lock().expect("paint cache").get(&key) {
        return img.clone();
    }
    let st = pagestyle::style(effect);
    let paper = st.map(|s| s.paper).unwrap_or("FFFFFF");
    let texture = st.map(|s| s.texture).unwrap_or(Texture::None);
    let img = pagestyle::texture_image(texture, page, paper)
        .and_then(|(bytes, _)| image::load_from_memory(&bytes).ok())
        .map(|i| image::imageops::resize(&i.to_rgb8(), w, h, image::imageops::FilterType::Triangle))
        .unwrap_or_else(|| {
            let c = crate::props::Color::from_hex(paper).unwrap_or(crate::props::Color::WHITE);
            image::RgbImage::from_pixel(w, h, image::Rgb([c.0, c.1, c.2]))
        });
    let img = std::sync::Arc::new(img);
    let mut c = cache.lock().expect("paint cache");
    if c.len() > 24 {
        c.clear();
    }
    c.insert(key, img.clone());
    img
}

/// Pixel size of a page at `dpi`.
fn px_size(page: &PageBox, dpi: f32) -> (u32, u32) {
    ((page.w * dpi / 72.0).round().max(1.0) as u32, (page.h * dpi / 72.0).round().max(1.0) as u32)
}

/// Coverage of one layer's area (its strokes in order, erasing included) at `dpi`.
fn layer_mask(l: &Layer, w: u32, h: u32, dpi: f32) -> Vec<f32> {
    let s = dpi / 72.0;
    let feather = FEATHER * dpi / DPI;
    let mut m = vec![0.0f32; (w * h) as usize];
    for st in &l.strokes {
        let rp = (st.r * s).max(0.5);
        // Dabs along the path, close enough to look continuous.
        let mut dabs: Vec<(f32, f32)> = Vec::new();
        for p in &st.pts {
            let p = (p.0 * s, p.1 * s);
            match dabs.last().copied() {
                Some(q) => {
                    let n = ((p.0 - q.0).hypot(p.1 - q.1) / (rp * 0.3).max(0.5)).ceil() as usize;
                    for k in 1..=n {
                        let t = k as f32 / n as f32;
                        dabs.push((q.0 + (p.0 - q.0) * t, q.1 + (p.1 - q.1) * t));
                    }
                }
                None => dabs.push(p),
            }
        }
        for (x, y) in dabs {
            let (x0, x1) = (((x - rp - feather).floor().max(0.0)) as u32, ((x + rp + feather).ceil().max(0.0) as u32).min(w));
            let (y0, y1) = (((y - rp - feather).floor().max(0.0)) as u32, ((y + rp + feather).ceil().max(0.0) as u32).min(h));
            for py in y0..y1 {
                for px in x0..x1 {
                    let d = (px as f32 + 0.5 - x).hypot(py as f32 + 0.5 - y);
                    let cov = ((rp - d) / feather + 0.5).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let i = (py * w + px) as usize;
                        m[i] = if st.erase { m[i] * (1.0 - cov) } else { m[i].max(cov) };
                    }
                }
            }
        }
    }
    m
}

/// Every layer's coverage with the overlaps given to the newer layer.
pub fn layer_masks(layers: &[Layer], page: &PageBox, dpi: f32) -> (u32, u32, Vec<Vec<f32>>) {
    let (w, h) = px_size(page, dpi);
    let mut masks: Vec<Vec<f32>> = layers.iter().map(|l| layer_mask(l, w, h, dpi)).collect();
    // Newer layers take their spot from every older one.
    let mut above = vec![0.0f32; (w * h) as usize];
    for m in masks.iter_mut().rev() {
        for (v, a) in m.iter_mut().zip(above.iter_mut()) {
            let own = *v;
            *v *= 1.0 - *a;
            *a = a.max(own);
        }
    }
    (w, h, masks)
}

/// Does the layer still cover anything?
pub fn layer_is_empty(l: &Layer, page: &PageBox) -> bool {
    let dpi = 24.0;
    let (w, h) = px_size(page, dpi);
    layer_mask(l, w, h, dpi).iter().all(|v| *v < 0.05)
}

/// Highlight colours of unassigned layers in the editor (cycled).
pub const LAYER_TINTS: [[u8; 3]; 6] = [[0xE8, 0x5D, 0x75], [0x3D, 0x9B, 0xE9], [0x4C, 0xB8, 0x72], [0xF2, 0xA1, 0x3B], [0x9B, 0x6B, 0xD8], [0x2B, 0xB3, 0xB1]];

/// The editor's highlight of the layers (at a low `dpi`): each layer in its tint, those with an
/// effect fainter. Also each layer's centre (points), for its number label.
pub fn layer_overlay(layers: &[Layer], page: &PageBox, dpi: f32) -> (image::RgbaImage, Vec<Option<(f32, f32)>>) {
    let (w, h, masks) = layer_masks(layers, page, dpi);
    let mut img = image::RgbaImage::new(w, h);
    let mut centres = Vec::new();
    for (k, m) in masks.iter().enumerate() {
        let tint = LAYER_TINTS[k % LAYER_TINTS.len()];
        let strength = if layers[k].effect.is_some() { 0.18 } else { 0.42 };
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for (i, v) in m.iter().enumerate() {
            if *v <= 0.02 {
                continue;
            }
            let (x, y) = ((i as u32 % w), (i as u32 / w));
            sx += x as f32 * v;
            sy += y as f32 * v;
            n += v;
            let a = (v * strength * 255.0).round() as u8;
            let p = img.get_pixel_mut(x, y);
            if a > p[3] {
                *p = image::Rgba([tint[0], tint[1], tint[2], a]);
            }
        }
        let k = 72.0 / dpi;
        centres.push((n > 0.0).then(|| (sx / n * k, sy / n * k)));
    }
    (img, centres)
}

/// The painted picture of a page: PNG bytes and where it goes (x, y, w, h in points), or None
/// when no layer with an effect covers anything.
pub fn render(layers: &[Layer], page: &PageBox) -> Option<Rendered> {
    if layers.iter().all(|l| l.effect.is_none()) {
        return None;
    }
    // Small painted areas (ornaments round a page number) get twice the detail.
    let area: f32 = layers
        .iter()
        .flat_map(|l| l.strokes.iter())
        .filter(|st| !st.erase)
        .map(|st| {
            let (x0, x1) = st.pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
            let (y0, y1) = st.pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            (x1 - x0 + 2.0 * st.r) * (y1 - y0 + 2.0 * st.r)
        })
        .sum();
    let dpi = if area < page.w * page.h * 0.2 { DPI * 2.0 } else { DPI };
    let (w, h) = px_size(page, dpi);
    let raw: Vec<Vec<f32>> = layers.iter().map(|l| layer_mask(l, w, h, dpi)).collect();
    // What each layer may show: not where a newer layer is.
    let mut free: Vec<Vec<f32>> = Vec::with_capacity(layers.len());
    let mut above = vec![0.0f32; (w * h) as usize];
    for m in raw.iter().rev() {
        free.push(above.iter().map(|a| 1.0 - a).collect());
        for (a, v) in above.iter_mut().zip(m.iter()) {
            *a = a.max(*v);
        }
    }
    free.reverse();
    // Each layer's own picture: a look through its area, or its art (serpents).
    enum Paint {
        Look(std::sync::Arc<image::RgbImage>),
        Art(image::RgbaImage),
    }
    let paints: Vec<Option<Paint>> = layers
        .iter()
        .map(|l| {
            let e = l.effect.as_deref()?;
            if crate::serpents::is_serpent(e) {
                crate::serpents::draw(e, l, page, dpi).map(Paint::Art)
            } else if crate::ornaments::is_ornament(e) {
                crate::ornaments::draw(e, l, page, dpi).map(Paint::Art)
            } else {
                Some(Paint::Look(effect_pixels(e, page, dpi)))
            }
        })
        .collect();
    let mut img = image::RgbaImage::new(w, h);
    let (mut minx, mut miny, mut maxx, mut maxy) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
            for (k, p) in paints.iter().enumerate() {
                let (p, ma) = match p {
                    Some(Paint::Look(look)) => (*look.get_pixel(x, y), raw[k][i] * free[k][i]),
                    Some(Paint::Art(art)) => {
                        let q = art.get_pixel(x, y);
                        (image::Rgb([q[0], q[1], q[2]]), q[3] as f32 / 255.0 * free[k][i])
                    }
                    None => continue,
                };
                if ma <= 0.0 {
                    continue;
                }
                let oa = ma + a * (1.0 - ma);
                for j in 0..3 {
                    c[j] = (p[j] as f32 * ma + c[j] * a * (1.0 - ma)) / oa.max(1e-6);
                }
                a = oa;
            }
            if a > 0.004 {
                img.put_pixel(x, y, image::Rgba([c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, (a.min(1.0) * 255.0).round() as u8]));
                minx = minx.min(x);
                miny = miny.min(y);
                maxx = maxx.max(x);
                maxy = maxy.max(y);
            }
        }
    }
    if maxx < minx || maxy < miny {
        return None;
    }
    let crop = image::imageops::crop_imm(&img, minx, miny, maxx - minx + 1, maxy - miny + 1).to_image();
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(crop).write_to(&mut out, image::ImageFormat::Png).expect("png encode");
    let k = 72.0 / dpi;
    Some((out.into_inner(), (minx as f32 * k, miny as f32 * k, (maxx - minx + 1) as f32 * k, (maxy - miny + 1) as f32 * k)))
}

/// The floating picture element (`w:drawing`) for page `page`.
fn drawing(rid: &str, (x, y, w, h): (f32, f32, f32, f32), id: u32, page: usize) -> Element {
    let emu = |pt: f32| (pt * 12700.0).round() as i64;
    let name = format!("{NAME_PREFIX}{page}");
    let (cx, cy) = (emu(w), emu(h));
    let x = format!(
        r#"<w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{}" behindDoc="1" locked="1" layoutInCell="0" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="{name}" descr="Painted page art"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
        // Under every other behind-text object.
        251_000_000 + page as u32,
        emu(x),
        emu(y)
    );
    xml::parse_str(&x).expect("paint drawing").root
}

/// The page a painted picture belongs to, from its name.
fn paint_page(d: &Element) -> Option<usize> {
    d.find_local("docPr")?.attr("name")?.strip_prefix(NAME_PREFIX)?.parse().ok()
}

/// Where the painted pictures' anchors are: (paragraph path, offset, page they belong to).
fn anchors(blocks: &[Block], prefix: &[usize], out: &mut Vec<(Vec<usize>, usize, usize)>) {
    fn walk(items: &[Inline], off: &mut usize, path: &[usize], out: &mut Vec<(Vec<usize>, usize, usize)>) {
        for it in items {
            match it {
                Inline::Run(r) => {
                    for item in &r.items {
                        if let RunItem::Drawing(d) = item
                            && let Some(pg) = paint_page(d)
                        {
                            out.push((path.to_vec(), *off, pg));
                        }
                        *off += crate::model::item_len(item);
                    }
                }
                Inline::Container { shell, children } if shell.name != "w:del" && shell.name != "w:moveFrom" => walk(children, off, path, out),
                _ => {}
            }
        }
    }
    for (i, b) in blocks.iter().enumerate() {
        let mut path = prefix.to_vec();
        path.push(i);
        match b {
            Block::Paragraph(p) => walk(&p.inlines, &mut 0, &path, out),
            Block::Table(t) => {
                for (ri, row) in t.rows.iter().enumerate() {
                    let crate::model::RowItem::Row(row) = row else { continue };
                    for (ci, cell) in row.cells.iter().enumerate() {
                        if let crate::model::CellItem::Cell(c) = cell {
                            let mut cp = path.clone();
                            cp.extend([ri, ci]);
                            anchors(&c.blocks, &cp, out);
                        }
                    }
                }
            }
            Block::Sdt { content, .. } => anchors(content, &path, out),
            _ => {}
        }
    }
}

/// A change `sync_paint` made to the body text: a character added (+1) or removed (−1) at
/// (paragraph path, offset). Carets after it in the same paragraph move by `delta`.
#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    pub path: Vec<usize>,
    pub off: usize,
    pub delta: isize,
}

impl Document {
    /// Every page with painted layers: (page, layers), in page order.
    pub fn paintings(&self) -> Vec<(usize, Vec<Layer>)> {
        let settings = self.aux_root(opc::REL_SETTINGS);
        let Some(vars) = settings.child("w:docVars") else { return Vec::new() };
        let mut out: Vec<(usize, Vec<Layer>)> = vars
            .elements()
            .filter_map(|e| {
                let page = e.attr("w:name")?.strip_prefix(VAR_PREFIX)?.parse().ok()?;
                let layers = decode(e.attr("w:val")?);
                (!layers.is_empty()).then_some((page, layers))
            })
            .collect();
        out.sort_by_key(|p| p.0);
        out
    }

    pub fn page_layers(&self, page: usize) -> Vec<Layer> {
        self.paintings().into_iter().find(|p| p.0 == page).map(|p| p.1).unwrap_or_default()
    }

    fn set_paint_var(&mut self, page: usize, layers: &[Layer]) {
        let mut s = self.aux_root(opc::REL_SETTINGS);
        let name = format!("{VAR_PREFIX}{page}");
        if let Some(vars) = s.child_mut("w:docVars") {
            vars.children.retain(|n| !matches!(n, Node::Element(e) if e.attr("w:name") == Some(name.as_str())));
        }
        if !layers.is_empty() {
            let vars = s.ensure_child("w:docVars", SETTINGS_ORDER);
            vars.children.push(Node::Element(Element::new("w:docVar").with_attr("w:name", name.as_str()).with_attr("w:val", encode(layers).as_str())));
        }
        s.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "w:docVars" && e.children.is_empty()));
        self.set_aux_root(opc::REL_SETTINGS, &s);
    }

    /// Store the page's layers (layers left empty are dropped) and redraw its picture.
    pub fn set_page_layers(&mut self, page: usize, mut layers: Vec<Layer>, pb: &PageBox) {
        layers.retain(|l| !layer_is_empty(l, pb));
        let rendered = render(&layers, pb);
        self.set_paint_var(page, &layers);
        self.update_paint_picture(page, rendered);
    }

    /// Paint a stroke on page `page`: into layer `layer`, or (None, or an index past the end) a
    /// new layer. Returns the layer's index.
    pub fn paint_stroke(&mut self, page: usize, layer: Option<usize>, stroke: Stroke, pb: &PageBox) -> usize {
        let mut layers = self.page_layers(page);
        let k = match layer.filter(|k| *k < layers.len()) {
            Some(k) => k,
            None => {
                layers.push(Layer::default());
                layers.len() - 1
            }
        };
        layers[k].strokes.push(Stroke { erase: false, ..stroke });
        self.set_page_layers(page, layers, pb);
        k
    }

    /// Erase along a stroke on page `page`, from every layer.
    pub fn erase_stroke(&mut self, page: usize, stroke: Stroke, pb: &PageBox) {
        let mut layers = self.page_layers(page);
        if layers.is_empty() {
            return;
        }
        for l in layers.iter_mut() {
            l.strokes.push(Stroke { erase: true, ..stroke.clone() });
        }
        self.set_page_layers(page, layers, pb);
    }

    /// Assign (or with None, take away) layer `layer`'s effect.
    pub fn set_layer_effect(&mut self, page: usize, layer: usize, effect: Option<&str>, pb: &PageBox) {
        let mut layers = self.page_layers(page);
        if let Some(l) = layers.get_mut(layer) {
            l.effect = effect.map(str::to_string);
            self.set_page_layers(page, layers, pb);
        }
    }

    /// Delete layer `layer` of page `page`.
    pub fn remove_layer(&mut self, page: usize, layer: usize, pb: &PageBox) {
        let mut layers = self.page_layers(page);
        if layer < layers.len() {
            layers.remove(layer);
            self.set_page_layers(page, layers, pb);
        }
    }

    /// Remove all paint from page `page`.
    pub fn clear_page_paint(&mut self, page: usize) {
        self.set_paint_var(page, &[]);
        self.update_paint_picture(page, None);
    }

    /// Store a page's picture under a name of its own (the renderer caches pictures by name, so a
    /// changed picture needs a new one) and drop the page's earlier pictures; returns the rId.
    fn store_paint_picture(&mut self, page: usize, bytes: Option<Vec<u8>>) -> Option<String> {
        use std::hash::{Hash, Hasher};
        let prefix = format!("word/media/rdw-paint-{page}-");
        let media = bytes.as_ref().map(|b| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            b.hash(&mut h);
            format!("{prefix}{:016x}.png", h.finish())
        });
        let main = self.main_part.clone();
        let old: Vec<String> = self.package.parts.iter().map(|p| p.name.clone()).filter(|n| n.starts_with(&prefix) && Some(n) != media.as_ref()).collect();
        for name in old {
            for r in self.package.rels(&main) {
                if !r.external && opc::Package::resolve_target(&main, &r.target) == name {
                    self.package.remove_rel(&main, &r.id);
                    self.rel_targets.remove(&(main.clone(), r.id.clone()));
                }
            }
            self.package.remove(&name);
            self.images.remove(&name);
        }
        let (bytes, media) = (bytes?, media?);
        Some(self.ensure_image_part(&main, &media, bytes))
    }

    /// Store the page's picture and update the anchored drawing if there is one (its size and
    /// place change with the painted area). Without a picture, the media is dropped; the anchor
    /// goes on the next `sync_paint`.
    fn update_paint_picture(&mut self, page: usize, rendered: Option<Rendered>) {
        let Some((bytes, rect)) = rendered else {
            self.store_paint_picture(page, None);
            return;
        };
        let Some(rid) = self.store_paint_picture(page, Some(bytes)) else { return };
        let mut list = Vec::new();
        anchors(&self.body, &[], &mut list);
        for (path, off, pg) in list {
            if pg != page {
                continue;
            }
            let id = self.next_drawing_id();
            if let Some(p) = edit::para_mut(self, &Story::Body, &path) {
                replace_drawing_at(p, off, drawing(&rid, rect, id, page));
            }
        }
    }

    /// Store `bytes` at `media` and make sure `part` relates to it; returns the rId.
    fn ensure_image_part(&mut self, part: &str, media: &str, bytes: Vec<u8>) -> String {
        self.package.set(media, bytes.clone());
        self.package.ensure_default_content_type("png", "image/png");
        // A new Arc: the layout notices the picture changed.
        self.images.insert(media.to_string(), std::sync::Arc::new(bytes));
        let existing = self.package.rels(part).into_iter().find(|r| r.rel_type == opc::REL_IMAGE && !r.external && opc::Package::resolve_target(part, &r.target) == media);
        let rid = match existing {
            Some(r) => r.id,
            None => self.package.add_rel(part, opc::REL_IMAGE, media.trim_start_matches("word/"), false),
        };
        self.rel_targets.insert((part.to_string(), rid.clone()), (media.to_string(), false));
        rid
    }

    /// Is the object at (body paragraph `path`, offset `off`) painted page art?
    pub fn is_paint_at(&self, path: &[usize], off: usize) -> bool {
        let mut list = Vec::new();
        anchors(&self.body, &[], &mut list);
        list.iter().any(|(p, o, _)| p == path && *o == off)
    }

    /// Keep every page's painted picture on its page: anchors on the wrong page (the text
    /// moved), duplicated, or for pages without paint are removed; missing ones are added at
    /// the start of the first body line of their page. Returns the text changes made.
    pub fn sync_paint(&mut self, layout: &Layout) -> Vec<Shift> {
        let paintings = self.paintings();
        let mut list = Vec::new();
        anchors(&self.body, &[], &mut list);
        if paintings.is_empty() && list.is_empty() {
            return Vec::new();
        }
        // The page showing (path, off).
        let page_of = |path: &[usize], off: usize| -> Option<usize> {
            layout.pages.iter().position(|pg| {
                pg.lines.iter().any(|l| l.story == Story::Body && l.path == path && off >= l.start && (off < l.end || (off == l.end && (l.end == l.para_len || l.start == l.end))))
            })
        };
        let mut keep: Vec<usize> = Vec::new();
        let mut remove: Vec<(Vec<usize>, usize)> = Vec::new();
        for (path, off, pg) in &list {
            let wanted = paintings.iter().any(|p| p.0 == *pg && p.1.iter().any(|l| l.effect.is_some())) && *pg < layout.pages.len();
            if wanted && !keep.contains(pg) && page_of(path, *off) == Some(*pg) {
                keep.push(*pg);
            } else {
                remove.push((path.clone(), *off));
            }
        }
        let mut shifts = Vec::new();
        // Remove from the end of each paragraph first, so earlier offsets stay right.
        remove.sort_by(|a, b| b.cmp(a));
        for (path, off) in &remove {
            if let Some(p) = edit::para_mut(self, &Story::Body, path) {
                p.delete_range(*off, off + 1);
                p.cleanup();
                shifts.push(Shift { path: path.clone(), off: *off, delta: -1 });
            }
        }
        let mut id = self.next_drawing_id();
        for (pg, layers) in &paintings {
            if keep.contains(pg) || *pg >= layout.pages.len() || layers.iter().all(|l| l.effect.is_none()) {
                continue;
            }
            let page = &layout.pages[*pg];
            let Some(line) = page.lines.iter().find(|l| l.story == Story::Body) else { continue };
            // Offsets in this paragraph moved where anchors were just removed before them.
            let removed_before = remove.iter().filter(|(p, o)| *p == line.path && *o < line.start).count();
            let at = line.start - removed_before;
            let pb = PageBox { w: page.width, h: page.height, margins: page.margins };
            let rect = match render(layers, &pb) {
                Some((bytes, rect)) => self.store_paint_picture(*pg, Some(bytes)).map(|rid| (rid, rect)),
                None => None,
            };
            let Some((rid, rect)) = rect else { continue };
            if let Some(p) = edit::para_mut(self, &Story::Body, &line.path) {
                p.insert_item(at, RunItem::Drawing(drawing(&rid, rect, id, *pg)), None);
                p.cleanup();
                id += 1;
                shifts.push(Shift { path: line.path.clone(), off: at, delta: 1 });
            }
        }
        shifts
    }
}

/// Replace the drawing that starts at offset `off` of `p`.
fn replace_drawing_at(p: &mut crate::model::Paragraph, off: usize, d: Element) {
    fn walk(items: &mut [Inline], pos: &mut usize, off: usize, d: &Element) -> bool {
        for it in items.iter_mut() {
            match it {
                Inline::Run(r) => {
                    for item in r.items.iter_mut() {
                        if *pos == off && matches!(item, RunItem::Drawing(_)) {
                            *item = RunItem::Drawing(d.clone());
                            return true;
                        }
                        *pos += crate::model::item_len(item);
                    }
                }
                Inline::Container { shell, children } if shell.name != "w:del" && shell.name != "w:moveFrom" => {
                    if walk(children, pos, off, d) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }
    walk(&mut p.inlines, &mut 0, off, &d);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::FontDb;
    use crate::layout::{layout_document, LayoutOptions};

    const LETTER: PageBox = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };

    fn stroke(r: f32, pts: &[(f32, f32)]) -> Stroke {
        Stroke { erase: false, r, pts: pts.to_vec() }
    }

    #[test]
    fn layers_round_trip_as_text() {
        let l = vec![
            Layer { effect: Some("winter".into()), strokes: vec![stroke(20.0, &[(10.0, 20.5), (30.0, 40.0)]), Stroke { erase: true, r: 8.0, pts: vec![(15.0, 25.0)] }] },
            Layer { effect: None, strokes: vec![stroke(5.0, &[(1.0, 2.0)])] },
            Layer { effect: Some("serpent:basilisk".into()), strokes: vec![stroke(9.0, &[(3.0, 4.0), (5.0, 6.0)])] },
        ];
        assert_eq!(decode(&encode(&l)), l);
    }

    #[test]
    fn painting_layers_and_erasing() {
        let mut d = Document::new_blank();
        // Painting alone draws nothing: the layer has no effect yet.
        let k = d.paint_stroke(0, None, stroke(30.0, &[(100.0, 100.0), (300.0, 100.0)]), &LETTER);
        assert_eq!(k, 0);
        assert!(render(&d.page_layers(0), &LETTER).is_none());
        d.set_layer_effect(0, 0, Some("parchment"), &LETTER);
        let (_, r) = render(&d.page_layers(0), &LETTER).expect("painted");
        assert!((r.0 - 70.0).abs() < 3.0 && (r.2 - 260.0).abs() < 4.0, "{r:?}");
        // A second stroke makes a second layer; overlapping spots belong to the newer one.
        assert_eq!(d.paint_stroke(0, None, stroke(30.0, &[(300.0, 100.0)]), &LETTER), 1);
        let (_, _, m) = layer_masks(&d.page_layers(0), &LETTER, 36.0);
        let at = |x: f32, y: f32| ((y * 0.5) as usize) * ((612.0 * 0.5) as usize) + (x * 0.5) as usize;
        assert!(m[0][at(300.0, 100.0)] < 0.05 && m[1][at(300.0, 100.0)] > 0.9);
        // Erasing everything removes both layers.
        d.erase_stroke(0, stroke(400.0, &[(200.0, 100.0)]), &LETTER);
        assert!(d.page_layers(0).is_empty());
    }

    /// Paint stays on its page while the text before it grows, and comes back when deleted.
    #[test]
    fn paint_stays_on_its_page() {
        let fonts = FontDb::load_system();
        let opts = LayoutOptions::default();
        let mut d = Document::new_blank();
        let para = |t: &str| format!(r#"<w:p><w:r><w:t>{t}</w:t></w:r></w:p>"#);
        let mut body = String::new();
        for i in 0..120 {
            body.push_str(&para(&format!("Paragraph {i} of a long document that runs over several pages.")));
        }
        let x = format!(r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{body}</w:body>"#);
        d.body = crate::model::parse_blocks(&xml::parse_str(&x).unwrap().root);
        let l = layout_document(&d, &fonts, &opts);
        assert!(l.pages.len() >= 3);
        d.paint_stroke(1, None, stroke(40.0, &[(100.0, 100.0), (200.0, 300.0)]), &LETTER);
        d.set_layer_effect(1, 0, Some("winter"), &LETTER);
        let shifts = d.sync_paint(&l);
        assert_eq!(shifts.len(), 1);
        let on_page = |d: &Document| -> Vec<usize> {
            let l = layout_document(d, &fonts, &opts);
            l.pages.iter().enumerate().filter(|(_, p)| p.objects.iter().any(|o| d.is_paint_at(&o.path, o.off))).map(|(i, _)| i).collect()
        };
        assert_eq!(on_page(&d), vec![1]);
        // Insert 30 paragraphs at the top: the text slides down, the paint stays on page 2.
        let extra: Vec<Block> = (0..30).map(|i| {
            let x = format!(r#"<w:body xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}</w:body>"#, para(&format!("New {i}")));
            crate::model::parse_blocks(&xml::parse_str(&x).unwrap().root).remove(0)
        }).collect();
        d.body.splice(0..0, extra);
        let l = layout_document(&d, &fonts, &opts);
        assert!(!d.sync_paint(&l).is_empty(), "the anchor moved");
        assert_eq!(on_page(&d), vec![1]);
        let l = layout_document(&d, &fonts, &opts);
        assert!(d.sync_paint(&l).is_empty(), "stable after one pass");
        // Deleting the anchor's character puts it back.
        let mut list = Vec::new();
        anchors(&d.body, &[], &mut list);
        let (path, off, _) = list[0].clone();
        edit::para_mut(&mut d, &Story::Body, &path).unwrap().delete_range(off, off + 1);
        let l = layout_document(&d, &fonts, &opts);
        d.sync_paint(&l);
        assert_eq!(on_page(&d), vec![1]);
        // Saved and opened again, it's still there; clearing removes it.
        let dir = std::env::temp_dir().join(format!("rdw-paint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.docx");
        d.save_as(&path).unwrap();
        let mut back = Document::open(&path).unwrap();
        assert_eq!(back.page_layers(1).len(), 1);
        assert_eq!(on_page(&back), vec![1]);
        back.clear_page_paint(1);
        let l = layout_document(&back, &fonts, &opts);
        back.sync_paint(&l);
        assert!(on_page(&back).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
