//! WordArt Transform (`a:prstTxWarp`): text bent along a path or squeezed into an envelope.
//!
//! Each preset is a mapping of the text's box onto itself in normalized coordinates (u right,
//! v down, both 0..1). Every glyph gets the affine approximation of that mapping at its centre
//! (`TextFx::warp`), so letters follow curves, and rotate along the Follow Path presets, while
//! all text effects (fills, outlines, glow, shadows, 3-D) still apply to them.

use super::Item;
use std::f32::consts::PI;
use std::sync::Arc;

/// The presets we draw, as (DrawingML name, Word's name), in the order of Word's gallery.
pub const PRESETS: &[(&str, &str)] = &[
    ("textArchUp", "Arch"),
    ("textArchDown", "Arch: Down"),
    ("textCircle", "Circle"),
    ("textPlain", "Square"),
    ("textStop", "Stop"),
    ("textTriangle", "Triangle: Up"),
    ("textTriangleInverted", "Triangle: Down"),
    ("textChevron", "Chevron: Up"),
    ("textChevronInverted", "Chevron: Down"),
    ("textArchUpPour", "Arch: Up (Pour)"),
    ("textArchDownPour", "Arch: Down (Pour)"),
    ("textCirclePour", "Circle (Pour)"),
    ("textCurveUp", "Curve: Up"),
    ("textCurveDown", "Curve: Down"),
    ("textCanUp", "Can: Up"),
    ("textCanDown", "Can: Down"),
    ("textWave1", "Wave: Down"),
    ("textWave2", "Wave: Up"),
    ("textDoubleWave1", "Double Wave: Down"),
    ("textWave4", "Double Wave: Up"),
    ("textInflate", "Inflate"),
    ("textDeflate", "Deflate"),
    ("textInflateBottom", "Inflate: Bottom"),
    ("textDeflateBottom", "Deflate: Bottom"),
    ("textInflateTop", "Inflate: Top"),
    ("textDeflateTop", "Deflate: Top"),
    ("textDeflateInflate", "Deflate: Inflate"),
    ("textFadeRight", "Fade: Right"),
    ("textFadeLeft", "Fade: Left"),
    ("textFadeUp", "Fade: Up"),
    ("textFadeDown", "Fade: Down"),
    ("textSlantUp", "Slant: Up"),
    ("textSlantDown", "Slant: Down"),
    ("textCascadeUp", "Cascade: Up"),
    ("textCascadeDown", "Cascade: Down"),
];

/// Follow Path presets (the text runs along a curve rather than filling an envelope).
pub fn follows_path(prst: &str) -> bool {
    matches!(prst, "textArchUp" | "textArchDown" | "textCircle")
}

/// Is `prst` one we draw (anything else, `textNoShape` included, is left straight)?
pub fn supported(prst: &str) -> bool {
    PRESETS.iter().any(|p| p.0 == prst) && prst != "textPlain"
}

