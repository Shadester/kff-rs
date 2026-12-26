#!/usr/bin/env python3
"""Draws the icon and the social preview of the web page, in the colours of the C64:
web/favicon.svg, web/apple-touch-icon.png and web/social.png. Needs only Python."""
import pathlib, re, struct, zlib

WEB = pathlib.Path(__file__).parent.parent / "web"
FONT = pathlib.Path(__file__).parent.parent / "crates/kff-cli/src/font.rs"
PALETTE = ["000000", "ffffff", "883932", "67b6bd", "8b3f96", "55a049", "40318d", "bfce72",
           "8b5429", "574200", "b86962", "505050", "787878", "94e089", "7869c4", "9f9f9f"]
(BLACK, WHITE, RED, CYAN, PURPLE, GREEN, BLUE, YELLOW,
 ORANGE, BROWN, PINK, DARK, GREY, LIME, LIGHT, SILVER) = range(16)

def canvas(w, h, colour): return [[colour] * w for _ in range(h)]
def dot(c, x, y, colour):
    if 0 <= y < len(c) and 0 <= x < len(c[0]): c[y][x] = colour
def rect(c, x, y, w, h, colour):
    for j in range(h):
        for i in range(w): dot(c, x + i, y + j, colour)
def polygon(c, points, colour):
    xs, ys = zip(*points)
    for y in range(int(min(ys)), int(max(ys)) + 1):
        for x in range(int(min(xs)), int(max(xs)) + 1):
            inside = False
            for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
                if (ay > y + .5) != (by > y + .5) and x + .5 < (bx - ax) * (y + .5 - ay) / (by - ay) + ax:
                    inside = not inside
            if inside: dot(c, x, y, colour)
def limb(c, points, r1, r2, colour):
    """A line of round dots, which gets thinner from r1 to r2."""
    parts = list(zip(points, points[1:]))
    for n, ((ax, ay), (bx, by)) in enumerate(parts):
        for s in range(61):
            t = s / 60
            r = r1 + (r2 - r1) * (n + t) / len(parts)
            px, py = ax + (bx - ax) * t, ay + (by - ay) * t
            for y in range(int(py - r) - 1, int(py + r) + 2):
                for x in range(int(px - r) - 1, int(px + r) + 2):
                    if (x + .5 - px) ** 2 + (y + .5 - py) ** 2 <= r * r: dot(c, x, y, colour)

def png(c, scale, path):
    rgb = [bytes.fromhex(p) for p in PALETTE]
    rows = b"".join((b"\0" + b"".join(rgb[p] * scale for p in row)) * scale for row in c)
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    size = struct.pack(">IIBBBBB", len(c[0]) * scale, len(c) * scale, 8, 2, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", size) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))

def svg(c, path):
    out = []
    for y, row in enumerate(c):
        x = 0
        while x < len(row):
            n = x
            while n < len(row) and row[n] == row[x]: n += 1
            if row[x] != BLUE: out.append(f'<path fill="#{PALETTE[row[x]]}" d="M{x} {y}h{n - x}v1H{x}z"/>')
            x = n
    path.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {len(c[0])} {len(c)}" shape-rendering="crispEdges">'
                    f'<rect width="{len(c[0])}" height="{len(c)}" rx="3" fill="#{PALETTE[BLUE]}"/>' + "".join(out) + "</svg>\n")

BOLT = """
.......#######..
......#wwwww#...
.....#wwwww#....
.....#wwww#.....
....#wwww#......
...#wwwww####...
...#yyyyyyyy#...
...####yyyy#....
......#yyy#.....
.....#yyy#......
.....#yyy####...
....#yyyyyyy#...
....###yyy##....
.....#yy##......
.....#y#........
.....##.........
""".split()
def icon():
    c = canvas(16, 16, BLUE)
    for y, row in enumerate(BOLT):
        for x, p in enumerate(row):
            if p != ".": c[y][x] = {"#": BLACK, "w": WHITE, "y": YELLOW}[p]
    return c

