"""Render assets/navo.ico and assets/navo.png from the logo geometry.

Run: uv run --with pillow python tools/make_icon.py
Geometry matches assets/logo.svg (256-unit canvas).
"""

from pathlib import Path

from PIL import Image, ImageDraw

BG = (11, 13, 18, 255)
EDGE = (255, 255, 255, 20)
ACCENT = (110, 131, 255, 255)
SS = 8  # supersampling factor


def render(size: int) -> Image.Image:
    s = 256 * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    k = SS
    d.rounded_rectangle([0, 0, s - 1, s - 1], radius=58 * k, fill=BG, outline=EDGE, width=max(1, k))
    w = 26 * k
    r = w // 2
    # left stem 86,116 -> 86,178 ; right stem 170,116 -> 170,178 ; arch centre 128,116 radius 42
    for x in (86, 170):
        d.line([(x * k, 116 * k), (x * k, 178 * k)], fill=ACCENT, width=w)
        d.ellipse([x * k - r, 178 * k - r, x * k + r, 178 * k + r], fill=ACCENT)
    cx, cy, rad = 128 * k, 116 * k, 42 * k
    d.arc([cx - rad - r, cy - rad - r, cx + rad + r, cy + rad + r], 180, 360, fill=ACCENT, width=w)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    out = Path(__file__).resolve().parent.parent / "assets"
    out.mkdir(exist_ok=True)
    big = render(256)
    big.save(out / "navo.png")
    big.save(out / "navo.ico", sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48), (64, 64), (128, 128), (256, 256)])
    render(1024).save(out / "navo-1024.png")
    print("wrote", out / "navo.ico")


if __name__ == "__main__":
    main()
