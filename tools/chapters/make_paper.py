#!/usr/bin/env python3
"""Chapter theme paper art (round 2): procedural, original textures for src/chapters.rs.

For every pack, writes to assets/chapters/<pack>/:
  paper.jpg     a light paper texture for every page (fibres, mottling, a soft vignette)
  document.jpg  the full-page "found document" opener: aged paper with stains, foxing, darker
                edges, faint made-up handwriting (random pen strokes, not text) and corner ornaments
and assets/chapters/tape.png: a strip of semi-transparent masking tape (shared).

Corner ornaments come from tools/chapters/svg/<pack>-corner.svg (written here, rendered with rsvg-convert).
Run: python3 tools/chapters/make_paper.py   (needs numpy, Pillow, rsvg-convert; deterministic seeds)
"""
import io
import math
import os
import subprocess

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "assets", "chapters")
SVG = os.path.join(HERE, "svg")
W, H = 1240, 1754  # A4 at 150 dpi; stretched to the page size when used

PACKS = {
    # paper tint, aged tint, ink of the corners, faded "handwriting" ink
    "explorer": {"paper": (247, 240, 225), "aged": (226, 205, 165), "ink": "#4A3520", "hand": (92, 66, 40)},
    "clockwork": {"paper": (246, 243, 236), "aged": (222, 212, 188), "ink": "#3A352D", "hand": (60, 56, 52)},
    "seafarer": {"paper": (242, 243, 238), "aged": (214, 214, 198), "ink": "#1E3448", "hand": (38, 60, 92)},
    "keys": {"paper": (247, 241, 230), "aged": (228, 208, 180), "ink": "#3B2320", "hand": (86, 44, 40)},
}