LETTERS = {
    "K": "##...## ##..### ##.###. #####.. ##.###. ##..### ##...##",
    "F": "####### ####### ##..... #####.. ##..... ##..... ##.....",
    "-": "....... ....... ....... .#####. .#####. ....... .......",
    "R": "######. ####### ##...## ####### ######. ##..### ##...##",
    "S": ".###### ####### ##..... ####### .....## ####### ######.",
}
BARS = [RED, ORANGE, PINK, YELLOW, WHITE, WHITE, YELLOW, LIME, CYAN, LIGHT]
def title(c, x, y, word, size=3):
    for shadow in (True, False):
        for n, letter in enumerate(word):
            for j, row in enumerate(LETTERS[letter].split()):
                for i, p in enumerate(row):
                    if p != "#": continue
                    for k in range(size):
                        at = j * size + k
                        colour = BLACK if shadow else BARS[at * len(BARS) // (7 * size)]
                        d = 2 if shadow else 0
                        rect(c, x + n * 8 * size + i * size + d, y + at + d, size, 1, colour)

def write(c, x, y, text, colour):
    """In the public domain 5x8 font of the terminal."""
    table = FONT.read_text().split("const MEDIUM_ASCII: [u64; 95] = [")[1].split("]")[0]
    glyphs = [int(v, 16) for v in re.findall(r"0x[0-9a-f]+", table)]
    for n, letter in enumerate(text):
        bits = glyphs[ord(letter) - 32]
        for j in range(8):
            for i in range(5):
                if bits >> (39 - 5 * j - i) & 1: dot(c, x + 5 * n + i, y + j, colour)

def fighter(c, x, y):
    """A flying kick. x, y is the hip."""
    at = lambda *points: [(x + a, y + b) for a, b in points]
    def both(points, r1, r2, colour):
        limb(c, at(*points), r1 + 1, r2 + 1, BLACK)
        limb(c, at(*points), r1, r2, colour)
    for tail in ([(-17, -29), (-24, -32), (-31, -29), (-38, -32)], [(-17, -28), (-25, -27), (-33, -24)]):
        limb(c, at(*tail), 1.6, 1, RED)
    both([(-12, -17), (-22, -11), (-29, -17)], 3.6, 3, SILVER)      # far arm
    both([(-29, -17), (-31, -19)], 2.6, 2.6, PINK)
    both([(0, 1), (13, 7), (1, 14)], 5, 3.4, SILVER)                # bent leg
    both([(1, 14), (-3, 13)], 2.4, 2, PINK)
    both([(-1, 0), (31, -7)], 5.4, 3.6, WHITE)                      # the kick
    limb(c, at((2, 4), (30, -4)), 1, .8, SILVER)
    both([(34, -8), (37, -11)], 2.8, 2.6, PINK)
    both([(-11, -15), (-1, 0)], 7, 5.6, WHITE)                      # body
    limb(c, at((-14, -9), (-6, 3)), 1.2, 1, SILVER)
    limb(c, at((-7, -19), (-6, -8)), .9, .7, SILVER)
    limb(c, at((-7, 0), (3, -6)), 1.7, 1.7, BLACK)                  # belt
    limb(c, at((-6, 1), (-10, 6), (-9, 10)), 1.4, 1, BLACK)
    both([(-14, -27), (-13, -27)], 5.6, 5.6, PINK)                  # head
    limb(c, at((-17, -31), (-11, -32)), 2.4, 2, BLACK)
    limb(c, at((-18, -27), (-18, -30)), 1.8, 2, BLACK)
    limb(c, at((-19, -29), (-8, -29)), 1.1, 1.1, RED)
    rect(c, x - 10, y - 27, 1, 2, BLACK)
    both([(-9, -16), (1, -13), (3, -21)], 3.6, 2.8, WHITE)          # near arm
    both([(3, -23), (4, -24)], 2.7, 2.7, PINK)

def plug(c, x, y):
    """A USB plug that flies to the right. x, y is the middle of its back."""
    # Two smooth curves, each with three points
    curves = [((x + 6, y + 6), (x + 8, y + 27), (x - 22, y + 27)), ((x - 22, y + 27), (x - 60, y + 27), (x - 101, y + 31))]
    cable = [tuple((1 - t) ** 2 * p + 2 * t * (1 - t) * q + t * t * r for p, q, r in zip(*curve))
             for curve in curves for t in (n / 12 for n in range(13))]
    limb(c, cable, 3, 3, BLACK)
    limb(c, cable, 1.8, 1.8, CYAN)
    rect(c, x, y - 11, 36, 22, BLACK)
    rect(c, x + 1, y - 10, 34, 20, DARK)
    rect(c, x + 1, y - 10, 34, 2, GREY)
    rect(c, x + 36, y - 9, 22, 18, BLACK)
    rect(c, x + 36, y - 8, 21, 16, SILVER)
    rect(c, x + 36, y - 8, 21, 2, WHITE)
    for hole in (-4, 2): rect(c, x + 45, y + hole, 6, 3, BLACK)
    for d in (0, 1): write(c, x + 17 + d, y - 3, "USB", WHITE)

def cartridge(c, x, y):
    """Kung Fu Flash, with its port at the left. x, y is the middle of that."""
    rect(c, x + 2, y - 23, 50, 52, BLACK)
    rect(c, x, y - 25, 50, 52, BLACK)
    rect(c, x + 1, y - 24, 48, 50, SILVER)
    rect(c, x + 1, y - 24, 48, 2, WHITE)
    rect(c, x + 1, y + 23, 48, 3, GREY)
    rect(c, x, y - 11, 7, 22, BLACK)
    rect(c, x + 11, y - 19, 34, 38, BLACK)
    rect(c, x + 12, y - 18, 32, 36, BLUE)
    for j, row in enumerate(icon()):
        for i, p in enumerate(row): rect(c, x + 12 + 2 * i, y - 16 + 2 * j, 2, 2, p)

def social():
    c = canvas(240, 126, LIGHT)
    rect(c, 8, 8, 224, 110, BLUE)
    title(c, 15, 14, "KFF-RS", 4)
    foot = (95, 70)
    plug(c, foot[0] + 5, foot[1])
    star = [(-5, -17), (-1, -7), (8, -13), (5, -3), (16, -1), (6, 3), (11, 12), (1, 7), (-4, 17), (-6, 6), (-16, 9), (-10, 0), (-18, -6), (-7, -6)]
    for size, colour in ((1.2, BLACK), (1.05, RED), (.8, YELLOW), (.5, WHITE)):
        polygon(c, [(foot[0] + 3 + a * size, foot[1] + b * size) for a, b in star], colour)
    fighter(c, foot[0] - 37, foot[1] + 11)
    for y, length in ((-14, 14), (13, 18), (17, 10)): rect(c, foot[0] + 26, foot[1] + y, length, 1, WHITE)
    cartridge(c, 176, foot[1])
    write(c, 15, 106, "Your C64 over USB, from the browser", WHITE)
    rect(c, 15 + 5 * 36, 106, 5, 8, LIGHT)
    return c

if __name__ == "__main__":
    svg(icon(), WEB / "favicon.svg")
    # iOS cuts the corners itself.
    touch = canvas(18, 18, BLUE)
    for y, row in enumerate(icon()): touch[y + 1][1:17] = row
    png(touch, 10, WEB / "apple-touch-icon.png")
    png(social(), 5, WEB / "social.png")
