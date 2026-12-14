//! Serpent art for the Styling Brush: a snake that follows the painted stroke (its head where
//! the stroke ended), coils up on a short dab, or (Ouroboros) rings its area biting its tail.
//!
//! All original, procedural art: the body is a tube along a smoothed spine, each pixel mapped to
//! (u = distance along the body, v = −1…1 across it), coloured by the species' pattern and lit
//! like a cylinder; then a head (with eyes, and per species a rattle, a tongue or a crown) and a
//! soft shadow.

use crate::paint::Layer;
use crate::pagestyle::PageBox;

/// The serpents: (effect id, name).
pub const KINDS: &[(&str, &str)] = &[
    ("serpent:rattlesnake", "Rattlesnake"),
    ("serpent:python", "Reticulated Python"),
    ("serpent:tree_python", "Green Tree Python"),
    ("serpent:coral", "Coral Snake"),
    ("serpent:basilisk", "Basilisk"),
    ("serpent:ouroboros", "Ouroboros"),
];

pub fn is_serpent(effect: &str) -> bool {
    effect.starts_with("serpent:")
}

type Rgb = [f32; 3];

fn rgb(hex: u32) -> Rgb {
    [((hex >> 16) & 0xFF) as f32, ((hex >> 8) & 0xFF) as f32, (hex & 0xFF) as f32]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// An RGBA canvas in pixels with "over" painting.
struct Canvas {
    w: u32,
    h: u32,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Canvas {
        Canvas { w, h, px: vec![[0.0; 4]; (w * h) as usize] }
    }
    fn over(&mut self, x: i64, y: i64, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 || a <= 0.0 {
            return;
        }
        let p = &mut self.px[(y as u32 * self.w + x as u32) as usize];
        let a = a.min(1.0);
        let oa = a + p[3] * (1.0 - a);
        for i in 0..3 {
            p[i] = (c[i] * a + p[i] * p[3] * (1.0 - a)) / oa.max(1e-6);
        }
        p[3] = oa;
    }
}

/// The species' look.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Rattlesnake,
    Python,
    TreePython,
    Coral,
    Basilisk,
    Ouroboros,
}

fn kind(effect: &str) -> Option<Kind> {
    Some(match effect.strip_prefix("serpent:")? {
        "rattlesnake" => Kind::Rattlesnake,
        "python" => Kind::Python,
        "tree_python" => Kind::TreePython,
        "coral" => Kind::Coral,
        "basilisk" | "basilisk_ring" => Kind::Basilisk,
        "ouroboros" => Kind::Ouroboros,
        _ => return None,
    })
}

/// Body colour at (u along the body, v across it, t = 0 tail … 1 head), w = half-width (px).
fn body_color(k: Kind, u: f32, v: f32, t: f32, w: f32) -> Rgb {
    let av = v.abs();
    match k {
        Kind::Rattlesnake => {
            let base = mix(rgb(0xC9B48A), rgb(0xA8916A), av);
            // Black and white bands before the rattle.
            if t < 0.12 {
                let band = ((u / (w * 0.9)).floor() as i32).rem_euclid(2) == 0;
                return if band { rgb(0x1E1A17) } else { rgb(0xE8E2D4) };
            }
            let p = w * 2.2;
            let du = ((u.rem_euclid(p)) - p / 2.0).abs() / (p / 2.0);
            let d = du * 0.85 + av * 0.95;
            if d < 0.66 {
                mix(rgb(0x5A422C), rgb(0x86684A), d / 0.66)
            } else if d < 0.8 {
                rgb(0x2E2218)
            } else if d < 0.93 {
                rgb(0xEDE3C8)
            } else {
                base
            }
        }
        Kind::Python => {
            let base = mix(rgb(0xD8B25E), rgb(0xB88E3E), av);
            // A net of black lines (two diagonal families), pale spots on the flanks.
            let x = u / (w * 1.35);
            let y = v * 1.25;
            let l1 = ((x + y).rem_euclid(1.0) - 0.5).abs();
            let l2 = ((x - y).rem_euclid(1.0) - 0.5).abs();
            let line = l1.max(l2);
            if line > 0.40 {
                rgb(0x1A1510)
            } else if av > 0.55 && line < 0.16 {
                mix(rgb(0xF2EEE0), base, (line / 0.16).powi(2))
            } else if line > 0.34 {
                rgb(0x5E4A2A)
            } else {
                base
            }
        }
        Kind::TreePython => {
            let base = mix(rgb(0x3BAA4C), rgb(0x2B8A3A), av);
            let cell = ((u / (w * 0.9)).floor() as i32, (v * 2.0).floor() as i32);
            if av < 0.35 && hash(cell.0, 7) > 0.55 {
                let cu = (u / (w * 0.9)).fract() - 0.5;
                if cu.abs() < 0.22 && av < 0.18 {
                    return rgb(0xF4F8EC);
                }
            }
            if av > 0.82 {
                return mix(base, rgb(0xD9D84A), (av - 0.82) / 0.18);
            }
            let _ = cell;
            base
        }
        Kind::Coral => {
            let p = w * 5.0;
            let s = u.rem_euclid(p) / p;
            match s {
                s if s < 0.36 => rgb(0xC8312B),
                s if s < 0.46 => rgb(0xF0C23A),
                s if s < 0.82 => rgb(0x191716),
                s if s < 0.92 => rgb(0xF0C23A),
                _ => rgb(0xC8312B),
            }
        }
        Kind::Basilisk | Kind::Ouroboros => {
            // Overlapping scales on a staggered grid: dark centre, dull bronze rim.
            let (deep, mid, rim, sheen) = if k == Kind::Basilisk {
                (rgb(0x05140C), rgb(0x123D27), rgb(0x7A5E24), rgb(0x1C5E52))
            } else {
                (rgb(0x140A04), rgb(0x4A2A0E), rgb(0xA47A2A), rgb(0x6A3A14))
            };
            // A row of bone-tipped spines down the back, pointing to the head.
            let sp = w * 0.9;
            let ph = u.rem_euclid(sp) / sp;
            let spine = av * 3.2 + (1.0 - ph) * 0.9;
            if spine < 0.9 {
                return mix(rgb(0x14120E), rgb(0xD9CFA8), (ph - 0.55).max(0.0) / 0.45);
            }
            let su = u / (w * 0.55);
            let row = (v * 3.6).floor();
            let su = su + if (row as i32).rem_euclid(2) == 1 { 0.5 } else { 0.0 };
            let fu = su.fract() - 0.5;
            let fv = (v * 3.6).fract() - 0.5;
            let r = (fu * fu + fv * fv).sqrt() * 2.0;
            // A cold sheen moving along the body.
            let shimmer = (u / (w * 6.0)).sin() * 0.5 + 0.5;
            let body = mix(mid, sheen, shimmer * (1.0 - av) * 0.5);
            if r > 0.9 {
                mix(body, rim, 0.8)
            } else {
                mix(deep, body, smoothstep(0.1, 0.8, r))
            }
        }
    }
}