/// An envelope: the text column at `u` spans `top(u)..bottom(u)` of the box.
fn envelope(prst: &str, u: f32) -> Option<(f32, f32)> {
    let s = (PI * u).sin();
    let q = (2.0 * u - 1.0).powi(2);
    let a = (2.0 * u - 1.0).abs();
    let r = |t: f32, b: f32| Some((t, b));
    match prst {
        "textStop" => {
            let c = u.min(1.0 - u);
            let t = if c < 0.25 { 0.22 * (1.0 - c / 0.25) } else { 0.0 };
            r(t, 1.0 - t)
        }
        "textTriangle" => r(0.75 * a, 1.0),
        "textTriangleInverted" => r(0.0, 1.0 - 0.75 * a),
        "textChevron" => r(0.35 * a, 0.65 + 0.35 * a),
        "textChevronInverted" => r(0.35 * (1.0 - a), 1.0 - 0.35 * a),
        "textCurveUp" => {
            let t = 0.35 * (1.0 - (PI * u / 2.0).sin());
            r(t, t + 0.65)
        }
        "textCurveDown" => {
            let t = 0.35 * (1.0 - (PI * (1.0 - u) / 2.0).sin());
            r(t, t + 0.65)
        }
        "textCanUp" => r(0.25 * s, 0.75 + 0.25 * s),
        "textCanDown" => r(0.25 * (1.0 - s), 1.0 - 0.25 * s),
        "textWave1" => {
            let t = 0.25 * (1.0 + (2.0 * PI * u).sin()) / 2.0;
            r(t, t + 0.75)
        }
        "textWave2" => {
            let t = 0.25 * (1.0 - (2.0 * PI * u).sin()) / 2.0;
            r(t, t + 0.75)
        }
        "textDoubleWave1" => {
            let t = 0.2 * (1.0 + (4.0 * PI * u).sin()) / 2.0;
            r(t, t + 0.8)
        }
        "textWave4" => {
            let t = 0.2 * (1.0 - (4.0 * PI * u).sin()) / 2.0;
            r(t, t + 0.8)
        }
        "textInflate" => r(0.3 * q, 1.0 - 0.3 * q),
        "textDeflate" => r(0.3 * (1.0 - q), 1.0 - 0.3 * (1.0 - q)),
        "textInflateBottom" => r(0.0, 1.0 - 0.45 * q),
        "textDeflateBottom" => r(0.0, 1.0 - 0.45 * (1.0 - q)),
        "textInflateTop" => r(0.45 * q, 1.0),
        "textDeflateTop" => r(0.45 * (1.0 - q), 1.0),
        "textDeflateInflate" => r(0.3 * (1.0 - q), 1.0 - 0.3 * q),
        "textFadeRight" => r(0.35 * u, 1.0 - 0.35 * u),
        "textFadeLeft" => r(0.35 * (1.0 - u), 1.0 - 0.35 * (1.0 - u)),
        "textSlantUp" => r(0.3 * (1.0 - u), 1.0 - 0.3 * u),
        "textSlantDown" => r(0.3 * u, 1.0 - 0.3 * (1.0 - u)),
        "textCascadeUp" => r(0.45 * (1.0 - u), 1.0),
        "textCascadeDown" => r(0.45 * u, 1.0),
        _ => None,
    }
}

/// Where the box point (u, v) goes. `band` is the text's thickness as a share of the radius
/// on the Follow Path presets.
fn map(prst: &str, u: f32, v: f32, band: f32) -> (f32, f32) {
    let polar = |theta: f32, r: f32| (0.5 + 0.5 * r * theta.cos(), 0.5 + 0.5 * r * theta.sin());
    match prst {
        // Along the top of the ellipse, letters standing on it (their tops outward).
        "textArchUp" => polar(PI + PI * u, 1.0 - v * band),
        "textArchUpPour" => polar(PI + PI * u, 1.0 - v * 0.7),
        // Along the bottom, left to right, tops toward the centre.
        "textArchDown" => polar(PI - PI * u, (1.0 - band) + v * band),
        "textArchDownPour" => polar(PI - PI * u, 0.3 + v * 0.7),
        // All the way round, starting at the left, clockwise.
        "textCircle" => polar(PI + 2.0 * PI * u, 1.0 - v * band),
        "textCirclePour" => polar(PI + 2.0 * PI * u, 1.0 - v * 0.7),
        // Narrower at the top / bottom.
        "textFadeUp" => {
            let i = 0.35 * (1.0 - v);
            (i + u * (1.0 - 2.0 * i), v)
        }
        "textFadeDown" => {
            let i = 0.35 * v;
            (i + u * (1.0 - 2.0 * i), v)
        }
        _ => match envelope(prst, u) {
            Some((t, b)) => (u, t + v * (b - t)),
            None => (u, v),
        },
    }
}

