"""Generates the Emulsion logo files in assets/logo/ (SVG, PNG, ICO).

    python assets/make_logo.py

SVGs need only fontTools. PNG and ICO also need Pillow and Playwright (Chromium).
The mark is a droplet (an emulsion is a liquid) filled with halftone dots that
grow from tiny to large, like grain.
"""
import pathlib, io
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

OUT = pathlib.Path(__file__).parent / "logo"
FONT = "/usr/share/fonts/opentype/inter/InterDisplay-SemiBold.otf"

DARK = dict(bg="#0B0F13", edge="#232A32", d1="#A6E8F0", d2="#55B7C4", text="#E7EBEF")
LIGHT = dict(bg="#EEF2F5", edge="#D3D9DF", d1="#2AA0AD", d2="#0A6874", text="#10161C")

DROP = "M128 36 C128 36 66 108 66 156 A62 62 0 0 0 190 156 C190 108 128 36 128 36Z"

def drop(c, uid, small=False):
    """The halftone drop, in 256 x 256 coordinates."""
    p, r0, r1 = (17, 2.0, 7.2) if small else (9, 0.7, 4.6)
    dots = []
    for j in range(-1, int(230 / p) + 1):
        for i in range(-1, int(256 / p) + 1):
            x = i * p + (p / 2 if j % 2 else 0)
            y = j * p + (6 if small else 0)
            t = min(1, max(0, (y - 40) / 170))
            dots.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r0 + (r1 - r0) * t ** 1.2:.2f}"/>')
    return (f'<defs><clipPath id="c{uid}"><path d="{DROP}"/></clipPath>'
            f'<linearGradient id="g{uid}" gradientUnits="userSpaceOnUse" x1="0" y1="36" x2="0" y2="218">'
            f'<stop offset="0" stop-color="{c["d1"]}"/><stop offset="1" stop-color="{c["d2"]}"/></linearGradient></defs>'
            f'<g clip-path="url(#c{uid})" fill="url(#g{uid})">{"".join(dots)}</g>')

def tile(c, variant="full"):
    """variant: full, small (32-48 px: bigger drop, coarse dots) or tiny (16-24 px: solid drop)."""
    body = drop(c, "t", variant == "small")
    scale = {"full": 1.0, "small": 1.22, "tiny": 1.4}[variant]
    if variant == "tiny":
        body = (f'<defs><linearGradient id="gt" gradientUnits="userSpaceOnUse" x1="0" y1="36" x2="0" y2="218">'
                f'<stop offset="0" stop-color="{c["d1"]}"/><stop offset="1" stop-color="{c["d2"]}"/></linearGradient></defs>'
                f'<path d="{DROP}" fill="url(#gt)"/>')
    g = f'<g transform="translate(128 127) scale({scale}) translate(-128 -127)">{body}</g>'
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">'
            f'<rect x="4" y="4" width="248" height="248" rx="{58 if variant != "tiny" else 64}" fill="{c["bg"]}" stroke="{c["edge"]}" stroke-width="2"/>'
            f'{g}</svg>\n')

def mark(c):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="56 28 144 198" width="144" height="198">'
            f'{drop(c, "m")}</svg>\n')

def word(text, size):
    f = TTFont(FONT); gs = f.getGlyphSet(); cm = f.getBestCmap(); u = f["head"].unitsPerEm
    sc = size / u; x = 0; parts = []
    for ch in text:
        n = cm[ord(ch)]; pen = SVGPathPen(gs)
        gs[n].draw(TransformPen(pen, (sc, 0, 0, -sc, x, 0))); parts.append(pen.getCommands()); x += gs[n].width * sc
    return " ".join(parts), x

def lockup(c):
    h = 120                      # drop height in the lockup
    s = h / 182                  # drop is 182 units tall (y 36..218)
    w_drop = 124 * s             # and 124 wide (x 66..190)
    size = 70
    d, w = word("emulsion", size)
    gap = 26
    W = w_drop + gap + w
    ty = h / 2 + size * 0.727 / 2 - size * 0.0   # baseline so x-height block is centred
    # lowercase has no caps: centre on the x-height instead
    xh = size * 0.546
    ty = h / 2 + xh / 2
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:.0f} {h}" width="{W:.0f}" height="{h}">'
            f'<g transform="translate({-66*s:.2f} {-36*s:.2f}) scale({s:.4f})">{drop(c, "l")}</g>'
            f'<path transform="translate({w_drop+gap:.1f} {ty:.1f})" fill="{c["text"]}" d="{d}"/></svg>\n')

def write_svgs():
    OUT.mkdir(exist_ok=True)
    for name, c in (("dark", DARK), ("light", LIGHT)):
        (OUT / f"emulsion-icon-{name}.svg").write_text(tile(c))
        (OUT / f"emulsion-mark-{name}.svg").write_text(mark(c))
        (OUT / f"emulsion-logo-{name}.svg").write_text(lockup(c))
    (OUT / "_small.svg").write_text(tile(DARK, "small"))
    (OUT / "_tiny.svg").write_text(tile(DARK, "tiny"))

def render():
    from playwright.sync_api import sync_playwright
    from PIL import Image
    def shot(pw_page, svg, w, h, bg=None):
        svg = svg.replace('width="', 'data-w="', 1).replace('height="', 'data-h="', 1)
        pw_page.set_viewport_size({"width": w, "height": h})
        pw_page.set_content(f'<body style="margin:0;background:{bg or "transparent"}"><div style="width:{w}px;height:{h}px">{svg}</div>'
                            f'<style>svg{{width:100%;height:100%;display:block}}</style></body>')
        return pw_page.screenshot(omit_background=bg is None)
    with sync_playwright() as pw:
        b = pw.chromium.launch(); page = b.new_page()
        for name in ("dark", "light"):
            for kind, wh in (("icon", (512, 512)), ("mark", (288, 396)), ("logo", None)):
                w, h = wh if wh else (None, None)
                svg = (OUT / f"emulsion-{kind}-{name}.svg").read_text()
                if w is None:
                    import re
                    vw, vh = map(float, re.search(r'viewBox="0 0 (\d+) (\d+)"', svg).groups()); w, h = int(vw * 4), int(vh * 4)
                (OUT / f"emulsion-{kind}-{name}.png").write_bytes(shot(page, svg, w, h))
        frames = []
        sizes = [16, 24, 32, 48, 64, 128, 256]
        for s in sizes:
            svg = (OUT / ("_tiny.svg" if s <= 32 else "_small.svg" if s <= 48 else "emulsion-icon-dark.svg")).read_text()
            frames.append(Image.open(io.BytesIO(shot(page, svg, s, s))).convert("RGBA"))
        b.close()
    frames[-1].save(OUT / "emulsion.ico", format="ICO", sizes=[(s, s) for s in sizes], append_images=frames[:-1])

if __name__ == "__main__":
    write_svgs()
    render()
    print("done")