def noise(shape, scale, rng):
    """Smooth value noise: random grid upsampled with bicubic filtering."""
    h, w = shape
    small = rng.random((max(2, h // scale), max(2, w // scale)))
    img = Image.fromarray((small * 255).astype(np.uint8)).resize((w, h), Image.BICUBIC)
    return np.asarray(img).astype(np.float32) / 255.0


def fibres(shape, rng, n, length, alpha):
    img = Image.new("L", (shape[1], shape[0]), 0)
    d = ImageDraw.Draw(img)
    for _ in range(n):
        x, y = rng.random() * shape[1], rng.random() * shape[0]
        a = rng.random() * math.pi
        l = length * (0.4 + rng.random())
        d.line([(x, y), (x + math.cos(a) * l, y + math.sin(a) * l)], fill=int(255 * alpha * rng.random()), width=1)
    return np.asarray(img.filter(ImageFilter.GaussianBlur(0.6))).astype(np.float32) / 255.0


def vignette(shape, strength):
    h, w = shape
    y, x = np.mgrid[0:h, 0:w]
    dx, dy = (x - w / 2) / (w / 2), (y - h / 2) / (h / 2)
    r = np.sqrt(dx ** 4 + dy ** 4) ** 0.5  # squarish falloff, like a sheet's edges
    return np.clip((r - 0.55) / 0.6, 0, 1) ** 1.6 * strength


def tint(base, toward, amount):
    """Blend each pixel of `base` (HxWx3) toward colour `toward` by `amount` (HxW)."""
    t = np.array(toward, dtype=np.float32)
    return base + (t - base) * amount[..., None]


def paper(spec, seed):
    rng = np.random.default_rng(seed)
    base = np.ones((H, W, 3), np.float32) * np.array(spec["paper"], np.float32)
    mott = noise((H, W), 90, rng) * 0.6 + noise((H, W), 25, rng) * 0.4
    base = tint(base, spec["aged"], (mott - 0.5).clip(0, 1) * 0.35)
    base = tint(base, (255, 255, 255), (0.5 - mott).clip(0, 1) * 0.25)
    base = tint(base, spec["aged"], fibres((H, W), rng, 2500, 18, 0.6) * 0.5)
    base = tint(base, spec["aged"], vignette((H, W), 0.45))
    grain = (rng.random((H, W)) - 0.5) * 6
    return np.clip(base + grain[..., None], 0, 255)


def handwriting(spec, rng, box):
    """Faint lines of made-up cursive: chains of slanted loops, no real letters."""
    x0, y0, x1, y1 = box
    s = 2  # drawn at twice the size, then reduced (smooth strokes)
    img = Image.new("L", ((x1 - x0) * s, (y1 - y0) * s), 0)
    d = ImageDraw.Draw(img)
    y = 30 * s
    while y < (y1 - y0 - 20) * s:
        x = (10 + rng.random() * 40) * s
        end = (x1 - x0 - 10 - rng.random() * 120) * s
        while x < end:
            word = int(rng.integers(2, 8))
            pts = []
            for k in range(word * 6):
                t = k / 6.0
                h = (9 + rng.random() * 9 if rng.random() < 0.15 else 5 + rng.random() * 3) * s
                px = x + t * 9 * s + math.sin(t * math.pi * 2) * 3 * s
                py = y - abs(math.sin(t * math.pi)) * h + t * 0.6
                pts.append((px, py))
            d.line(pts, fill=int(110 + rng.random() * 70), width=2 * s, joint="curve")
            x += (word * 9 + 14 + rng.random() * 18) * s
        y += (34 + rng.random() * 6) * s
    img = img.resize((x1 - x0, y1 - y0), Image.LANCZOS).filter(ImageFilter.GaussianBlur(0.5))
    return box, np.asarray(img).astype(np.float32) / 255.0


def stain(shape, rng, cx, cy, r):
    """A coffee ring: a darker rim and a faint inside."""
    h, w = shape
    y, x = np.mgrid[0:h, 0:w]
    wob = noise((h, w), 60, rng) * 0.25 + 0.88
    dist = np.sqrt((x - cx) ** 2 + (y - cy) ** 2) / (r * wob)
    rim = np.exp(-((dist - 1.0) / 0.05) ** 2) * 0.55
    inside = (dist < 1.0) * 0.12
    return rim + inside


def corner_svg(pack, ink):
    """An L-shaped double rule with the pack's ornament at the corner (top-left; rotated for the others)."""
    o = [f'<g fill="none" stroke="{ink}" stroke-linecap="round" stroke-linejoin="round">',
         '<path d="M 60 20 L 380 20 M 20 60 L 20 380" stroke-width="5"/>',
         '<path d="M 70 34 L 330 34 M 34 70 L 34 330" stroke-width="1.8"/>']
    if pack == "explorer":
        o.append('<path d="M 20 60 C 20 30, 30 20, 60 20 M 46 46 C 70 46, 80 70, 64 80 C 50 88, 40 74, 50 66 '
                 'M 46 46 C 46 70, 70 80, 80 64 C 88 50, 74 40, 66 50" stroke-width="4"/>')
        o.append(f'<polygon points="46,34 52,46 46,58 40,46" fill="{ink}" stroke="none"/>')
    elif pack == "clockwork":
        teeth = []
        for i in range(12):
            a1, a2 = math.radians(i * 30 - 8), math.radians(i * 30 + 8)
            teeth.append(f"M {50 + 26 * math.cos(a1):.1f} {50 + 26 * math.sin(a1):.1f} L {50 + 36 * math.cos(a1):.1f} {50 + 36 * math.sin(a1):.1f} "
                         f"L {50 + 36 * math.cos(a2):.1f} {50 + 36 * math.sin(a2):.1f} L {50 + 26 * math.cos(a2):.1f} {50 + 26 * math.sin(a2):.1f}")
        o.append(f'<path d="{" ".join(teeth)}" stroke-width="3"/><circle cx="50" cy="50" r="26" stroke-width="4"/><circle cx="50" cy="50" r="9" stroke-width="3"/>')
    elif pack == "seafarer":
        o.append('<ellipse cx="50" cy="50" rx="26" ry="20" stroke-width="5" transform="rotate(45 50 50)"/>'
                 '<path d="M 68 68 C 90 80, 96 100, 120 100 M 68 68 C 80 90, 100 96, 100 120" stroke-width="4"/>')
    else:
        o.append('<path d="M 30 90 C 30 50, 50 30, 90 30" stroke-width="4"/>')
        o.append(f'<path d="M 60 60 q 22 -6 28 -28 q -22 6 -28 28 z" fill="{ink}" fill-opacity="0.55" stroke-width="2"/>')
        o.append(f'<circle cx="50" cy="50" r="7" fill="{ink}" stroke="none"/>')
    o.append("</g>")
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400" viewBox="0 0 400 400">{"".join(o)}</svg>'


def corner_png(pack, ink, px):
    src = os.path.join(SVG, f"{pack}-corner.svg")
    with open(src, "w") as f:
        f.write(corner_svg(pack, ink))
    out = subprocess.run(["rsvg-convert", "-w", str(px), src], check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(out)).convert("RGBA")


def document(pack, spec, seed):
    rng = np.random.default_rng(seed)
    base = paper(spec, seed + 1)
    # Older: more yellowing, darker edges, foxing, two stains.
    base = tint(base, spec["aged"], noise((H, W), 140, rng) * 0.45 + vignette((H, W), 0.9))
    fox = (noise((H, W), 4, rng) > 0.82) * noise((H, W), 30, rng) * 0.5
    base = tint(base, (150, 110, 70), fox * 0.35)
    for _ in range(2):
        cx, cy = rng.random() * W, (0.55 + rng.random() * 0.4) * H
        base = tint(base, (140, 100, 60), np.clip(stain((H, W), rng, cx, cy, 90 + rng.random() * 80), 0, 1) * 0.35)
    # Faint handwriting over the lower two thirds.
    (x0, y0, x1, y1), ink = handwriting(spec, rng, (110, 520, W - 110, H - 140))
    region = base[y0:y1, x0:x1]
    base[y0:y1, x0:x1] = tint(region, spec["hand"], ink * 0.28)
    img = Image.fromarray(np.clip(base, 0, 255).astype(np.uint8), "RGB").convert("RGBA")
    # Corner ornaments.
    c = corner_png(pack, spec["ink"], 380)
    m = 40
    img.alpha_composite(c, (m, m))
    img.alpha_composite(c.transpose(Image.FLIP_LEFT_RIGHT), (W - m - c.width, m))
    img.alpha_composite(c.transpose(Image.FLIP_TOP_BOTTOM), (m, H - m - c.height))
    img.alpha_composite(c.transpose(Image.ROTATE_180), (W - m - c.width, H - m - c.height))
    return img.convert("RGB")


def tape(seed):
    rng = np.random.default_rng(seed)
    w, h = 360, 110
    a = np.ones((h, w), np.float32) * 0.80
    a *= 0.88 + noise((h, w), 12, rng) * 0.2
    # Torn ends: a jagged alpha edge on the left and right.
    left = 10 + (np.cumsum(rng.normal(0, 1.4, h)) % 10)
    right = w - 10 - (np.cumsum(rng.normal(0, 1.4, h)) % 10)
    xx = np.arange(w)[None, :]
    a *= (xx > left[:, None]) * (xx < right[:, None])
    rgb = np.ones((h, w, 3), np.float32) * np.array((226, 212, 172), np.float32)
    rgb = tint(rgb, (196, 178, 136), noise((h, w), 20, rng) * 0.6)
    # Slightly darker along the long edges, where the tape lifts.
    edge = np.clip(1 - np.minimum(np.arange(h), h - 1 - np.arange(h)) / 10.0, 0, 1)[:, None] * np.ones((1, w))
    rgb = tint(rgb, (170, 150, 110), edge * 0.5)
    out = np.dstack([np.clip(rgb, 0, 255), np.clip(a * 255, 0, 255)]).astype(np.uint8)
    return Image.fromarray(out, "RGBA")


def main():
    os.makedirs(SVG, exist_ok=True)
    for i, (pack, spec) in enumerate(PACKS.items()):
        d = os.path.join(OUT, pack)
        os.makedirs(d, exist_ok=True)
        Image.fromarray(paper(spec, 100 + i).astype(np.uint8), "RGB").save(os.path.join(d, "paper.jpg"), quality=82, optimize=True)
        document(pack, spec, 200 + i).save(os.path.join(d, "document.jpg"), quality=82, optimize=True)
        print(pack)
    tape(7).save(os.path.join(OUT, "tape.png"), optimize=True)


if __name__ == "__main__":
    main()