/// Warp the glyphs among `items` (a text box's laid-out text) into the box `target`
/// (x, y, w, h, page points). Other items (underlines, highlights) are left as they are.
pub fn apply(items: &mut [Item], target: (f32, f32, f32, f32), prst: &str) {
    if !supported(prst) {
        return;
    }
    // The text's own extent is what gets mapped onto the box.
    let mut src = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for it in items.iter() {
        if let Item::Glyphs { font, size, y, glyphs, chars, scale_x, .. } = it {
            for (i, (_, gx)) in glyphs.iter().enumerate() {
                let adv = chars.get(i).map(|c| font.advance(*c, *size) * scale_x).unwrap_or(0.0);
                src.0 = src.0.min(*gx);
                src.2 = src.2.max(gx + adv);
            }
            if !glyphs.is_empty() {
                src.1 = src.1.min(y - font.ascent(*size));
                src.3 = src.3.max(y + font.descent(*size));
            }
        }
    }
    if src.0 >= src.2 || src.1 >= src.3 {
        return;
    }
    let (sw, sh) = (src.2 - src.0, src.3 - src.1);
    let (tx, ty, tw, th) = target;
    if tw < 1.0 || th < 1.0 {
        return;
    }
    // Follow Path: the letters keep about their height, measured against the radius.
    let band = (sh / (th.min(tw) / 2.0)).clamp(0.12, 0.6);
    let to_page = |u: f32, v: f32| {
        let (a, b) = map(prst, u, v, band);
        (tx + a * tw, ty + b * th)
    };
    for it in items.iter_mut() {
        let Item::Glyphs { font, size, y, glyphs, chars, scale_x, synth_italic, fx, .. } = it else { continue };
        let mut mats = Vec::with_capacity(glyphs.len());
        for (i, (_, gx)) in glyphs.iter().enumerate() {
            let adv = chars.get(i).map(|c| font.advance(*c, *size) * *scale_x).unwrap_or(*size * 0.5);
            // Centre of the glyph, normalized, and the mapping's derivatives there.
            let (cx, cy) = (gx + adv / 2.0, *y - *size * 0.35);
            let (u, v) = ((cx - src.0) / sw, (cy - src.1) / sh);
            let h = 0.002;
            let c = to_page(u, v);
            let (xp, xm) = (to_page(u + h, v), to_page(u - h, v));
            let (yp, ym) = (to_page(u, v + h), to_page(u, v - h));
            // d(page)/d(source x) and d(page)/d(source y).
            let jx = ((xp.0 - xm.0) / (2.0 * h * sw), (xp.1 - xm.1) / (2.0 * h * sw));
            let jy = ((yp.0 - ym.0) / (2.0 * h * sh), (yp.1 - ym.1) / (2.0 * h * sh));
            // Follow Path: the letters keep their proportions, turned along the path (a short
            // word spreads out round a circle instead of stretching to fill it).
            let (jx, jy) = if follows_path(prst) {
                let (lx, ly) = (jx.0.hypot(jx.1).max(1e-6), jy.0.hypot(jy.1).max(1e-6));
                ((jx.0 / lx * ly, jx.1 / lx * ly), jy)
            } else {
                (jx, jy)
            };
            // Glyph space (lx, ly) is the source point (gx + sx*(lx - 0.2*ly*italic), y + ly).
            let sx = *scale_x;
            let it_k = if *synth_italic { 0.2 } else { 0.0 };
            let (ox, oy) = (gx - cx, *y - cy);
            let e = c.0 + jx.0 * ox + jy.0 * oy;
            let f = c.1 + jx.1 * ox + jy.1 * oy;
            mats.push([jx.0 * sx, jx.1 * sx, jy.0 - it_k * sx * jx.0, jy.1 - it_k * sx * jx.1, e, f]);
        }
        fx.warp = Some(Arc::new(mats));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_keep_the_box() {
        for (p, _) in PRESETS {
            for &(u, v) in &[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.25, 0.8)] {
                let (a, b) = map(p, u, v, 0.4);
                assert!((-0.01..=1.01).contains(&a) && (-0.01..=1.01).contains(&b), "{p} maps ({u}, {v}) outside the box: ({a}, {b})");
            }
        }
        // The arch's middle letter stands on top, upright.
        let (_, top) = map("textArchUp", 0.5, 0.0, 0.4);
        assert!(top < 0.01);
    }
}
