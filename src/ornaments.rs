//! Art for the Styling Brush that fits the painted area (Part A of the art pack): icicles that
//! hang from the area's top edge, frames drawn around its bounds, and page-number ornaments
//! centred in it with a light middle for the number (Insert ▸ Page Number ▸ template page
//! number). All original, procedural art.

use crate::pagestyle::{bezier, crystal, flower, hash, leaf, mix, vine, Art, PageBox};
use crate::paint::Layer;

/// The art: (effect id, name, group).
pub const KINDS: &[(&str, &str, &str)] = &[
    ("art:icicles", "Icicles", "Winter"),
    ("frame:clockwork", "Clockwork Frame", "Frames"),
    ("frame:vines", "Vine Frame", "Frames"),
    ("frame:abstract", "Abstract Frame", "Frames"),
    ("orn:gear", "Gear", "Page number ornaments"),
    ("orn:clock", "Clock Face", "Page number ornaments"),
    ("orn:compass", "Compass Rose", "Page number ornaments"),
    ("orn:key", "Key", "Page number ornaments"),
    ("orn:owl", "Owl", "Page number ornaments"),
    ("orn:cat", "Cat and Moon", "Page number ornaments"),
    ("orn:swirl", "Swirl", "Page number ornaments"),
    ("orn:banner", "Ribbon Banner", "Page number ornaments"),
    ("orn:ouroboros", "Ouroboros Ring", "Page number ornaments"),
    ("orn:basilisk", "Basilisk Ring", "Page number ornaments"),
];

/// The groups in display order.
pub const GROUPS: [&str; 3] = ["Winter", "Frames", "Page number ornaments"];

pub fn is_ornament(effect: &str) -> bool {
    KINDS.iter().any(|k| k.0 == effect)
}

pub fn name(effect: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.0 == effect).map(|k| k.1)
}

type C = [u8; 3];
const BRASS: C = [0xB0, 0x8D, 0x57];
const BRASS_DARK: C = [0x6A, 0x50, 0x2A];
const COPPER: C = [0xA0, 0x64, 0x3A];
const CREAM: C = [0xF4, 0xEB, 0xD3];
const INK: C = [0x3A, 0x2E, 0x22];

fn lerp(a: C, b: C, t: f32) -> C {
    let m = mix([a[0] as f32, a[1] as f32, a[2] as f32], [b[0] as f32, b[1] as f32, b[2] as f32], t);
    [m[0].round() as u8, m[1].round() as u8, m[2].round() as u8]
}

/// The painted area's bounds (points): x0, y0, x1, y1.
fn bounds(layer: &Layer) -> Option<(f32, f32, f32, f32)> {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for st in layer.strokes.iter().filter(|s| !s.erase) {
        for (x, y) in &st.pts {
            b = (b.0.min(x - st.r), b.1.min(y - st.r), b.2.max(x + st.r), b.3.max(y + st.r));
        }
    }
    (b.2 > b.0).then_some(b)
}

/// Polished metal: light from the top left, a specular band, darker to the bottom right.
fn metal(base: C, cx: f32, cy: f32, r: f32) -> impl Fn(f32, f32) -> (C, f32) {
    move |x, y| {
        let t = (((x - cx) + (y - cy)) / (2.0 * r)).clamp(-1.0, 1.0);
        let c = lerp(lerp(base, [255, 250, 235], 0.38), lerp(base, [0, 0, 0], 0.45), (t + 1.0) / 2.0);
        let spec = (-((t + 0.42) / 0.13).powi(2)).exp() * 0.55;
        (lerp(c, [255, 252, 240], spec), 1.0)
    }
}

/// A soft shadow under the art (offset down and right), as if it lay on the page.
fn drop_shadow(img: image::RgbaImage, s: f32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let (ox, oy) = ((1.4 * s).round() as i64, (2.0 * s).round() as i64);
    let mut a = vec![0.0f32; (w * h) as usize];
    for (x, y, p) in img.enumerate_pixels() {
        let (tx, ty) = (x as i64 + ox, y as i64 + oy);
        if tx < w as i64 && ty < h as i64 {
            a[(ty as u32 * w + tx as u32) as usize] = p[3] as f32 / 255.0;
        }
    }
    let r = (1.6 * s).max(1.0) as usize;
    let a = crate::serpents::box_blur(&crate::serpents::box_blur(&a, w, h, r), w, h, r);
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let sh = a[(y * w + x) as usize] * 0.38;
        let src = img.get_pixel(x, y);
        let fa = src[3] as f32 / 255.0;
        let oa = fa + sh * (1.0 - fa);
        if oa > 0.0 {
            let c = |i: usize| ((src[i] as f32 * fa + 20.0 * sh * (1.0 - fa)) / oa).round() as u8;
            *p = image::Rgba([c(0), c(1), c(2), (oa * 255.0).round() as u8]);
        }
    }
    out
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|i| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        (cx + rx * a.cos(), cy + ry * a.sin())
    }).collect()
}

fn ring(art: &mut Art, cx: f32, cy: f32, r: f32, w: f32, c: C) {
    let mut pts = ellipse(cx, cy, r, r, 96);
    pts.push(pts[0]);
    art.stroke(&pts, w, c, 1.0);
}

