#!/usr/bin/env python3
"""Chapter theme art: original line art for the chapter theme packs (src/chapters.rs).

Writes tools/chapters/svg/<pack>-<piece>.svg and renders them with rsvg-convert to
assets/chapters/<pack>/<piece>.png (transparent background):

  emblem    400x400  the pack's emblem (chapter openers, even-page running head)
  flourish  600x80   rule + ornament, drawn for the RIGHT of a centred text (the left one is mirrored at run time)
  band      600x60   page-number band, drawn for the RIGHT of the number (mirrored for the left)

Run: python3 tools/chapters/make_art.py   (needs rsvg-convert)
"""
import math
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SVG_DIR = os.path.join(HERE, "svg")
OUT_DIR = os.path.join(ROOT, "assets", "chapters")
LIGHT = "#FFFDF8"


def svg(w, h, body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">\n{body}\n</svg>\n'


def pol(cx, cy, r, deg):
    a = math.radians(deg - 90)  # 0 deg = up
    return cx + r * math.cos(a), cy + r * math.sin(a)


def pts(ps):
    return " ".join(f"{x:.2f},{y:.2f}" for x, y in ps)


# ---------------------------------------------------------------- Explorer's Journal


def compass(ink):
    c = 200
    out = [f'<g fill="none" stroke="{ink}" stroke-linejoin="round">']
    out.append(f'<circle cx="{c}" cy="{c}" r="168" stroke-width="7"/>')
    out.append(f'<circle cx="{c}" cy="{c}" r="156" stroke-width="2"/>')
    out.append(f'<circle cx="{c}" cy="{c}" r="96" stroke-width="2" stroke-dasharray="3 7"/>')
    for i in range(72):
        deg = i * 5
        r2 = 144 if i % 18 == 0 else (148 if i % 2 == 0 else 151)
        x1, y1 = pol(c, c, 156, deg)
        x2, y2 = pol(c, c, r2, deg)
        out.append(f'<line x1="{x1:.2f}" y1="{y1:.2f}" x2="{x2:.2f}" y2="{y2:.2f}" stroke-width="{3 if i % 18 == 0 else 1.6}"/>')
    out.append("</g>")

    def point(deg, length, side):
        tip = pol(c, c, length, deg)
        l = pol(c, c, side, deg - 45)
        r = pol(c, c, side, deg + 45)
        return (f'<polygon points="{pts([(c, c), tip, l])}" fill="{ink}" stroke="{ink}" stroke-width="2.5" stroke-linejoin="round"/>'
                f'<polygon points="{pts([(c, c), tip, r])}" fill="{LIGHT}" stroke="{ink}" stroke-width="2.5" stroke-linejoin="round"/>')

    for d in (45, 135, 225, 315):
        out.append(point(d, 118, 24))
    for d in (0, 90, 180, 270):
        out.append(point(d, 192, 34))
    out.append(f'<circle cx="{c}" cy="{c}" r="13" fill="{LIGHT}" stroke="{ink}" stroke-width="3"/>')
    out.append(f'<circle cx="{c}" cy="{c}" r="5" fill="{ink}"/>')
    return svg(400, 400, "\n".join(out))


def scroll_flourish(ink, w=600, h=80):
    """A scroll curl and a lozenge next to the text, then a fine rule ending in a dot."""
    y = h / 2
    o = [f'<g fill="none" stroke="{ink}" stroke-linecap="round" stroke-linejoin="round">']
    # S-scroll: a loop curling up, then down into the rule.
    o.append(f'<path d="M 10 {y} C 10 {y-22}, 46 {y-26}, 52 {y-8} C 56 {y+6}, 40 {y+12}, 34 {y+2} '
             f'M 52 {y-8} C 62 {y+22}, 96 {y+20}, 104 {y} C 110 {y-14}, 132 {y-14}, 140 {y}" stroke-width="4.5"/>')
    o.append(f'<path d="M 140 {y} L {w-30} {y}" stroke-width="3"/>')
    o.append(f'<path d="M 170 {y-5} L {w-80} {y-5}" stroke-width="1.2"/>')
    o.append("</g>")
    o.append(f'<polygon points="{pts([(150, y), (160, y-9), (170, y), (160, y+9)])}" fill="{ink}"/>')
    o.append(f'<circle cx="{w-22}" cy="{y}" r="6" fill="{ink}"/>')
    return svg(w, h, "\n".join(o))


def scroll_band(ink):
    return scroll_flourish(ink, 600, 60)


# ---------------------------------------------------------------- Clockwork


def gear_path(cx, cy, teeth, r_out, r_in, frac=0.45):
    ps = []
    step = 360 / teeth
    for i in range(teeth):
        a = i * step
        t = step * frac / 2
        ps += [pol(cx, cy, r_in, a - step / 2 + 2), pol(cx, cy, r_out, a - t), pol(cx, cy, r_out, a + t), pol(cx, cy, r_in, a + step / 2 - 2)]
    return "M " + " L ".join(f"{x:.2f} {y:.2f}" for x, y in ps) + " Z"


def clock_gear(ink, brass):
    c = 200
    o = [f'<path d="{gear_path(c, c, 18, 192, 168)}" fill="{brass}" stroke="{ink}" stroke-width="4" stroke-linejoin="round"/>']
    o.append(f'<circle cx="{c}" cy="{c}" r="150" fill="{LIGHT}" stroke="{ink}" stroke-width="5"/>')
    o.append(f'<circle cx="{c}" cy="{c}" r="138" fill="none" stroke="{ink}" stroke-width="1.8"/>')
    for i in range(60):
        x1, y1 = pol(c, c, 138, i * 6)
        x2, y2 = pol(c, c, 122 if i % 5 == 0 else 131, i * 6)
        o.append(f'<line x1="{x1:.2f}" y1="{y1:.2f}" x2="{x2:.2f}" y2="{y2:.2f}" stroke="{ink}" stroke-width="{5 if i % 5 == 0 else 1.6}"/>')
    # Hour markers: small lozenges at the quarters.
    for d in (0, 90, 180, 270):
        x, y = pol(c, c, 104, d)
        o.append(f'<polygon points="{pts([(x, y-8), (x+6, y), (x, y+8), (x-6, y)])}" fill="{ink}" transform="rotate({d} {x:.2f} {y:.2f})"/>')
    # Inner train of small gears.
    o.append(f'<path d="{gear_path(c - 38, c + 34, 10, 34, 26)}" fill="none" stroke="{brass}" stroke-width="3"/>')
    o.append(f'<path d="{gear_path(c + 40, c + 40, 8, 24, 17)}" fill="none" stroke="{brass}" stroke-width="3"/>')
    # Hands at ten past ten.
    hx, hy = pol(c, c, 66, 300)
    mx, my = pol(c, c, 100, 60)
    o.append(f'<line x1="{c}" y1="{c}" x2="{hx:.2f}" y2="{hy:.2f}" stroke="{ink}" stroke-width="9" stroke-linecap="round"/>')
    o.append(f'<line x1="{c}" y1="{c}" x2="{mx:.2f}" y2="{my:.2f}" stroke="{ink}" stroke-width="5" stroke-linecap="round"/>')
    o.append(f'<circle cx="{c}" cy="{c}" r="11" fill="{brass}" stroke="{ink}" stroke-width="3"/>')
    return svg(400, 400, "\n".join(o))


def cog_flourish(ink, brass):
    w, h = 600, 80
    y = h / 2
    o = [f'<path d="{gear_path(30, y, 10, 26, 19)}" fill="{brass}" stroke="{ink}" stroke-width="2.5" stroke-linejoin="round"/>']
    o.append(f'<circle cx="30" cy="{y}" r="7" fill="{LIGHT}" stroke="{ink}" stroke-width="2.5"/>')
    o.append(f'<line x1="58" y1="{y}" x2="{w-24}" y2="{y}" stroke="{ink}" stroke-width="3" stroke-linecap="round"/>')
    o.append(f'<line x1="80" y1="{y+7}" x2="{w-90}" y2="{y+7}" stroke="{ink}" stroke-width="1.2"/>')
    o.append(f'<circle cx="{w-16}" cy="{y}" r="8" fill="none" stroke="{ink}" stroke-width="3"/>')
    return svg(w, h, "\n".join(o))


def hatched_band(ink):
    """A hatched band; its left end is the right half of the number's cartouche."""
    w, h = 600, 60
    top, bot = 12, 48
    o = [f'<defs><clipPath id="b"><rect x="40" y="{top}" width="{w-44}" height="{bot-top}"/></clipPath></defs>']
    o.append(f'<g clip-path="url(#b)" stroke="{ink}" stroke-width="2.2">')
    for x in range(20, w + 40, 9):
        o.append(f'<line x1="{x}" y1="{bot}" x2="{x+36}" y2="{top}"/>')
    o.append("</g>")
    o.append(f'<rect x="40" y="{top}" width="{w-44}" height="{bot-top}" fill="none" stroke="{ink}" stroke-width="3"/>')
    o.append(f'<rect x="46" y="{top+6}" width="{w-56}" height="{bot-top-12}" fill="{LIGHT}" fill-opacity="0" stroke="{ink}" stroke-width="1"/>')
    # Cartouche half: a ")" bracket around the number, joined to the band.
    o.append(f'<path d="M 4 4 C 34 10, 34 50, 4 56" fill="none" stroke="{ink}" stroke-width="3.5" stroke-linecap="round"/>')
    o.append(f'<line x1="22" y1="{h/2}" x2="40" y2="{h/2}" stroke="{ink}" stroke-width="3"/>')
    return svg(w, h, "\n".join(o))


# ---------------------------------------------------------------- Seafarer


def ship_wheel(ink):
    c = 200
    o = [f'<g stroke="{ink}" stroke-linecap="round" stroke-linejoin="round">']
    for i in range(8):
        d = i * 45 + 22.5
        x1, y1 = pol(c, c, 34, d)
        x2, y2 = pol(c, c, 150, d)
        o.append(f'<line x1="{x1:.2f}" y1="{y1:.2f}" x2="{x2:.2f}" y2="{y2:.2f}" stroke-width="11"/>')
        # Handle: a turned grip beyond the rim.
        hx, hy = pol(c, c, 172, d)
        o.append(f'<line x1="{x2:.2f}" y1="{y2:.2f}" x2="{hx:.2f}" y2="{hy:.2f}" stroke-width="15"/>')
        ex, ey = pol(c, c, 186, d)
        o.append(f'<circle cx="{ex:.2f}" cy="{ey:.2f}" r="10" fill="{ink}" stroke-width="2"/>')
    o.append("</g>")
    o.append(f'<circle cx="{c}" cy="{c}" r="128" fill="none" stroke="{ink}" stroke-width="22"/>')
    o.append(f'<circle cx="{c}" cy="{c}" r="128" fill="none" stroke="{LIGHT}" stroke-width="4" stroke-dasharray="14 10"/>')
    o.append(f'<circle cx="{c}" cy="{c}" r="44" fill="{LIGHT}" stroke="{ink}" stroke-width="8"/>')
    # A small anchor in the hub.
    o.append(f'<g fill="none" stroke="{ink}" stroke-width="5" stroke-linecap="round">'
             f'<circle cx="{c}" cy="{c-24}" r="6"/>'
             f'<line x1="{c}" y1="{c-18}" x2="{c}" y2="{c+26}"/>'
             f'<line x1="{c-14}" y1="{c-8}" x2="{c+14}" y2="{c-8}"/>'
             f'<path d="M {c-24} {c+8} C {c-22} {c+26}, {c-8} {c+28}, {c} {c+28} C {c+8} {c+28}, {c+22} {c+26}, {c+24} {c+8}"/>'
             '</g>')
    return svg(400, 400, "\n".join(o))


def rope(ink, x0, x1, y, th=14):
    """Twisted rope between x0 and x1: slanted strands between two outlines."""
    o = [f'<line x1="{x0}" y1="{y-th/2}" x2="{x1}" y2="{y-th/2}" stroke="{ink}" stroke-width="2"/>',
         f'<line x1="{x0}" y1="{y+th/2}" x2="{x1}" y2="{y+th/2}" stroke="{ink}" stroke-width="2"/>']
    x = x0
    while x + th * 0.7 <= x1:
        o.append(f'<path d="M {x:.1f} {y+th/2} C {x+th*0.15:.1f} {y-th*0.1:.1f}, {x+th*0.45:.1f} {y-th*0.45:.1f}, {x+th*0.7:.1f} {y-th/2}" '
                 f'fill="none" stroke="{ink}" stroke-width="2.4"/>')
        x += th * 0.55
    return "\n".join(o)


def rope_flourish(ink):
    w, h = 600, 80
    y = h / 2
    o = [f'<g fill="none" stroke="{ink}" stroke-width="4" stroke-linecap="round">'
         f'<ellipse cx="30" cy="{y}" rx="20" ry="14"/>'
         f'<path d="M 44 {y-8} C 60 {y-20}, 70 {y+20}, 86 {y}"/></g>']
    o.append(rope(ink, 86, w - 40, y))
    o.append(f'<path d="M {w-40} {y-7} L {w-14} {y} L {w-40} {y+7}" fill="none" stroke="{ink}" stroke-width="3" stroke-linejoin="round"/>')
    return svg(w, h, "\n".join(o))


def wave_band(ink):
    w, h = 600, 60
    o = []
    for y0 in (16, 44):
        o.append(f'<line x1="18" y1="{y0-7}" x2="{w-6}" y2="{y0-7}" stroke="{ink}" stroke-width="1.6"/>')
        o.append(f'<line x1="18" y1="{y0+7}" x2="{w-6}" y2="{y0+7}" stroke="{ink}" stroke-width="1.6"/>')
        d = f"M 18 {y0}"
        x = 18
        while x < w - 18:
            d += f" q 6 -9 12 0 t 12 0"
            x += 24
        o.append(f'<path d="{d}" fill="none" stroke="{ink}" stroke-width="2.6"/>')
    o.append(f'<circle cx="8" cy="30" r="5" fill="{ink}"/>')
    return svg(w, h, "\n".join(o))


# ---------------------------------------------------------------- Keys & Doors


def key_arch(ink, accent):
    o = [f'<g fill="none" stroke="{ink}" stroke-linejoin="round" stroke-linecap="round">']
    # The doorway: a double round arch on two posts, with a sill.
    o.append(f'<path d="M 70 380 L 70 170 A 130 130 0 0 1 330 170 L 330 380" stroke-width="8"/>')
    o.append(f'<path d="M 88 380 L 88 172 A 112 112 0 0 1 312 172 L 312 380" stroke-width="2.5"/>')
    o.append(f'<line x1="48" y1="384" x2="352" y2="384" stroke-width="8"/>')
    # Keystone.
    o.append(f'<polygon points="186,30 214,30 220,62 180,62" fill="{accent}" stroke-width="3"/>')
    o.append("</g>")
    # The key, upright: a trefoil bow, a collar, the shaft and a notched bit.
    k = [f'<g fill="none" stroke="{ink}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round">']
    for cx, cy in ((200, 104), (174, 138), (226, 138)):
        k.append(f'<circle cx="{cx}" cy="{cy}" r="24"/>')
    k.append(f'<circle cx="200" cy="130" r="9" fill="{ink}"/>')
    k.append('<line x1="186" y1="174" x2="214" y2="174"/>')
    k.append('<line x1="190" y1="186" x2="210" y2="186"/>')
    k.append('<line x1="200" y1="174" x2="200" y2="330"/>')
    k.append('<path d="M 200 288 L 236 288 L 236 300 L 224 300 L 224 312 L 236 312 L 236 330 L 200 330"/>')
    k.append("</g>")
    # Vines along the posts.
    v = [f'<g fill="{accent}" stroke="{ink}" stroke-width="2">']
    for y in (230, 290, 350):
        for side, sx in ((-1, 70), (1, 330)):
            v.append(f'<path d="M {sx} {y} q {side*22} -10 {side*30} -30 q {-side*22} 4 {-side*30} 30 z"/>')
    v.append("</g>")
    return svg(400, 400, "\n".join(o + k + v))


def vine_flourish(ink, accent):
    w, h = 600, 80
    y = h / 2
    o = [f'<g fill="none" stroke="{ink}" stroke-linecap="round">'
         f'<path d="M 14 {y} C 14 {y-20}, 44 {y-20}, 44 {y-4} C 44 {y+8}, 30 {y+8}, 30 {y-2}" stroke-width="3.5"/>'
         f'<path d="M 44 {y-4} C 52 {y+14}, 76 {y+14}, 90 {y}" stroke-width="3.5"/>'
         f'<line x1="90" y1="{y}" x2="{w-30}" y2="{y}" stroke-width="3"/></g>']
    o.append(f'<g fill="{accent}" stroke="{ink}" stroke-width="2">'
             f'<path d="M 70 {y+8} q 12 14 30 14 q -10 -14 -30 -14 z"/>'
             f'<path d="M 104 {y} q 14 -16 34 -14 q -12 14 -34 14 z"/></g>')
    # Keyhole terminal.
    o.append(f'<circle cx="{w-18}" cy="{y-4}" r="7" fill="{ink}"/><polygon points="{pts([(w-22, y), (w-14, y), (w-11, y+12), (w-25, y+12)])}" fill="{ink}"/>')
    return svg(w, h, "\n".join(o))


def lozenge_band(ink, accent):
    w, h = 600, 60
    o = [f'<line x1="20" y1="18" x2="{w-6}" y2="18" stroke="{ink}" stroke-width="2"/>',
         f'<line x1="20" y1="42" x2="{w-6}" y2="42" stroke="{ink}" stroke-width="2"/>']
    x = 32
    i = 0
    while x < w - 16:
        fill = accent if i % 2 == 0 else LIGHT
        o.append(f'<polygon points="{pts([(x-9, 30), (x, 21), (x+9, 30), (x, 39)])}" fill="{fill}" stroke="{ink}" stroke-width="1.8"/>')
        x += 24
        i += 1
    o.append(f'<circle cx="8" cy="30" r="5" fill="{ink}"/>')
    return svg(w, h, "\n".join(o))


PACKS = {
    "explorer": {"emblem": lambda: compass("#4A3520"), "flourish": lambda: scroll_flourish("#4A3520"), "band": lambda: scroll_band("#4A3520")},
    "clockwork": {"emblem": lambda: clock_gear("#3A352D", "#B08D4A"), "flourish": lambda: cog_flourish("#3A352D", "#B08D4A"), "band": lambda: hatched_band("#3A352D")},
    "seafarer": {"emblem": lambda: ship_wheel("#1E3448"), "flourish": lambda: rope_flourish("#1E3448"), "band": lambda: wave_band("#1E3448")},
    "keys": {"emblem": lambda: key_arch("#3B2320", "#9C7A4E"), "flourish": lambda: vine_flourish("#3B2320", "#9C7A4E"), "band": lambda: lozenge_band("#3B2320", "#9C7A4E")},
}
# Pixel width of each piece (print quality at its usual size: emblem ~1.4", flourish ~1.4", band ~1.8").
PIXELS = {"emblem": 600, "flourish": 900, "band": 900}


def main():
    os.makedirs(SVG_DIR, exist_ok=True)
    for pack, pieces in PACKS.items():
        os.makedirs(os.path.join(OUT_DIR, pack), exist_ok=True)
        for piece, make in pieces.items():
            src = os.path.join(SVG_DIR, f"{pack}-{piece}.svg")
            with open(src, "w") as f:
                f.write(make())
            dst = os.path.join(OUT_DIR, pack, f"{piece}.png")
            subprocess.run(["rsvg-convert", "-w", str(PIXELS[piece]), "-o", dst, src], check=True)
            print(dst)


if __name__ == "__main__":
    main()
