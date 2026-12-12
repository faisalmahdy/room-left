"""Draws Room Left's app icon: a vessel, a little over half full, on a dark tile.

Run from this folder with Pillow installed:  python make_icons.py
Writes icon.png, 128x128.png, 32x32.png and icon.ico.
"""

from PIL import Image, ImageDraw

TILE = (23, 25, 28, 255)
INK = (241, 242, 244, 255)
SCALE = 4  # draw large, then shrink, for smooth edges


def draw(size: int) -> Image.Image:
    s = size * SCALE
    u = s / 512  # the design is laid out on a 512 grid
    image = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    pen = ImageDraw.Draw(image)

    def box(x0, y0, x1, y1):
        return [round(x0 * u), round(y0 * u), round(x1 * u), round(y1 * u)]

    pen.rounded_rectangle(box(0, 0, 512, 512), radius=round(112 * u), fill=TILE)
    # The vessel wall, then the hollow inside it.
    pen.rounded_rectangle(box(148, 84, 364, 428), radius=round(56 * u), fill=INK)
    pen.rounded_rectangle(box(180, 116, 332, 396), radius=round(26 * u), fill=TILE)
    # What is left.
    pen.rounded_rectangle(box(208, 236, 304, 368), radius=round(12 * u), fill=INK)
    return image.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    draw(512).save("icon.png")
    draw(128).save("128x128.png")
    draw(32).save("32x32.png")
    sizes = [16, 24, 32, 48, 64, 256]
    frames = [draw(n) for n in sizes]
    frames[-1].save("icon.ico", format="ICO", append_images=frames[:-1], sizes=[(n, n) for n in sizes])
    print("wrote icon.png, 128x128.png, 32x32.png, icon.ico")