/// A gear: toothed rim, spokes and hub.
#[allow(clippy::too_many_arguments)]
fn gear(art: &mut Art, cx: f32, cy: f32, r: f32, teeth: usize, body: C, rot: f32, hollow: Option<C>) {
    let th = r * 0.16;
    let mut pts = Vec::new();
    for i in 0..teeth {
        let a0 = rot + i as f32 / teeth as f32 * std::f32::consts::TAU;
        let step = std::f32::consts::TAU / teeth as f32;
        for (f, rr) in [(0.0, r - th), (0.18, r), (0.5, r), (0.68, r - th)] {
            let a = a0 + f * step;
            pts.push((cx + rr * a.cos(), cy + rr * a.sin()));
        }
    }
    art.poly_with(&pts, &metal(body, cx, cy, r));
    let mut out = pts.clone();
    out.push(pts[0]);
    art.stroke(&out, (r * 0.025).max(0.4), lerp(body, [0, 0, 0], 0.5), 1.0);
    // A bevel: lit inner edge at the top left.
    let arc: Vec<(f32, f32)> = (0..=24).map(|i| {
        let a = std::f32::consts::PI * (0.95 + 0.6 * i as f32 / 24.0);
        (cx + r * 0.78 * a.cos(), cy + r * 0.78 * a.sin())
    }).collect();
    art.stroke(&arc, (r * 0.04).max(0.4), lerp(body, [255, 255, 255], 0.6), 0.7);
    let dark = lerp(body, [0, 0, 0], 0.35);
    ring(art, cx, cy, r * 0.72, (r * 0.05).max(0.4), dark);
    match hollow {
        Some(face) => {
            art.disc_with(cx, cy, r * 0.66, &move |x: f32, y: f32| (lerp(face, [0xC9, 0xB8, 0x92], ((x - cx).hypot(y - cy) / (r * 0.66)).powi(3) * 0.6), 1.0));
            ring(art, cx, cy, r * 0.66, (r * 0.03).max(0.4), dark);
        }
        None => {
            for k in 0..5 {
                let a = rot + k as f32 / 5.0 * std::f32::consts::TAU;
                art.stroke(&[(cx + r * 0.2 * a.cos(), cy + r * 0.2 * a.sin()), (cx + r * 0.7 * a.cos(), cy + r * 0.7 * a.sin())], (r * 0.1).max(0.5), dark, 1.0);
            }
            art.disc_with(cx, cy, r * 0.22, &metal(dark, cx + r * 0.1, cy + r * 0.1, -r * 0.22));
            art.disc_with(cx, cy, r * 0.09, &metal(body, cx, cy, r * 0.09));
        }
    }
}

/// The number's window: cut out of the ornament (footer text is drawn under body art, in Word and
/// LibreOffice too, so the number must show through), with a fine rim.
fn window(art: &mut Art, cx: f32, cy: f32, rx: f32, ry: f32, rim: C) {
    art.cut_ellipse(cx, cy, rx, ry);
    let mut pts = ellipse(cx, cy, rx, ry, 96);
    pts.push(pts[0]);
    art.stroke(&pts, 0.7, rim, 0.9);
}

/// Draw the art for `layer` on a page-sized transparent picture at `dpi`.
pub fn draw(effect: &str, layer: &Layer, page: &PageBox, dpi: f32) -> Option<image::RgbaImage> {
    if !is_ornament(effect) {
        return None;
    }
    let s = dpi / 72.0;
    let (w, h) = ((page.w * s).round().max(1.0) as u32, (page.h * s).round().max(1.0) as u32);
    let (x0, y0, x1, y1) = bounds(layer)?;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let rr = ((x1 - x0).min(y1 - y0) / 2.0).max(6.0);
    // The serpent rings come from the serpent art.
    if let Some(kind) = effect.strip_prefix("orn:").and_then(|k| match k {
        "ouroboros" => Some("serpent:ouroboros"),
        "basilisk" => Some("serpent:basilisk_ring"),
        _ => None,
    }) {
        let ring = Layer { effect: None, strokes: vec![crate::paint::Stroke { erase: false, r: rr * 0.55, pts: vec![(cx, cy)] }] };
        return crate::serpents::draw(kind, &ring, page, dpi);
    }
    let mut art = Art::blank(w, h, s);
    match effect {
        "art:icicles" => icicles(&mut art, layer, page),
        "frame:clockwork" => clockwork_frame(&mut art, (x0, y0, x1, y1)),
        "frame:vines" => vine_frame(&mut art, (x0, y0, x1, y1)),
        "frame:abstract" => abstract_frame(&mut art, (x0, y0, x1, y1)),
        "orn:gear" => {
            gear(&mut art, cx - rr * 0.72, cy + rr * 0.55, rr * 0.42, 10, COPPER, 0.3, None);
            gear(&mut art, cx, cy, rr * 0.92, 18, BRASS, 0.0, Some(CREAM));
            window(&mut art, cx, cy, rr * 0.4, rr * 0.4, BRASS_DARK);
        }
        "orn:clock" => {
            clock(&mut art, cx, cy, rr);
            window(&mut art, cx, cy, rr * 0.4, rr * 0.4, INK);
        }
        "orn:compass" => {
            compass(&mut art, cx, cy, rr);
            window(&mut art, cx, cy, rr * 0.3, rr * 0.3, [0x1F, 0x3A, 0x5F]);
        }
        "orn:key" => {
            key(&mut art, cx, cy, rr);
            window(&mut art, cx, cy, rr * 0.42, rr * 0.42, BRASS_DARK);
        }
        "orn:owl" => {
            owl(&mut art, cx, cy, rr);
            window(&mut art, cx, cy, rr * 0.38, rr * 0.38, BRASS_DARK);
        }
        "orn:cat" => cat_moon(&mut art, cx, cy, rr),
        "orn:swirl" => swirl(&mut art, cx, cy, rr),
        "orn:banner" => {
            banner(&mut art, cx, cy, rr);
            window(&mut art, cx, cy - rr * 0.1, rr * 0.62, rr * 0.27, [0x7A, 0x5A, 0x32]);
        }
        _ => return None,
    }
    let img = art.into_rgba(w, h);
    Some(if effect == "art:icicles" { img } else { drop_shadow(img, s) })
}

// ---------------------------------------------------------------------------
// Winter