/// The monsters' armour: chevron plates with glowing veins in the seams and a rune now and then.
/// Returns the colour and how much of the glow shows (0…1).
fn monster_color(k: Kind, u: f32, v: f32, w: f32) -> (Rgb, f32) {
    let av = v.abs();
    let (deep, mid, sheen) = if k == Kind::Basilisk { (rgb(0x04110B), rgb(0x173F2B), rgb(0x2A6E62)) } else { (rgb(0x120803), rgb(0x46250C), rgb(0x7A4416)) };
    let p = w * 0.8;
    let q = u + av * w * 0.55;
    let idx = (q / p).floor() as i32;
    let f = (q / p).fract();
    let shimmer = (u / (w * 5.0)).sin() * 0.5 + 0.5;
    let mut c = mix(deep, mix(mid, sheen, shimmer * 0.45), smoothstep(0.0, 0.55, f) * (0.8 + 0.2 * hash(idx, 3)));
    // Pitted texture on the plates.
    if hash((u / (w * 0.12)) as i32, (v * 9.0) as i32) > 0.86 {
        c = mix(c, deep, 0.5);
    }
    // The seam between plates glows, brightest along the back.
    let seam = smoothstep(0.86, 0.95, f) * (1.0 - smoothstep(0.95, 1.0, f));
    let mut g = seam * (0.95 - av * 0.5);
    // A rune on every fourth plate: a small glowing ring with a stroke through it.
    if idx.rem_euclid(4) == 0 {
        let (ru, rv) = ((f - 0.45) * p / w, v * 0.9);
        let r = ru.hypot(rv);
        if (r - 0.22).abs() < 0.035 || (ru.abs() < 0.03 && rv.abs() < 0.3) {
            g = g.max(0.9);
        }
    }
    (c, g.clamp(0.0, 1.0))
}

/// Lighting across a round body: darker flanks, a highlight along the back.
fn lit(c: Rgb, v: f32) -> Rgb {
    let shade = 0.55 + 0.45 * (1.0 - v * v).max(0.0).sqrt();
    let spec = (-((v + 0.38) / 0.16).powi(2)).exp() * 0.28;
    [c[0] * shade + (255.0 - c[0] * shade) * spec, c[1] * shade + (255.0 - c[1] * shade) * spec, c[2] * shade + (255.0 - c[2] * shade) * spec]
}

/// Chaikin smoothing, then points every `step` pixels.
fn smooth_resample(pts: &[(f32, f32)], step: f32) -> Vec<(f32, f32)> {
    let mut p: Vec<(f32, f32)> = pts.to_vec();
    p.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 0.5);
    for _ in 0..3 {
        if p.len() < 3 {
            break;
        }
        let mut q = vec![p[0]];
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            q.push((a.0 * 0.75 + b.0 * 0.25, a.1 * 0.75 + b.1 * 0.25));
            q.push((a.0 * 0.25 + b.0 * 0.75, a.1 * 0.25 + b.1 * 0.75));
        }
        q.push(*p.last().unwrap());
        p = q;
    }
    let mut out = vec![p[0]];
    let mut carry = 0.0;
    for w in p.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = (b.0 - a.0).hypot(b.1 - a.1);
        let mut d = step - carry;
        while d <= len {
            let t = d / len;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            d += step;
        }
        carry = len - (d - step);
    }
    if let Some(l) = p.last()
        && out.last().is_some_and(|o| (o.0 - l.0).hypot(o.1 - l.1) > step * 0.3)
    {
        out.push(*l);
    }
    out
}

