"""Generates the installer's side artwork (one BMP per DPI step).

Run from anywhere:  python src-tauri/installer/make_art.py
The BMPs are committed; this script only exists so they can be regenerated.
"""
import math
import random
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
ICON = HERE.parent / "icons" / "icon.png"
W, H = 264, 460  # logical px (the installer window is 720x460)
STEPS = {"100": 1.0, "125": 1.25, "150": 1.5, "200": 2.0}

TOP = (14, 17, 34)
BOTTOM = (28, 36, 88)
ACCENT = (114, 137, 218)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def render(scale: float) -> Image.Image:
    ss = 3  # supersample, downscaled at the end for clean edges
    w, h = int(W * scale * ss), int(H * scale * ss)
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = (y / h) * 0.8 + (x / w) * 0.2
            px[x, y] = lerp(TOP, BOTTOM, t)

    # Soft glow behind the logo.
    glow = Image.new("RGB", (w, h), (0, 0, 0))
    gd = ImageDraw.Draw(glow)
    cx, cy = w // 2, int(h * 0.36)
    r = int(w * 0.62)
    gd.ellipse((cx - r, cy - r, cx + r, cy + r), fill=tuple(int(c * 0.55) for c in ACCENT))
    glow = glow.filter(ImageFilter.GaussianBlur(r * 0.55))
    img = Image.composite(Image.blend(img, glow, 0.0), img, Image.new("L", (w, h), 255))
    from PIL import ImageChops

    img = ImageChops.add(img, glow.point(lambda v: int(v * 0.6)))

    # Ice facets: translucent triangles, deterministic.
    rnd = random.Random(7)
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ld = ImageDraw.Draw(layer)
    for _ in range(14):
        x0, y0 = rnd.uniform(-0.1, 1.1) * w, rnd.uniform(0.45, 1.1) * h
        size = rnd.uniform(0.25, 0.7) * w
        ang = rnd.uniform(0, math.tau)
        pts = [
            (x0 + math.cos(ang + k * 2.1) * size * rnd.uniform(0.6, 1.0),
             y0 + math.sin(ang + k * 2.1) * size * rnd.uniform(0.6, 1.0))
            for k in range(3)
        ]
        a = rnd.randint(6, 18)
        ld.polygon(pts, fill=(200, 215, 255, a))
    img = Image.alpha_composite(img.convert("RGBA"), layer).convert("RGB")

    # Logo.
    logo = Image.open(ICON).convert("RGBA")
    ls = int(w * 0.40)
    logo = logo.resize((ls, ls), Image.LANCZOS)
    shadow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    sh = Image.new("RGBA", logo.size, (0, 0, 0, 120))
    shadow.paste(sh, (cx - ls // 2, cy - ls // 2 + int(ls * 0.06)), logo)
    shadow = shadow.filter(ImageFilter.GaussianBlur(ls * 0.06))
    base = Image.alpha_composite(img.convert("RGBA"), shadow)
    base.paste(logo, (cx - ls // 2, cy - ls // 2), logo)
    img = base.convert("RGB")

    # Wordmark.
    d = ImageDraw.Draw(img)
    f1 = ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf", int(26 * scale * ss))
    f2 = ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", int(12.5 * scale * ss))
    ty = int(h * 0.36) + ls // 2 + int(28 * scale * ss)
    for text, font, fill, gap in (
        ("Glacier Launcher", f1, (240, 243, 252), 0),
        ("Bedrock and Java, in one place", f2, (150, 160, 200), int(8 * scale * ss)),
    ):
        tw = d.textlength(text, font=font)
        d.text(((w - tw) / 2, ty + gap), text, font=font, fill=fill)
        ty += int(font.size * 1.25) + gap

    # Hairline on the right edge separates art from content.
    d.rectangle((w - ss, 0, w, h), fill=(34, 40, 78))
    return img.resize((int(W * scale), int(H * scale)), Image.LANCZOS)


for key, s in STEPS.items():
    render(s).save(HERE / f"art_{key}.bmp", "BMP")
    print("wrote", f"art_{key}.bmp")