/// Icicles hanging from the top edge of the painted area, under a lumpy snow cap.
fn icicles(art: &mut Art, layer: &Layer, page: &PageBox) {
    let dpi = 36.0;
    let (mw, mh, masks) = crate::paint::layer_masks(std::slice::from_ref(layer), page, dpi);
    let m = &masks[0];
    let k = 72.0 / dpi;
    // Per column: the area's top edge and how deep it goes (points).
    let cols: Vec<Option<(f32, f32)>> = (0..mw)
        .map(|x| {
            let top = (0..mh).find(|&y| m[(y * mw + x) as usize] > 0.5)?;
            let depth = (top..mh).take_while(|&y| m[(y * mw + x) as usize] > 0.5).count();
            Some((top as f32 * k, depth as f32 * k))
        })
        .collect();
    let at = |x: f32| cols.get((x / k) as usize).copied().flatten();
    // Icicles first (the snow cap covers their roots).
    let mut x = 0.0f32;
    let mut i = 0;
    while x < page.w {
        if let Some((top, depth)) = at(x) {
            let len = (depth * (0.4 + 0.6 * hash(i, 1, 900))).clamp(6.0, 110.0);
            let wid = 5.0 + 7.0 * hash(i, 2, 901);
            let bend = (hash(i, 3, 902) - 0.5) * wid * 0.8;
            let y0 = top + 2.0;
            let pts: Vec<(f32, f32)> = (0..=12)
                .map(|j| {
                    let t = j as f32 / 12.0;
                    (x - wid / 2.0 * (1.0 - t).powf(0.8) + bend * t * t, y0 + len * t)
                })
                .chain((0..=12).rev().map(|j| {
                    let t = j as f32 / 12.0;
                    (x + wid / 2.0 * (1.0 - t).powf(0.8) + bend * t * t, y0 + len * t)
                }))
                .collect();
            art.poly(&pts, [0xE6, 0xF5, 0xFC], 1.0);
            art.stroke(&pts, 0.5, [0x8C, 0xB8, 0xD2], 0.9);
            // The shaded right half and a bright edge on the left.
            let shade: Vec<(f32, f32)> = (0..=12).map(|j| {
                let t = j as f32 / 12.0;
                (x + bend * t * t, y0 + len * t)
            }).chain((0..=12).rev().map(|j| {
                let t = j as f32 / 12.0;
                (x + wid / 2.0 * (1.0 - t).powf(0.8) + bend * t * t, y0 + len * t)
            })).collect();
            art.poly(&shade, [0x9C, 0xC8, 0xE2], 0.85);
            art.stroke(&[(x - wid * 0.28, y0 + 1.0), (x - wid * 0.08 + bend * 0.3, y0 + len * 0.6)], 0.5, [0xFF, 0xFF, 0xFF], 0.9);
            if hash(i, 4, 903) > 0.6 {
                art.disc(x + bend, y0 + len + 1.6, 0.9, [0xC6, 0xE6, 0xF5], 0.9, false);
            }
        }
        x += 6.0 + 9.0 * hash(i, 5, 904);
        i += 1;
    }
    // The snow cap along the top edge.
    let mut cap_top = Vec::new();
    let mut cap_bot = Vec::new();
    let mut xx = 0.0f32;
    while xx <= page.w {
        if let Some((top, depth)) = at(xx) {
            let bump = (xx * 0.21).sin() * 1.2 + (xx * 0.07).cos() * 1.6;
            cap_top.push((xx, top - 4.0 + bump * 0.6));
            cap_bot.push((xx, top + (7.0 + bump * 1.5).min(depth)));
        } else if !cap_top.is_empty() {
            let mut pts = std::mem::take(&mut cap_top);
            pts.extend(std::mem::take(&mut cap_bot).into_iter().rev());
            art.poly(&pts, [0xFF, 0xFF, 0xFF], 1.0);
            art.stroke(&pts, 0.8, [0x9F, 0xB8, 0xCC], 1.0);
        }
        xx += 1.0;
    }
    if !cap_top.is_empty() {
        let mut pts = cap_top;
        pts.extend(cap_bot.into_iter().rev());
        art.poly(&pts, [0xFF, 0xFF, 0xFF], 1.0);
        art.stroke(&pts, 0.8, [0x9F, 0xB8, 0xCC], 1.0);
    }
    // A few frost crystals on the cap.
    for j in 0..8 {
        let x = page.w * hash(j, 6, 905);
        if let Some((top, _)) = at(x) {
            crystal(art, x, top - 1.0, 3.0 + 2.0 * hash(j, 7, 906));
        }
    }
}

// ---------------------------------------------------------------------------
// Frames

fn frame_t(b: (f32, f32, f32, f32)) -> f32 {
    ((b.2 - b.0).min(b.3 - b.1) * 0.08).clamp(8.0, 28.0)
}

/// Brass and copper gears along the edges of the area, big ones in the corners, on a rail.
fn clockwork_frame(art: &mut Art, b: (f32, f32, f32, f32)) {
    let t = frame_t(b);
    let (x0, y0, x1, y1) = (b.0 + t, b.1 + t, b.2 - t, b.3 - t);
    let mut rail = vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
    art.stroke(&rail, t * 0.3, BRASS_DARK, 1.0);
    art.stroke(&rail, t * 0.14, BRASS, 1.0);
    rail.clear();
    let mut k = 0;
    for (ax, ay, bx, by) in [(x0, y0, x1, y0), (x1, y0, x1, y1), (x1, y1, x0, y1), (x0, y1, x0, y0)] {
        let len = (bx - ax).hypot(by - ay);
        let n = ((len / (t * 3.4)).floor() as usize).max(1);
        for i in 1..n {
            let f = i as f32 / n as f32;
            let r = t * (0.7 + 0.45 * hash(k, 1, 910));
            let body = if k % 3 == 0 { COPPER } else { BRASS };
            gear(art, ax + (bx - ax) * f, ay + (by - ay) * f, r, 8 + (r / t * 4.0) as usize, body, hash(k, 2, 911), None);
            k += 1;
        }
    }
    for (cx, cy) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        gear(art, cx, cy, t * 1.7, 16, BRASS, hash(k, 3, 912), None);
        k += 1;
    }
}

/// Leafy vines along the edges, blossoms in the corners.
fn vine_frame(art: &mut Art, b: (f32, f32, f32, f32)) {
    let t = frame_t(b);
    let (x0, y0, x1, y1) = (b.0 + t, b.1 + t, b.2 - t, b.3 - t);
    let edges = [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))];
    for (i, ((ax, ay), (bx, by))) in edges.into_iter().enumerate() {
        let (dx, dy) = (bx - ax, by - ay);
        let (nx, ny) = (-dy, dx);
        let l = nx.hypot(ny).max(1e-3);
        let (nx, ny) = (nx / l * t * 0.5, ny / l * t * 0.5);
        vine(art, [(ax, ay), (ax + dx * 0.33 + nx, ay + dy * 0.33 + ny), (ax + dx * 0.66 - nx, ay + dy * 0.66 - ny), (bx, by)], 20 + i as u32);
    }
    for (k, (cx, cy)) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].into_iter().enumerate() {
        flower(art, cx, cy, t * 0.9, k as f32 * 0.8);
    }
}