fn path_len(p: &[(f32, f32)]) -> f32 {
    p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// The serpent's spine (pixels, tail first) and half-width, from the layer's strokes.
fn spine(ring: bool, layer: &Layer, s: f32) -> Option<(Vec<(f32, f32)>, f32)> {
    let paint: Vec<&crate::paint::Stroke> = layer.strokes.iter().filter(|st| !st.erase).collect();
    let longest = paint.iter().max_by(|a, b| path_len(&a.pts).total_cmp(&path_len(&b.pts)))?;
    let r = longest.r * s;
    let pts: Vec<(f32, f32)> = longest.pts.iter().map(|(x, y)| (x * s, y * s)).collect();
    if ring {
        // A ring in the painted area's bounds.
        let all: Vec<(f32, f32)> = paint.iter().flat_map(|st| st.pts.iter().map(|(x, y)| (x * s, y * s))).collect();
        let (minx, maxx) = all.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        let (miny, maxy) = all.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let (cx, cy) = ((minx + maxx) / 2.0, (miny + maxy) / 2.0);
        let outer = ((maxx - minx).min(maxy - miny) / 2.0 + r).max(r * 1.2);
        let w = (outer * 0.16).max(3.0);
        let rr = outer - w * 1.1;
        let n = 240;
        // Tail tip just inside the mouth: the head (drawn last) covers it.
        let gap = (w * 1.6) / rr;
        let pts = (0..=n).map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * (std::f32::consts::TAU - gap);
            (cx + rr * a.cos(), cy + rr * a.sin())
        });
        return Some((pts.collect(), w));
    }
    let len = path_len(&pts);
    if len < r * 3.0 {
        // A dab: a coiled snake, tail outside, head resting in the middle.
        let (cx, cy) = pts[0];
        let w = r * 0.17;
        let n = 260;
        let turns = 2.6 * std::f32::consts::TAU;
        let coil = (0..=n).map(|i| {
            let t = i as f32 / n as f32;
            let rad = r * (0.86 - 0.62 * t);
            let a = t * turns;
            (cx + rad * a.cos(), cy + rad * a.sin())
        });
        return Some((coil.collect(), w));
    }
    let base = smooth_resample(&pts, 1.0);
    let w = r * 0.62;
    // A gentle side-to-side wave, calm near the head.
    let amp = r * 0.2;
    let lambda = r * 7.0;
    let total = path_len(&base);
    let mut s_acc = 0.0;
    let mut out = Vec::with_capacity(base.len());
    for i in 0..base.len() {
        let a = base[i.saturating_sub(1)];
        let b = base[(i + 1).min(base.len() - 1)];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy).max(1e-3);
        let (nx, ny) = (-dy / l, dx / l);
        if i > 0 {
            s_acc += (base[i].0 - base[i - 1].0).hypot(base[i].1 - base[i - 1].1);
        }
        let t = s_acc / total.max(1.0);
        let calm = 1.0 - smoothstep(0.82, 1.0, t);
        let off = amp * (s_acc / lambda * std::f32::consts::TAU).sin() * calm;
        out.push((base[i].0 + nx * off, base[i].1 + ny * off));
    }
    Some((smooth_resample(&out, 1.0), w))
}

/// Half-width along the body (t = 0 tail … 1 head).
fn profile(k: Kind, t: f32, w: f32) -> f32 {
    let tail = if k == Kind::Ouroboros { 0.25 } else { 0.08 };
    let grow = tail + (1.0 - tail) * smoothstep(0.0, 0.38, t);
    let neck = 1.0 - 0.18 * smoothstep(0.9, 1.0, t);
    w * grow * neck
}

