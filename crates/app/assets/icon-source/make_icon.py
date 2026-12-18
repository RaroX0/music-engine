"""Draws the Spotify Rusty app icon: a brass gear around a rust valve wheel
with a play triangle, on a cut-corner iron plate. Writes PNG previews and a
multi-size .ico."""
import math, sys
from PIL import Image, ImageDraw, ImageFilter

S = 1024
out_dir = sys.argv[1]

BG = (23, 18, 14)
IRON = (42, 33, 26)
IRON_EDGE = (74, 61, 49)
BRASS = (184, 146, 74)
BRASS_DARK = (122, 92, 40)
BRASS_LIGHT = (232, 200, 130)
RUST = (200, 85, 43)
RUST_DARK = (130, 48, 22)
CREAM = (237, 227, 209)

def plate_poly(inset):
    # Cut corners, a little uneven like the app's plates.
    a, b = inset, S - inset
    c1, c2, c3, c4 = 150, 90, 170, 110
    return [(a + c1, a), (b - c2, a), (b, a + c2), (b, b - c3),
            (b - c3, b), (a + c4, b), (a, b - c4), (a, a + c1)]

def gear(cx, cy, r_out, r_in, teeth, phase=0.0):
    pts = []
    n = teeth * 4
    for i in range(n):
        ang = phase + 2 * math.pi * i / n
        r = r_out if (i % 4) in (1, 2) else r_in
        pts.append((cx + r * math.cos(ang), cy + r * math.sin(ang)))
    return pts

def draw(small):
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Plate with a darker rim.
    d.polygon(plate_poly(24), fill=IRON_EDGE)
    d.polygon(plate_poly(56), fill=IRON)
    # Soft furnace glow behind the gear.
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((222, 222, 802, 802), fill=(200, 85, 43, 120))
    img.alpha_composite(glow.filter(ImageFilter.GaussianBlur(70)))
    d = ImageDraw.Draw(img)
    cx = cy = S / 2
    teeth = 10 if small else 12
    # Gear: shadow, body, inner bevel.
    d.polygon(gear(cx + 10, cy + 14, 400, 330, teeth, 0.12), fill=(10, 8, 6))
    d.polygon(gear(cx, cy, 400, 330, teeth, 0.12), fill=BRASS)
    d.ellipse((cx - 320, cy - 320, cx + 320, cy + 320), fill=BRASS_DARK)
    d.ellipse((cx - 296, cy - 296, cx + 296, cy + 296), fill=BG)
    # Valve wheel: rim, spokes, hub.
    rim_w = 52 if small else 40
    d.ellipse((cx - 262, cy - 262, cx + 262, cy + 262), fill=RUST)
    d.ellipse((cx - 262 + rim_w, cy - 262 + rim_w, cx + 262 - rim_w, cy + 262 - rim_w), fill=BG)
    spokes = 4 if small else 6
    for i in range(spokes):
        ang = math.pi / 4 + 2 * math.pi * i / spokes
        x2, y2 = cx + 230 * math.cos(ang), cy + 230 * math.sin(ang)
        d.line((cx, cy, x2, y2), fill=RUST_DARK, width=34 if small else 26)
    d.ellipse((cx - 150, cy - 150, cx + 150, cy + 150), fill=BRASS)
    d.ellipse((cx - 124, cy - 124, cx + 124, cy + 124), fill=(32, 25, 19))
    # Play triangle, nudged right so it looks centred.
    t = 92
    ox = 18
    d.polygon([(cx - t * 0.62 + ox, cy - t), (cx - t * 0.62 + ox, cy + t), (cx + t * 0.95 + ox, cy)], fill=CREAM)
    # Rivets on the plate.
    if not small:
        for (x, y) in [(150, 120), (S - 120, 120), (120, S - 150), (S - 150, S - 120)]:
            d.ellipse((x - 18, y - 18, x + 18, y + 18), fill=BRASS_DARK)
            d.ellipse((x - 12, y - 14, x + 8, y + 6), fill=BRASS)
    return img

big = draw(False)
small = draw(True)
big.save(f"{out_dir}/icon-1024.png")
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = [(small if s <= 32 else big).resize((s, s), Image.LANCZOS) for s in sizes]
frames[-1].save(f"{out_dir}/app.ico", format="ICO", sizes=[(s, s) for s in sizes], append_images=frames[:-1])
# Preview sheet on the app background and on a light background.
sheet = Image.new("RGBA", (900, 300), (23, 18, 14, 255))
x = 10
for s, f in zip(sizes, frames):
    if s in (16, 24, 32, 48, 64, 128, 256):
        sheet.alpha_composite(f, (x, 10)); x += s + 14
light = Image.new("RGBA", (900, 300), (240, 240, 240, 255))
x = 10
for s, f in zip(sizes, frames):
    if s in (16, 24, 32, 48, 64, 128):
        light.alpha_composite(f, (x, 140)); x += s + 14
sheet.alpha_composite(light.crop((0, 140, 900, 300)), (0, 140))
sheet.save(f"{out_dir}/preview.png")