/// Flowing double lines with circles along the edges and nested arcs in the corners.
fn abstract_frame(art: &mut Art, b: (f32, f32, f32, f32)) {
    let t = frame_t(b);
    let (x0, y0, x1, y1) = (b.0 + t, b.1 + t, b.2 - t, b.3 - t);
    let teal = [0x1F, 0x6F, 0x78];
    let coral = [0xE0, 0x6C, 0x5A];
    let edges = [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))];
    for (e, ((ax, ay), (bx, by))) in edges.into_iter().enumerate() {
        let (dx, dy) = (bx - ax, by - ay);
        let len = dx.hypot(dy).max(1.0);
        let (nx, ny) = (-dy / len, dx / len);
        for (phase, c, wdt) in [(0.0f32, teal, 1.4f32), (1.6, coral, 0.9)] {
            let pts: Vec<(f32, f32)> = (0..=80).map(|i| {
                let f = i as f32 / 80.0;
                let o = (f * len / (t * 2.2) + phase).sin() * t * 0.35;
                (ax + dx * f + nx * o, ay + dy * f + ny * o)
            }).collect();
            art.stroke(&pts, wdt, c, 1.0);
        }
        let n = (len / (t * 2.6)) as i32;
        for i in 1..n {
            let f = i as f32 / n as f32;
            let r = t * (0.12 + 0.12 * hash(i, e as i32, 920));
            art.disc(ax + dx * f, ay + dy * f, r, if i % 2 == 0 { teal } else { coral }, 1.0, false);
        }
    }
    for (k, (cx, cy, a0)) in [(x0, y0, 0.0f32), (x1, y0, 1.0), (x1, y1, 2.0), (x0, y1, 3.0)].into_iter().enumerate() {
        for j in 0..3 {
            let r = t * (0.6 + j as f32 * 0.45);
            let pts: Vec<(f32, f32)> = (0..=24).map(|i| {
                let a = (a0 + i as f32 / 24.0) * std::f32::consts::FRAC_PI_2;
                (cx + r * a.cos(), cy + r * a.sin())
            }).collect();
            art.stroke(&pts, 1.0, if (j + k) % 2 == 0 { teal } else { coral }, 1.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Page-number ornaments (each leaves a light middle for the number)

fn clock(art: &mut Art, cx: f32, cy: f32, r: f32) {
    gear(art, cx - r * 0.72, cy - r * 0.62, r * 0.38, 10, COPPER, 0.2, None);
    gear(art, cx + r * 0.78, cy - r * 0.5, r * 0.3, 9, BRASS, 0.5, None);
    art.disc_with(cx, cy, r * 0.95, &metal(BRASS_DARK, cx, cy, r));
    art.disc_with(cx, cy, r * 0.88, &metal(BRASS, cx, cy, r * 0.9));
    art.disc_with(cx, cy, r * 0.8, &metal(BRASS, cx, cy, -r * 0.8));
    art.disc_with(cx, cy, r * 0.78, &move |x: f32, y: f32| (lerp(CREAM, [0xC9, 0xB8, 0x92], ((x - cx).hypot(y - cy) / (r * 0.78)).powi(3) * 0.7), 1.0));
    ring(art, cx, cy, r * 0.74, 0.5, INK);
    for i in 0..60 {
        let a = i as f32 / 60.0 * std::f32::consts::TAU;
        let (r0, wdt) = if i % 15 == 0 { (r * 0.56, 1.6) } else if i % 5 == 0 { (r * 0.62, 1.0) } else { (r * 0.69, 0.4) };
        art.stroke(&[(cx + r0 * a.cos(), cy + r0 * a.sin()), (cx + r * 0.73 * a.cos(), cy + r * 0.73 * a.sin())], wdt, INK, 1.0);
    }
    // The glass: a soft highlight at the top left.
    let glare: Vec<(f32, f32)> = (0..=24).map(|i| {
        let a = std::f32::consts::PI * (1.05 + 0.45 * i as f32 / 24.0);
        (cx + r * 0.66 * a.cos(), cy + r * 0.66 * a.sin())
    }).collect();
    art.stroke(&glare, r * 0.07, [0xFF, 0xFF, 0xFF], 0.45);
}

fn compass(art: &mut Art, cx: f32, cy: f32, r: f32) {
    let navy = [0x1F, 0x3A, 0x5F];
    let gold = [0xC9, 0xA2, 0x47];
    // An aged parchment card behind, ringed in brass.
    art.disc_with(cx, cy, r * 0.95, &metal(BRASS, cx, cy, r));
    art.disc_with(cx, cy, r * 0.88, &move |x: f32, y: f32| {
        let n = crate::pagestyle::fbm(x * 3.0, y * 3.0, 12.0, 3, 77) - 0.5;
        let edge = ((x - cx).hypot(y - cy) / (r * 0.88)).powi(4) * 0.5;
        (lerp(lerp([0xEF, 0xE2, 0xC4], [0xD9, 0xC2, 0x96], n * 1.5 + 0.3), [0xA8, 0x86, 0x52], edge), 1.0)
    });
    ring(art, cx, cy, r * 0.82, 1.2, navy);
    ring(art, cx, cy, r * 0.76, 0.5, navy);
    for (i, len) in [(0, 1.0f32), (1, 0.62), (2, 1.0), (3, 0.62), (4, 1.0), (5, 0.62), (6, 1.0), (7, 0.62)] {
        let a = i as f32 / 8.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let tip = (cx + r * len * a.cos(), cy + r * len * a.sin());
        let side = r * 0.16;
        let (sx, sy) = ((a + std::f32::consts::FRAC_PI_2).cos() * side, (a + std::f32::consts::FRAC_PI_2).sin() * side);
        let base = (cx + r * 0.3 * a.cos(), cy + r * 0.3 * a.sin());
        let (c1, c2) = if len > 0.9 { (navy, gold) } else { (gold, navy) };
        art.poly(&[(cx, cy), tip, (base.0 + sx, base.1 + sy)], c1, 1.0);
        art.poly(&[(cx, cy), tip, (base.0 - sx, base.1 - sy)], c2, 1.0);
    }
    art.disc(cx, cy, r * 0.3, CREAM, 1.0, false);
    ring(art, cx, cy, r * 0.3, 0.8, navy);
}

fn key(art: &mut Art, cx: f32, cy: f32, r: f32) {
    let rb = r * 0.6;
    // The shaft and bit to the right of the bow.
    let (sx0, sx1) = (cx + rb * 0.9, cx + rb * 3.2);
    art.poly_with(&[(sx0, cy - rb * 0.11), (sx1, cy - rb * 0.11), (sx1, cy + rb * 0.11), (sx0, cy + rb * 0.11)], &move |_x: f32, y: f32| metal(BRASS, 0.0, cy, rb * 0.11)(0.0, y));
    art.poly_with(&[(sx1 - rb * 0.55, cy), (sx1, cy), (sx1, cy + rb * 0.62), (sx1 - rb * 0.18, cy + rb * 0.62), (sx1 - rb * 0.18, cy + rb * 0.35), (sx1 - rb * 0.36, cy + rb * 0.35), (sx1 - rb * 0.36, cy + rb * 0.55), (sx1 - rb * 0.55, cy + rb * 0.55)], &metal(BRASS, sx1 - rb * 0.28, cy + rb * 0.3, rb * 0.4));
    art.stroke(&[(sx0, cy - rb * 0.11), (sx1, cy - rb * 0.11), (sx1, cy + rb * 0.62)], 0.6, BRASS_DARK, 1.0);
    // An ornate bow: a ring with little lobes.
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU;
        let (lx, ly) = (cx + rb * 1.02 * a.cos(), cy + rb * 1.02 * a.sin());
        art.disc_with(lx, ly, rb * 0.17, &metal(BRASS, lx, ly, rb * 0.17));
    }
    art.disc_with(cx, cy, rb, &metal(BRASS, cx, cy, rb));
    ring(art, cx, cy, rb, 0.7, BRASS_DARK);
    art.disc(cx, cy, rb * 0.7, CREAM, 1.0, false);
    ring(art, cx, cy, rb * 0.7, 0.7, BRASS_DARK);
}

/// Is `p` inside the polygon (even-odd)?
fn inside(poly: &[(f32, f32)], p: (f32, f32)) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}

/// Short strokes scattered inside `shape` along `dir(p)` (fur, feathers): `n` of them, `len` long.
#[allow(clippy::too_many_arguments)]
fn texture(art: &mut Art, shape: &[(f32, f32)], n: usize, len: f32, wdt: f32, seed: u32, dir: &dyn Fn((f32, f32)) -> (f32, f32), col: &dyn Fn((f32, f32), f32) -> Option<(C, f32)>) {
    let (minx, maxx) = shape.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
    let (miny, maxy) = shape.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
    let mut k = 0;
    let mut tries = 0;
    while k < n && tries < n * 8 {
        tries += 1;
        let p = (minx + (maxx - minx) * hash(tries as i32, 1, seed), miny + (maxy - miny) * hash(tries as i32, 2, seed));
        if !inside(shape, p) {
            continue;
        }
        let Some((c, a)) = col(p, hash(tries as i32, 3, seed)) else { continue };
        let d = dir(p);
        let l = len * (0.6 + 0.8 * hash(tries as i32, 4, seed));
        art.stroke(&[p, (p.0 + d.0 * l, p.1 + d.1 * l)], wdt, c, a);
        k += 1;
    }
}

/// A tawny owl perched on a small brass plaque that frames the number.
fn owl(art: &mut Art, cx: f32, cy: f32, r: f32) {
    // The plaque (its middle is cut out for the number afterwards).
    art.disc(cx, cy, r * 0.5, BRASS_DARK, 1.0, false);
    art.disc(cx, cy, r * 0.46, BRASS, 1.0, false);
    ring(art, cx, cy, r * 0.42, 0.5, BRASS_DARK);
    let s = r * 0.62;
    let (ox, oy) = (cx, cy - r * 0.42 - s * 1.0); // the owl's middle
    let base: C = [0x8A, 0x5E, 0x36];
    let dark: C = [0x4E, 0x34, 0x20];
    let light: C = [0xD8, 0xB9, 0x8C];
    // Feathered ear tufts.
    for sgn in [-1.0f32, 1.0] {
        let tuft = leaf((ox + sgn * s * 0.42, oy - s * 0.78), (ox + sgn * s * 0.72, oy - s * 1.32), s * 0.24);
        art.poly(&tuft, dark, 1.0);
        texture(art, &tuft, 10, s * 0.18, 0.35, 70 + sgn as u32, &|_| (sgn * 0.45, -0.9), &|_, h| Some((lerp(dark, light, h * 0.5), 0.8)));
    }
    // Body: a rounded pear, lighter down the breast.
    let body: Vec<(f32, f32)> = (0..96).map(|i| {
        let a = i as f32 / 96.0 * std::f32::consts::TAU;
        let (sa, ca) = (a.sin(), a.cos());
        let widen = if sa > 0.0 { 1.0 + 0.12 * sa } else { 1.0 - 0.1 * (-sa) };
        (ox + s * 0.78 * ca * widen, oy + s * 1.05 * sa)
    }).collect();
    // Round: darker toward the edges, lit from the top left.
    art.poly_with(&body, &move |x: f32, y: f32| {
        let (dx, dy) = ((x - ox) / (s * 0.8), (y - oy) / (s * 1.05));
        let d = (dx * dx + dy * dy).sqrt().min(1.0);
        let lit = ((-dx - dy) * 0.25).clamp(-0.2, 0.2);
        (lerp(lerp(base, dark, d.powi(2) * 0.7), light, lit.max(0.0)), 1.0)
    });
    art.poly_with(&ellipse(ox, oy + s * 0.3, s * 0.48, s * 0.68, 64), &move |x: f32, _y: f32| {
        let d = ((x - ox) / (s * 0.48)).abs();
        (lerp(lerp(base, light, 0.55), base, d.powi(2) * 0.8), 0.95)
    });
    // Feathers all over: small scalloped strokes, pale tips.
    texture(art, &body, 260, s * 0.07, 0.35, 72, &|q| ((q.0 - ox) / s * 0.4, 1.0), &|_, h| Some(if h > 0.5 { (dark, 0.45) } else { (light, 0.35) }));
    // Breast: dark streaks with pale fringes.
    texture(art, &ellipse(ox, oy + s * 0.32, s * 0.46, s * 0.64, 48), 160, s * 0.1, 0.4, 71, &|_| (0.0, 1.0), &|_, h| Some(if h > 0.45 { (dark, 0.75) } else { (light, 0.7) }));
    // Wings at the sides: barred, with pale spots.
    for sgn in [-1.0f32, 1.0] {
        let wing = leaf((ox + sgn * s * 0.55, oy - s * 0.35), (ox + sgn * s * 0.5, oy + s * 1.08), s * 0.5);
        art.poly(&wing, lerp(base, dark, 0.45), 1.0);
        for j in 0..6 {
            let y = oy - s * 0.15 + j as f32 * s * 0.2;
            art.stroke(&[(ox + sgn * s * 0.38, y), (ox + sgn * s * 0.68, y + s * 0.08)], 0.7, dark, 0.8);
            art.disc(ox + sgn * s * (0.5 + 0.08 * (j % 2) as f32), y - s * 0.04, s * 0.028, light, 0.9, false);
        }
    }
    // The facial disc: two pale round halves with radiating feathers and a dark rim.
    let face = (ox, oy - s * 0.52);
    for sgn in [-1.0f32, 1.0] {
        let c = (face.0 + sgn * s * 0.24, face.1);
        art.disc(c.0, c.1, s * 0.3, [0xC9, 0xA4, 0x7A], 1.0, false);
        for k in 0..28 {
            let a = k as f32 / 28.0 * std::f32::consts::TAU;
            art.stroke(&[(c.0 + s * 0.13 * a.cos(), c.1 + s * 0.13 * a.sin()), (c.0 + s * 0.29 * a.cos(), c.1 + s * 0.29 * a.sin())], 0.3, [0x9E, 0x7A, 0x52], 0.7);
        }
        let rim: Vec<(f32, f32)> = (0..=40).map(|i| {
            let a = std::f32::consts::PI * (0.5 + sgn * (i as f32 / 40.0) * 1.15);
            (c.0 + s * 0.31 * a.cos(), c.1 + s * 0.31 * a.sin())
        }).collect();
        art.stroke(&rim, 0.9, dark, 0.9);
    }
    // Deep dark eyes with a catch-light, under a soft brow.
    for sgn in [-1.0f32, 1.0] {
        let (ex, ey) = (face.0 + sgn * s * 0.22, face.1 + s * 0.02);
        art.disc(ex, ey, s * 0.14, [0x2A, 0x1A, 0x10], 1.0, false);
        // An amber iris, deeper at the rim, and a big pupil with a catch-light.
        art.disc_with(ex, ey, s * 0.12, &move |x: f32, y: f32| {
            let d = ((x - ex).hypot(y - ey) / (s * 0.12)).min(1.0);
            (lerp([0xF2, 0xA0, 0x1E], [0x9A, 0x4A, 0x08], d.powi(2)), 1.0)
        });
        for k in 0..18 {
            let a = k as f32 / 18.0 * std::f32::consts::TAU;
            art.stroke(&[(ex + s * 0.07 * a.cos(), ey + s * 0.07 * a.sin()), (ex + s * 0.115 * a.cos(), ey + s * 0.115 * a.sin())], 0.2, [0xB8, 0x6A, 0x10], 0.6);
        }
        art.disc(ex, ey, s * 0.065, [0x08, 0x05, 0x03], 1.0, false);
        art.disc(ex - s * 0.04, ey - s * 0.045, s * 0.026, [0xFF, 0xFF, 0xFF], 0.95, false);
        art.stroke(&[(ex - s * 0.15, ey - s * 0.12), (ex + s * 0.13 * sgn, ey - s * 0.16)], 0.8, dark, 0.7);
    }
    // A hooked beak half hidden in feathers.
    art.poly(&[(face.0 - s * 0.06, face.1 + s * 0.1), (face.0 + s * 0.06, face.1 + s * 0.1), (face.0 + s * 0.02, face.1 + s * 0.28), (face.0, face.1 + s * 0.31), (face.0 - s * 0.02, face.1 + s * 0.27)], [0x8C, 0x86, 0x6E], 1.0);
    art.stroke(&[(face.0, face.1 + s * 0.11), (face.0, face.1 + s * 0.27)], 0.4, [0x4A, 0x46, 0x38], 0.9);
    // Talons gripping the plaque.
    for sgn in [-1.0f32, 1.0] {
        let fx = ox + sgn * s * 0.26;
        let fy = cy - r * 0.47;
        art.poly(&ellipse(fx, fy - s * 0.06, s * 0.13, s * 0.09, 24), lerp(base, light, 0.5), 1.0);
        for t in [-1.0f32, 0.0, 1.0] {
            let x = fx + t * s * 0.08;
            art.stroke(&[(x, fy - s * 0.02), (x + t * s * 0.02, fy + s * 0.07)], 0.9, [0x2A, 0x22, 0x1A], 1.0);
        }
    }
}

fn cat_moon(art: &mut Art, cx: f32, cy: f32, r: f32) {
    // A crescent moon curling round the number's left side.
    let moon = [0xF2, 0xD8, 0x6A];
    art.disc(cx - r * 0.12, cy, r * 0.66, moon, 1.0, false);
    art.disc(cx - r * 0.5, cy - r * 0.2, r * 0.07, [0xE4, 0xC4, 0x52], 1.0, false);
    art.disc(cx - r * 0.42, cy + r * 0.3, r * 0.05, [0xE4, 0xC4, 0x52], 1.0, false);
    art.cut_ellipse(cx + r * 0.1, cy - r * 0.04, r * 0.56, r * 0.6);
    for (k, (sx, sy)) in [(0.55f32, -0.6f32), (0.85, -0.25), (0.3, -0.85)].into_iter().enumerate() {
        crystal_star(art, cx + sx * r, cy + sy * r, r * (0.07 + 0.02 * k as f32));
    }
    // A black cat sitting to the right, turned toward the moon.
    let s = r * 0.42;
    let (kx, ky) = (cx + r * 0.95, cy + r * 0.62); // between its paws, on the ground line
    let p = |x: f32, y: f32| (kx + x * s, ky + y * s);
    let fur: C = [0x1B, 0x1A, 0x1F];
    let sheen: C = [0x9A, 0xA6, 0xC2];
    // The tail, curled round the front paws (under the body).
    let tail = bezier([p(0.62, -0.08), p(0.55, 0.2), p(-0.2, 0.22), p(-0.72, 0.02)], 40);
    art.taper(&tail, s * 0.2, s * 0.12, fur);
    // Body: back, haunch, chest.
    let mut body = bezier([p(0.05, -1.42), p(0.55, -1.25), p(0.85, -0.55), p(0.62, 0.0)], 24);
    body.extend(bezier([p(0.62, 0.0), p(0.3, 0.04), p(-0.25, 0.04), p(-0.48, 0.0)], 16));
    body.extend(bezier([p(-0.48, 0.0), p(-0.55, -0.45), p(-0.62, -0.95), p(-0.42, -1.4)], 20));
    // Volume: the moonlit side (left) a little lighter, the far side deep black.
    let (bx0, bx1) = (kx - s * 0.6, kx + s * 0.85);
    art.poly_with(&body, &move |x: f32, y: f32| {
        let t = ((x - bx0) / (bx1 - bx0)).clamp(0.0, 1.0);
        let up = ((ky - y) / (s * 1.4)).clamp(0.0, 1.0);
        (lerp(lerp([0x2C, 0x2C, 0x36], [0x0C, 0x0B, 0x0F], t), [0x0C, 0x0B, 0x0F], (1.0 - up) * 0.3), 1.0)
    });
    // Head with cheeks and ears.
    let head: Vec<(f32, f32)> = (0..64).map(|i| {
        let a = i as f32 / 64.0 * std::f32::consts::TAU;
        let cheek = 1.0 + 0.12 * (2.0 * a).cos().max(0.0) * a.sin().max(0.0);
        let (x, y) = p(-0.2, -1.62);
        (x + s * 0.44 * a.cos() * cheek, y + s * 0.38 * a.sin())
    }).collect();
    let hc = p(-0.2, -1.62);
    art.poly_with(&head, &move |x: f32, y: f32| {
        let d = ((x - hc.0) / (s * 0.44)).clamp(-1.0, 1.0);
        let up = ((hc.1 - y) / (s * 0.38)).clamp(-1.0, 1.0);
        (lerp([0x30, 0x30, 0x3A], [0x0C, 0x0B, 0x0F], ((d + 1.0) / 2.0 * 0.8 + (1.0 - up) * 0.1).clamp(0.0, 1.0)), 1.0)
    });
    for (b0, tip, b1) in [((-0.58, -1.78), (-0.6, -2.28), (-0.3, -1.95)), ((-0.12, -1.98), (0.12, -2.34), (0.18, -1.76))] {
        art.poly(&[p(b0.0, b0.1), p(tip.0, tip.1), p(b1.0, b1.1)], fur, 1.0);
        let inner = [p(b0.0 * 0.85 + tip.0 * 0.15 + 0.04, b0.1 * 0.8 + tip.1 * 0.2), p(tip.0 * 0.85 + b0.0 * 0.15 + 0.02, tip.1 * 0.88 + b0.1 * 0.12), p(b1.0 * 0.85 + tip.0 * 0.15 - 0.02, b1.1 * 0.8 + tip.1 * 0.2)];
        art.poly(&inner, [0x6E, 0x48, 0x52], 0.9);
    }
    // Fur: fine strokes along the body, lighter where the moonlight catches the edge.
    let mut whole = body.clone();
    whole.extend(head.iter().copied());
    texture(art, &body, 380, s * 0.13, 0.22, 80, &|q| (0.15 * ((q.0 - kx) / s), 1.0), &|q, h| {
        let rim = ((kx - s * 0.35) - q.0).max(0.0) / s;
        Some((lerp(fur, sheen, (0.08 + rim * 0.7).min(0.6) * h), 0.7))
    });
    texture(art, &head, 140, s * 0.07, 0.18, 81, &|q| ((q.0 - p(-0.2, -1.62).0) / s * 0.8, -0.6), &|_, h| Some((lerp(fur, sheen, 0.12 * h), 0.7)));
    // The moonlit rim along the cat's front.
    let rim: Vec<(f32, f32)> = bezier([p(-0.48, 0.0), p(-0.55, -0.45), p(-0.62, -0.95), p(-0.42, -1.4)], 20);
    art.stroke(&rim, s * 0.05, sheen, 0.55);
    let face_rim: Vec<(f32, f32)> = (0..=20).map(|i| {
        let a = std::f32::consts::PI * (0.7 + 0.6 * i as f32 / 20.0);
        let (x, y) = p(-0.2, -1.62);
        (x + s * 0.44 * a.cos(), y + s * 0.38 * a.sin())
    }).collect();
    art.stroke(&face_rim, s * 0.04, sheen, 0.5);
    // Front legs.
    for x in [-0.36f32, -0.12] {
        art.stroke(&[p(x, -0.55), p(x - 0.02, -0.02)], s * 0.05, [0x2C, 0x2B, 0x32], 0.9);
    }
    // Eyes: glowing green almonds with slit pupils; nose; whiskers.
    for (ex, ey) in [(-0.42f32, -1.66f32), (-0.12, -1.68)] {
        let c = p(ex, ey);
        let eye = move |x: f32| (1.0 - (2.0 * x / (s * 0.2) - 1.0).powi(2)).max(0.0).sqrt() * s * 0.055;
        let pts: Vec<(f32, f32)> = (0..=16).map(|i| {
            let x = i as f32 / 16.0 * s * 0.2;
            (c.0 - s * 0.1 + x, c.1 - eye(x))
        }).chain((0..=16).rev().map(|i| {
            let x = i as f32 / 16.0 * s * 0.2;
            (c.0 - s * 0.1 + x, c.1 + eye(x))
        })).collect();
        art.poly(&pts, [0xB8, 0xE0, 0x3A], 1.0);
        art.stroke(&[(c.0, c.1 - s * 0.05), (c.0, c.1 + s * 0.05)], s * 0.025, [0x05, 0x05, 0x05], 1.0);
        art.disc(c.0 - s * 0.03, c.1 - s * 0.02, s * 0.012, [0xFF, 0xFF, 0xFF], 0.9, false);
    }
    let nose = p(-0.3, -1.52);
    art.poly(&[(nose.0 - s * 0.04, nose.1 - s * 0.02), (nose.0 + s * 0.04, nose.1 - s * 0.02), (nose.0, nose.1 + s * 0.03)], [0x5A, 0x3A, 0x40], 1.0);
    for (dy, ang) in [(-0.02f32, -0.12f32), (0.02, 0.0), (0.06, 0.12)] {
        let st = (nose.0 - s * 0.05, nose.1 + s * dy);
        art.stroke(&[st, (st.0 - s * 0.55, st.1 + s * (ang - 0.02))], 0.25, [0xD8, 0xDC, 0xE6], 0.8);
        let st2 = (nose.0 + s * 0.03, nose.1 + s * dy);
        art.stroke(&[st2, (st2.0 + s * 0.38, st2.1 + s * (ang - 0.04))], 0.25, [0xD8, 0xDC, 0xE6], 0.6);
    }
}

/// A little four-pointed star.
fn crystal_star(art: &mut Art, x: f32, y: f32, r: f32) {
    let c = [0xF2, 0xD8, 0x6A];
    art.poly(&[(x, y - r), (x + r * 0.25, y - r * 0.25), (x + r, y), (x + r * 0.25, y + r * 0.25), (x, y + r), (x - r * 0.25, y + r * 0.25), (x - r, y), (x - r * 0.25, y - r * 0.25)], c, 1.0);
}

fn swirl(art: &mut Art, cx: f32, cy: f32, r: f32) {
    let teal = [0x1F, 0x5F, 0x66];
    for sgn in [-1.0f32, 1.0] {
        // A spiral curling in, beside the number.
        let pts: Vec<(f32, f32)> = (0..=90).map(|i| {
            let t = i as f32 / 90.0;
            let a = t * 2.4 * std::f32::consts::PI;
            let rad = r * 0.38 * (1.0 - t * 0.75);
            let (ox, oy) = (cx + sgn * r * 0.72, cy);
            (ox - sgn * rad * a.cos(), oy - rad * a.sin())
        }).collect();
        art.taper(&pts, 2.4, 0.6, teal);
        let tail: Vec<(f32, f32)> = (0..=30).map(|i| {
            let t = i as f32 / 30.0;
            (cx + sgn * r * (0.34 + 0.36 * t), cy + r * 0.38 * (std::f32::consts::PI * t).sin())
        }).collect();
        art.taper(&tail, 0.7, 1.8, teal);
        art.disc(cx + sgn * r * 0.3, cy - r * 0.05, 1.6, teal, 1.0, false);
        art.disc(cx + sgn * r * 1.15, cy + r * 0.05, 1.2, teal, 1.0, false);
    }
}

fn banner(art: &mut Art, cx: f32, cy: f32, r: f32) {
    let band = [0xF1, 0xE3, 0xC0];
    let fold = [0xD3, 0xBC, 0x8A];
    let edge = [0x7A, 0x5A, 0x32];
    let (hw, hh) = (r * 1.25, r * 0.36);
    // The tails behind, with a V notch.
    for sgn in [-1.0f32, 1.0] {
        let x_in = cx + sgn * (hw - r * 0.2);
        let x_out = cx + sgn * (hw + r * 0.55);
        let pts = [(x_in, cy - hh * 0.6), (x_out, cy - hh * 0.6), (x_out - sgn * r * 0.22, cy + hh * 0.2), (x_out, cy + hh), (x_in, cy + hh)];
        art.poly_with(&pts, &move |_x: f32, y: f32| (lerp(fold, [0x6A, 0x50, 0x2A], ((y - (cy - hh)) / (2.0 * hh)).clamp(0.0, 1.0) * 0.5), 1.0));
        let mut o = pts.to_vec();
        o.push(pts[0]);
        art.stroke(&o, 0.7, edge, 1.0);
    }
    // The band, gently curved.
    let top: Vec<(f32, f32)> = (0..=40).map(|i| {
        let t = i as f32 / 40.0;
        (cx - hw + 2.0 * hw * t, cy - hh - (std::f32::consts::PI * t).sin() * r * 0.12)
    }).collect();
    let bottom: Vec<(f32, f32)> = (0..=40).rev().map(|i| {
        let t = i as f32 / 40.0;
        (cx - hw + 2.0 * hw * t, cy + hh - (std::f32::consts::PI * t).sin() * r * 0.12)
    }).collect();
    let mut shape = top.clone();
    shape.extend(bottom);
    art.poly_with(&shape, &move |x: f32, y: f32| {
        let t = ((y - (cy - hh)) / (2.0 * hh)).clamp(0.0, 1.0);
        let weave = if ((x * 2.2) as i32 + (y * 2.2) as i32) % 2 == 0 { 0.03 } else { 0.0 };
        let fold = (((x - cx) / hw * 3.0).sin() * 0.5 + 0.5) * 0.12;
        (lerp(lerp(lerp(band, [0xFF, 0xFB, 0xEE], 0.35), lerp(band, [0x9A, 0x80, 0x50], 0.35), t), [0x70, 0x58, 0x30], weave + fold), 1.0)
    });
    let mut o = shape.clone();
    o.push(shape[0]);
    art.stroke(&o, 0.9, edge, 1.0);
    let inner: Vec<(f32, f32)> = top.iter().map(|(x, y)| (*x, y + hh * 0.22)).collect();
    art.stroke(&inner[2..inner.len() - 2], 0.4, edge, 0.7);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Stroke;

    const LETTER: PageBox = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };

    #[test]
    fn every_ornament_draws() {
        let area = Layer { effect: None, strokes: vec![Stroke { erase: false, r: 40.0, pts: vec![(150.0, 150.0), (400.0, 160.0), (420.0, 380.0)] }] };
        let dab = Layer { effect: None, strokes: vec![Stroke { erase: false, r: 30.0, pts: vec![(306.0, 740.0)] }] };
        for (id, _, _) in KINDS {
            let l = if id.starts_with("orn:") { &dab } else { &area };
            let img = draw(id, l, &LETTER, 60.0).expect(id);
            let ink = img.pixels().filter(|p| p[3] > 128).count();
            assert!(ink > 100, "{id}: {ink}");
        }
        assert!(draw("winter", &area, &LETTER, 60.0).is_none());
    }
}