/// Draw a serpent for `layer` on a page-sized canvas at `dpi`; None if the effect isn't a
/// serpent or the layer has no stroke.
pub fn draw(effect: &str, layer: &Layer, page: &PageBox, dpi: f32) -> Option<image::RgbaImage> {
    let k = kind(effect)?;
    let s = dpi / 72.0;
    let (w, h) = ((page.w * s).round().max(1.0) as u32, (page.h * s).round().max(1.0) as u32);
    let (sp, hw) = spine(k == Kind::Ouroboros || effect.ends_with("_ring"), layer, s)?;
    if sp.len() < 3 {
        return None;
    }
    let n = sp.len();
    let total = path_len(&sp).max(1.0);
    // Distance along the body of each spine point.
    let mut acc = vec![0.0f32; n];
    for i in 1..n {
        acc[i] = acc[i - 1] + (sp[i].0 - sp[i - 1].0).hypot(sp[i].1 - sp[i - 1].1);
    }
    let monster = matches!(k, Kind::Basilisk | Kind::Ouroboros);
    // Per pixel: (s along, v across, how far |v| reaches there) of the topmost body part (later =
    // nearer the head = on top). Monsters have hooked spikes along both flanks (|v| up to 1.6).
    let reach = |along: f32, t: f32| -> f32 {
        if !monster {
            return 1.0;
        }
        let f = (along / (hw * 1.1)).fract();
        let calm = smoothstep(0.08, 0.25, t) * (1.0 - smoothstep(0.9, 0.97, t));
        1.0 + 0.6 * (1.0 - f).powf(1.6) * calm
    };
    let mut uv: Vec<Option<(f32, f32, f32)>> = vec![None; (w * h) as usize];
    for i in 0..n - 1 {
        let (a, b) = (sp[i], sp[i + 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        let t_mid = acc[i] / total;
        let r = profile(k, t_mid, hw) * if monster { 1.65 } else { 1.0 } + 1.5;
        let (x0, x1) = ((a.0.min(b.0) - r).floor().max(0.0) as u32, ((a.0.max(b.0) + r).ceil().max(0.0) as u32).min(w));
        let (y0, y1) = ((a.1.min(b.1) - r).floor().max(0.0) as u32, ((a.1.max(b.1) + r).ceil().max(0.0) as u32).min(h));
        for py in y0..y1 {
            for px in x0..x1 {
                let (qx, qy) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let t_raw = (qx * dx + qy * dy) / l2;
                let t = t_raw.clamp(0.0, 1.0);
                let (ex, ey) = (qx - dx * t, qy - dy * t);
                let d = ex.hypot(ey);
                let along = acc[i] + t * l2.sqrt();
                let half = profile(k, along / total, hw);
                // Spikes stick out square to the body only, never from a segment's round end.
                let vmax = if (0.0..=1.0).contains(&t_raw) { reach(along, along / total) } else { 1.0 };
                if d > half * vmax + 1.0 {
                    continue;
                }
                // Signed: which side of the spine.
                let side = if dx * ey - dy * ex >= 0.0 { 1.0 } else { -1.0 };
                let v = side * d / half.max(0.5);
                let slot = &mut uv[(py * w + px) as usize];
                // The body is always over a spike; then nearer the head is on top.
                let body = v.abs() <= 1.0;
                let better = |(s0, v0, _): (f32, f32, f32)| {
                    let body0 = v0.abs() <= 1.0;
                    if body != body0 {
                        return body;
                    }
                    along > s0 + half * 0.5 || (along >= s0 - half * 0.5 && v.abs() < v0.abs())
                };
                if slot.is_none_or(better) {
                    *slot = Some((along, v, vmax));
                }
            }
        }
    }
    let mut cv = Canvas::new(w, h);
    let glow_col = if k == Kind::Basilisk { rgb(0x7CFFB0) } else { rgb(0xFF8A2A) };
    // A mystical aura around the monsters: their shape, blurred wide, in their glow.
    if monster {
        let shape: Vec<f32> = uv.iter().map(|e| if e.is_some() { 1.0 } else { 0.0 }).collect();
        let aura = box_blur(&box_blur(&shape, w, h, (hw * 0.6).max(2.0) as usize), w, h, (hw * 0.6).max(2.0) as usize);
        for (i, v) in aura.iter().enumerate() {
            if *v > 0.01 {
                cv.over((i as u32 % w) as i64, (i as u32 / w) as i64, glow_col, (v * 0.55).min(0.35));
            }
        }
    }
    // Soft shadow under the body: the body's shape, offset and blurred.
    let off = (hw * 0.25).max(1.5);
    let mut shadow = vec![0.0f32; (w * h) as usize];
    for (i, e) in uv.iter().enumerate() {
        if e.is_some() {
            let x = ((i as u32 % w) as f32 + off) as u32;
            let y = ((i as u32 / w) as f32 + off * 1.4) as u32;
            if x < w && y < h {
                shadow[(y * w + x) as usize] = 1.0;
            }
        }
    }
    let shadow = box_blur(&shadow, w, h, (off * 1.3).max(1.0) as usize);
    for (i, v) in shadow.iter().enumerate() {
        if *v > 0.0 {
            cv.over((i as u32 % w) as i64, (i as u32 / w) as i64, [20.0, 18.0, 14.0], v * 0.32);
        }
    }
    // The body.
    for (i, e) in uv.iter().enumerate() {
        let Some((along, v, vmax)) = *e else { continue };
        let t = along / total;
        let half = profile(k, t, hw);
        let edge = ((vmax - v.abs()) * half).clamp(0.0, 1.0);
        let c = if v.abs() > 1.0 {
            // A flank spike: dark horn to a bone tip.
            let f = ((v.abs() - 1.0) / (vmax - 1.0).max(0.05)).clamp(0.0, 1.0);
            lit(mix(rgb(0x15120D), rgb(0xD9CFA8), smoothstep(0.35, 1.0, f)), 0.3)
        } else if monster {
            let (base, g) = monster_color(k, along, v, hw);
            let c = lit(base, v);
            mix(c, glow_col, g)
        } else {
            let c = lit(body_color(k, along, v, t, hw), v);
            // Belly scales show as fine lines on the near flank.
            if v.abs() > 0.78 && ((along / (hw * 0.35)).fract() < 0.12) { mix(c, [0.0, 0.0, 0.0], 0.25) } else { c }
        };
        cv.over((i as u32 % w) as i64, (i as u32 / w) as i64, c, edge);
    }
    // The basilisk's barbed tail.
    if k == Kind::Basilisk {
        let (p0, p1) = (sp[0], sp[4.min(n - 1)]);
        let (dx, dy) = (p0.0 - p1.0, p0.1 - p1.1);
        let l = dx.hypot(dy).max(1e-3);
        let d = (dx / l, dy / l);
        let len = hw * 1.6;
        let barb = move |x: f32| {
            let t = x / len;
            if t < 0.35 { hw * 0.12 + hw * 0.75 * (t / 0.35) } else { hw * 0.87 * (1.0 - (t - 0.35) / 0.65) }
        };
        fill_frame(&mut cv, (p0.0 - d.0 * hw * 0.2, p0.1 - d.1 * hw * 0.2), d, len, &barb, &|x: f32, v: f32| lit(mix(rgb(0x15120D), rgb(0xD9CFA8), x / len), v * 0.7));
    }
    // Tail tip: the rattle.
    if k == Kind::Rattlesnake {
        let (p0, p1) = (sp[0], sp[3.min(n - 1)]);
        let (dx, dy) = (p0.0 - p1.0, p0.1 - p1.1);
        let l = dx.hypot(dy).max(1e-3);
        let (ux, uy) = (dx / l, dy / l);
        for j in 0..6 {
            let rr = hw * (0.42 - j as f32 * 0.045);
            let c = (p0.0 + ux * (j as f32 + 0.6) * rr * 1.5, p0.1 + uy * (j as f32 + 0.6) * rr * 1.5);
            disc(&mut cv, c, rr, mix(rgb(0xD9C7A0), rgb(0xB59E72), j as f32 / 6.0), 1.0);
            ring(&mut cv, c, rr, (rr * 0.18).max(0.8), rgb(0x6B5A3C));
        }
    }
    head(&mut cv, k, &sp, hw);
    let mut img = image::RgbaImage::new(w, h);
    for (i, p) in cv.px.iter().enumerate() {
        if p[3] > 0.0 {
            img.put_pixel(i as u32 % w, i as u32 / w, image::Rgba([p[0].round().clamp(0.0, 255.0) as u8, p[1].round().clamp(0.0, 255.0) as u8, p[2].round().clamp(0.0, 255.0) as u8, (p[3] * 255.0).round() as u8]));
        }
    }
    Some(img)
}

/// A separable box blur of radius `r` pixels.
pub(crate) fn box_blur(src: &[f32], w: u32, h: u32, r: usize) -> Vec<f32> {
    let (w, h) = (w as usize, h as usize);
    let pass = |src: &[f32], stride: usize, step: usize, count: usize, len: usize| -> Vec<f32> {
        let mut out = vec![0.0f32; src.len()];
        for line in 0..count {
            let base = line * stride;
            let mut sum = 0.0;
            let at = |i: isize| -> f32 { if i < 0 || i as usize >= len { 0.0 } else { src[base + i as usize * step] } };
            for i in -(r as isize)..=(r as isize) {
                sum += at(i);
            }
            for i in 0..len {
                out[base + i * step] = sum / (2 * r + 1) as f32;
                sum += at(i as isize + r as isize + 1) - at(i as isize - r as isize);
            }
        }
        out
    };
    let horiz = pass(src, w, 1, h, w);
    pass(&horiz, 1, w, w, h)
}

fn disc(cv: &mut Canvas, (cx, cy): (f32, f32), r: f32, c: Rgb, a: f32) {
    for y in (cy - r - 1.0).floor() as i64..=(cy + r + 1.0).ceil() as i64 {
        for x in (cx - r - 1.0).floor() as i64..=(cx + r + 1.0).ceil() as i64 {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            cv.over(x, y, c, a * (r + 0.5 - d).clamp(0.0, 1.0));
        }
    }
}

fn ring(cv: &mut Canvas, (cx, cy): (f32, f32), r: f32, t: f32, c: Rgb) {
    for y in (cy - r - 1.0).floor() as i64..=(cy + r + 1.0).ceil() as i64 {
        for x in (cx - r - 1.0).floor() as i64..=(cx + r + 1.0).ceil() as i64 {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            cv.over(x, y, c, (t / 2.0 + 0.5 - (d - r + t / 2.0).abs()).clamp(0.0, 1.0));
        }
    }
}

/// A filled shape given in the head's frame: `half(x)` is the half-width at x (0…len) along
/// `dir` from `at`; `col(x, y)` its colour.
fn fill_frame(cv: &mut Canvas, at: (f32, f32), dir: (f32, f32), len: f32, half: &dyn Fn(f32) -> f32, col: &dyn Fn(f32, f32) -> Rgb) {
    let (ux, uy) = dir;
    let (nx, ny) = (-uy, ux);
    let reach = len + 2.0 + (0..=20).map(|i| half(len * i as f32 / 20.0)).fold(0.0, f32::max);
    for y in (at.1 - reach).floor() as i64..=(at.1 + reach).ceil() as i64 {
        for x in (at.0 - reach).floor() as i64..=(at.0 + reach).ceil() as i64 {
            let (qx, qy) = (x as f32 + 0.5 - at.0, y as f32 + 0.5 - at.1);
            let fx = qx * ux + qy * uy;
            let fy = qx * nx + qy * ny;
            if !(-1.0..=len + 1.0).contains(&fx) {
                continue;
            }
            let hw = half(fx.clamp(0.0, len));
            let edge = (hw - fy.abs() + 0.5).clamp(0.0, 1.0) * (fx + 0.5).clamp(0.0, 1.0) * (len - fx + 0.5).clamp(0.0, 1.0);
            if edge > 0.0 {
                cv.over(x, y, col(fx, fy / hw.max(0.5)), edge);
            }
        }
    }
}

fn head(cv: &mut Canvas, k: Kind, sp: &[(f32, f32)], hw: f32) {
    let n = sp.len();
    let end = sp[n - 1];
    let back = sp[n.saturating_sub(6)];
    let (dx, dy) = (end.0 - back.0, end.1 - back.1);
    let l = dx.hypot(dy).max(1e-3);
    let dir = (dx / l, dy / l);
    let neck = profile(k, 1.0, hw);
    let (len, wide, tip) = match k {
        Kind::Rattlesnake => (hw * 3.0, hw * 1.7, 0.42),
        Kind::Python | Kind::TreePython => (hw * 2.8, hw * 1.35, 0.5),
        Kind::Coral => (hw * 2.1, hw * 1.0, 0.62),
        Kind::Basilisk => (hw * 3.9, hw * 2.0, 0.2),
        Kind::Ouroboros => (hw * 3.6, hw * 1.85, 0.2),
    };
    let start = (end.0 - dir.0 * len * 0.12, end.1 - dir.1 * len * 0.12);
    let menacing = matches!(k, Kind::Basilisk | Kind::Ouroboros);
    let half = move |x: f32| -> f32 {
        if menacing {
            // An angular wedge: wide jaw, straight sides to a sharp snout.
            let t = x / len;
            return if t < 0.45 { neck + (wide - neck) * smoothstep(0.0, 0.45, t) } else { wide * (1.0 - (t - 0.45) / 0.55 * 0.78) };
        }
        let t = x / len;
        let swell = if t < 0.4 { neck + (wide - neck) * smoothstep(0.0, 0.4, t) } else { wide };
        let snout = 1.0 - (1.0 - tip) * smoothstep(0.55, 1.0, t);
        let round = (1.0 - ((t - 0.86).max(0.0) / 0.14).powi(2)).max(0.0).sqrt();
        swell * snout * if t > 0.86 { round.max(0.35) } else { 1.0 }
    };
    let (top, dark) = match k {
        Kind::Rattlesnake => (rgb(0xB59A6E), rgb(0x4A3826)),
        Kind::Python => (rgb(0xC9A04E), rgb(0x3A2C18)),
        Kind::TreePython => (rgb(0x34A346), rgb(0x1F6E2C)),
        Kind::Coral => (rgb(0x191716), rgb(0x191716)),
        Kind::Basilisk => (rgb(0x16452C), rgb(0x05140C)),
        Kind::Ouroboros => (rgb(0x5A3412), rgb(0x140A04)),
    };
    // The forked tongue (rattlesnake).
    if k == Kind::Rattlesnake {
        let base = (start.0 + dir.0 * len, start.1 + dir.1 * len);
        let tl = len * 0.55;
        let mid = (base.0 + dir.0 * tl * 0.7, base.1 + dir.1 * tl * 0.7);
        let red = rgb(0xB0222A);
        line(cv, base, mid, (hw * 0.09).max(0.8), red);
        for sgn in [-1.0f32, 1.0] {
            let (nx, ny) = (-dir.1 * sgn, dir.0 * sgn);
            let f = (mid.0 + dir.0 * tl * 0.32 + nx * tl * 0.14, mid.1 + dir.1 * tl * 0.32 + ny * tl * 0.14);
            line(cv, mid, f, (hw * 0.07).max(0.7), red);
        }
    }
    let col = move |x: f32, v: f32| -> Rgb {
        let t = x / len;
        let mut c = lit(top, v);
        if k == Kind::Rattlesnake && (v.abs() - (0.35 + t * 0.25)).abs() < 0.08 && t > 0.3 {
            c = dark; // the dark stripe through the eye
        }
        if k == Kind::Coral && t > 0.45 {
            c = lit(rgb(0xF0C23A), v);
        }
        if matches!(k, Kind::Basilisk | Kind::Ouroboros) {
            // Head plates: a faint grid of scale edges.
            let (gu, gv) = ((x / (hw * 0.42)).fract(), ((v + 1.0) * 2.5).fract());
            if gu < 0.08 || gv < 0.08 {
                c = mix(c, rgb(0x0A2E1C), 0.35);
            }
        }
        c
    };
    // The basilisk's crown: a frill of sharp obsidian spikes with gold tips, under the head.
    if k == Kind::Basilisk {
        let base = (start.0 + dir.0 * len * 0.4, start.1 + dir.1 * len * 0.4);
        let back = (-dir.0, -dir.1);
        for i in 0..9 {
            let f = i as f32 / 8.0 - 0.5;
            let a = f * 3.3;
            let (ca, sa) = (a.cos(), a.sin());
            let d = (back.0 * ca - back.1 * sa, back.0 * sa + back.1 * ca);
            let spike = hw * (2.5 - f.abs() * 1.6);
            let from = (base.0 + d.0 * hw * 0.6, base.1 + d.1 * hw * 0.6);
            let half_s = move |x: f32| (1.0 - x / spike).powf(1.3) * hw * 0.26;
            fill_frame(cv, from, d, spike, &half_s, &|x: f32, v: f32| lit(mix(rgb(0x1A1712), rgb(0xD4A83A), smoothstep(0.45, 1.0, x / spike)), v * 0.7));
        }
    }
    // Two great horns swept back from the monsters' heads (under the head).
    if menacing {
        let (nx, ny) = (-dir.1, dir.0);
        for sgn in [-1.0f32, 1.0] {
            let root = (start.0 + dir.0 * len * 0.3 + nx * half(len * 0.3) * 0.55 * sgn, start.1 + dir.1 * len * 0.3 + ny * half(len * 0.3) * 0.55 * sgn);
            let hl = hw * 2.6;
            // A curve: three tapered segments turning outward.
            let mut p = root;
            let mut d = (-dir.0 + nx * 0.35 * sgn, -dir.1 + ny * 0.35 * sgn);
            for seg in 0..3 {
                let l = d.0.hypot(d.1);
                d = (d.0 / l, d.1 / l);
                let sl = hl / 3.0;
                let (w0, w1) = (hw * 0.36 * (1.0 - seg as f32 / 3.0), hw * 0.36 * (1.0 - (seg + 1) as f32 / 3.0));
                let shape = move |x: f32| w0 + (w1 - w0) * x / sl + 0.4;
                fill_frame(cv, p, d, sl * 1.08, &shape, &|x: f32, v: f32| {
                    let ring = ((x / (hw * 0.22)).fract() < 0.18) as i32 as f32;
                    lit(mix(mix(rgb(0x1A1610), rgb(0xCFC4A0), ((seg as f32 + x / sl) / 3.0).powf(1.5)), rgb(0x0A0806), ring * 0.18), v * 0.7)
                });
                p = (p.0 + d.0 * sl, p.1 + d.1 * sl);
                d = (d.0 + nx * 0.45 * sgn, d.1 + ny * 0.45 * sgn);
            }
        }
    }
    fill_frame(cv, start, dir, len, &half, &col);
    // Eyes and nostrils.
    let (nx, ny) = (-dir.1, dir.0);
    if menacing {
        let glow = if k == Kind::Basilisk { rgb(0xD8FF3A) } else { rgb(0xFF4A24) };
        let ring = if k == Kind::Basilisk { rgb(0xFF8A1A) } else { rgb(0x7A0A06) };
        // Jagged teeth along the front of the jaw.
        for sgn in [-1.0f32, 1.0] {
            let mut x = len * 0.5;
            while x < len * 0.93 {
                let e = (start.0 + dir.0 * x + nx * half(x) * sgn, start.1 + dir.1 * x + ny * half(x) * sgn);
                let td = (dir.0 * 0.45 + nx * sgn, dir.1 * 0.45 + ny * sgn);
                let tl = td.0.hypot(td.1);
                let tooth_len = hw * 0.32;
                let tooth = move |q: f32| (1.0 - q / tooth_len) * hw * 0.08;
                fill_frame(cv, (e.0 - td.0 / tl * hw * 0.05, e.1 - td.1 / tl * hw * 0.05), (td.0 / tl, td.1 / tl), tooth_len, &tooth, &|_, v: f32| lit(rgb(0xF0E8D0), v));
                x += hw * 0.3;
            }
        }
        // Eyes: slanted, glowing almonds (the basilisk has a second, smaller pair behind).
        let pairs: &[(f32, f32)] = if k == Kind::Basilisk { &[(0.52, 1.0), (0.3, 0.62)] } else { &[(0.5, 1.0)] };
        for &(at, size) in pairs {
            for sgn in [-1.0f32, 1.0] {
                let ex = len * at;
                let ey = half(ex) * 0.58 * sgn;
                let c = (start.0 + dir.0 * ex + nx * ey, start.1 + dir.1 * ex + ny * ey);
                let er = (hw * 0.32 * size).max(1.2);
                disc(cv, c, er * 1.15, glow, 0.16);
                // Tilted toward the snout and inward: a scowl.
                let tilt = 0.45 * sgn;
                let ed = {
                    let (c0, s0) = (tilt.cos(), -tilt.sin());
                    (dir.0 * c0 - dir.1 * s0, dir.0 * s0 + dir.1 * c0)
                };
                let el = er * 2.8;
                let eye = move |x: f32| (1.0 - (2.0 * x / el - 1.0).powi(2)).max(0.0).powf(0.7) * er * 0.5;
                let from = (c.0 - ed.0 * el / 2.0, c.1 - ed.1 * el / 2.0);
                fill_frame(cv, from, ed, el, &eye, &|x: f32, _v: f32| mix(ring, glow, 1.0 - ((x / el) - 0.5).abs() * 1.8));
                let sl = el * 0.8;
                let slit = move |x: f32| (1.0 - (2.0 * x / sl - 1.0).powi(2)).max(0.0).sqrt() * er * 0.1;
                fill_frame(cv, (c.0 - ed.0 * sl / 2.0, c.1 - ed.1 * sl / 2.0), ed, sl, &slit, &|_, _| rgb(0x050505));
                // A brow spike over the outer corner, swept back.
                if size >= 1.0 {
                    let bd = (-dir.0 + nx * 0.8 * sgn, -dir.1 + ny * 0.8 * sgn);
                    let bl = bd.0.hypot(bd.1);
                    let spike = er * 2.2;
                    let brow = move |x: f32| (1.0 - x / spike).powf(1.2) * er * 0.45;
                    fill_frame(cv, (c.0 + nx * er * 0.6 * sgn, c.1 + ny * er * 0.6 * sgn), (bd.0 / bl, bd.1 / bl), spike, &brow, &|x: f32, v: f32| lit(mix(rgb(0x15120D), rgb(0xD9CFA8), x / spike), v * 0.6));
                }
            }
        }
        // Nostril slits.
        for sgn in [-1.0f32, 1.0] {
            let no = (start.0 + dir.0 * len * 0.88 + nx * half(len * 0.88) * 0.35 * sgn, start.1 + dir.1 * len * 0.88 + ny * half(len * 0.88) * 0.35 * sgn);
            disc(cv, no, (hw * 0.07).max(0.6), rgb(0x050403), 1.0);
        }
        return;
    }
    for sgn in [-1.0f32, 1.0] {
        let ex = len * 0.6;
        let ey = half(ex) * 0.62 * sgn;
        let c = (start.0 + dir.0 * ex + nx * ey, start.1 + dir.1 * ex + ny * ey);
        let er = (hw * 0.24).max(1.2);
        let iris = match k {
            Kind::Basilisk => rgb(0xFFE14A),
            Kind::TreePython => rgb(0xE8D25A),
            Kind::Coral => rgb(0x222222),
            _ => rgb(0xD9A53A),
        };
        if k == Kind::Basilisk {
            disc(cv, c, er * 2.2, rgb(0xFFE96A), 0.25); // the glow
        }
        disc(cv, c, er, iris, 1.0);
        // A vertical slit (rounded for the coral snake), across the head.
        for i in -6..=6 {
            let f = i as f32 / 6.0;
            let p = (c.0 + dir.0 * f * er * 0.85, c.1 + dir.1 * f * er * 0.85);
            disc(cv, p, er * if k == Kind::Coral { 0.6 } else { 0.18 }, rgb(0x0A0A0A), 1.0);
        }
        disc(cv, (c.0 - dir.0 * er * 0.3 + nx * er * 0.3 * sgn, c.1 - dir.1 * er * 0.3 + ny * er * 0.3 * sgn), er * 0.22, [255.0, 255.0, 255.0], 0.8);
        let no = (start.0 + dir.0 * len * 0.9 + nx * half(len * 0.9) * 0.4 * sgn, start.1 + dir.1 * len * 0.9 + ny * half(len * 0.9) * 0.4 * sgn);
        disc(cv, no, (hw * 0.06).max(0.6), rgb(0x1A1410), 0.9);
    }
}

fn line(cv: &mut Canvas, a: (f32, f32), b: (f32, f32), w: f32, c: Rgb) {
    let n = ((b.0 - a.0).hypot(b.1 - a.1) / (w * 0.4).max(0.3)).ceil().max(1.0) as usize;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        disc(cv, (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), w / 2.0, c, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Stroke;

    const LETTER: PageBox = PageBox { w: 612.0, h: 792.0, margins: (72.0, 72.0, 72.0, 72.0) };

    #[test]
    fn every_serpent_draws_along_a_stroke_and_coiled() {
        let long = Layer { effect: None, strokes: vec![Stroke { erase: false, r: 24.0, pts: vec![(80.0, 600.0), (200.0, 520.0), (320.0, 560.0), (450.0, 420.0)] }] };
        let dab = Layer { effect: None, strokes: vec![Stroke { erase: false, r: 60.0, pts: vec![(300.0, 300.0)] }] };
        for (id, _) in KINDS {
            for l in [&long, &dab] {
                let img = draw(id, l, &LETTER, 60.0).expect(id);
                let ink = img.pixels().filter(|p| p[3] > 200).count();
                assert!(ink > 500, "{id}: {ink}");
            }
        }
        assert!(draw("parchment", &long, &LETTER, 60.0).is_none());
    }
}
