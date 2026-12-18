"""Draws the app icon (packaging/icon.ico). Run again only if you want to change it."""
import os
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
S = 256
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((8, 8, S - 8, S - 8), radius=48, fill=(24, 95, 165, 255))

white = (255, 255, 255, 255)
blue = (24, 95, 165, 255)
cell = 22
x0 = y0 = 40


def finder(cx, cy):
    d.rectangle((cx, cy, cx + 3 * cell + 10, cy + 3 * cell + 10), fill=white)
    d.rectangle((cx + 12, cy + 12, cx + 3 * cell - 2, cy + 3 * cell - 2), fill=blue)
    d.rectangle((cx + 24, cy + 24, cx + 3 * cell - 14, cy + 3 * cell - 14), fill=white)


finder(x0, y0)
finder(S - x0 - 3 * cell - 10, y0)
finder(x0, S - y0 - 3 * cell - 10)
for (cx, cy) in [(5, 5), (6, 6), (5, 7), (7, 5), (7, 7), (6, 8), (8, 6), (8, 8)]:
    d.rectangle((x0 + cx * cell - 34, y0 + cy * cell - 34, x0 + cx * cell - 34 + cell - 2,
                 y0 + cy * cell - 34 + cell - 2), fill=white)

img.save(os.path.join(HERE, "icon.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
img.save(os.path.join(HERE, "icon.png"))
print("wrote icon.ico")
