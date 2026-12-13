# Regenerates logo.svg: an original isometric block figure on a stone pedestal.
import math, pathlib
S, C = 40, math.cos(math.radians(30))
skin, hair, shirt, legs, stone, eye = "#e0a878", "#c4542d", "#1f9e8f", "#34456b", "#8b8f96", "#1c2233"
cubes = {}
def box(x0, y0, z0, w, h, d, col):
    for x in range(x0, x0 + w):
        for y in range(y0, y0 + h):
            for z in range(z0, z0 + d):
                cubes[x, y, z] = col
box(-1, 0, -1, 6, 1, 4, stone)
box(1, 1, 0, 1, 2, 1, legs); box(2, 1, 0, 1, 2, 1, legs)
box(1, 3, 0, 2, 2, 1, shirt)
box(0, 3, 0, 1, 2, 1, skin); box(3, 3, 0, 1, 2, 1, skin)
box(0, 4, 0, 1, 1, 1, shirt); box(3, 4, 0, 1, 1, 1, shirt)
box(0, 5, -1, 4, 3, 3, skin)
box(0, 8, -1, 4, 1, 3, hair); box(0, 6, -1, 4, 2, 1, hair)
def shade(c, k):
    return "#" + "".join(f"{int(int(c[i:i+2], 16) * k):02x}" for i in (1, 3, 5))
def pt(x, y, z):
    return ((x - z) * C * S, (x + z) * S / 2 - y * S)
polys, xs, ys = [], [], []
for (x, y, z), col in sorted(cubes.items(), key=lambda c: sum(c[0])):
    front = eye if (y == 6 and z == 1 and x in (0, 3)) else col
    for dx, dy, dz, k, fill, q in (
        (0, 1, 0, 1.0, col, [(0,1,0),(1,1,0),(1,1,1),(0,1,1)]),
        (0, 0, 1, 0.82, front, [(0,0,1),(1,0,1),(1,1,1),(0,1,1)]),
        (1, 0, 0, 0.62, col, [(1,0,0),(1,0,1),(1,1,1),(1,1,0)]),
    ):
        if (x + dx, y + dy, z + dz) in cubes:
            continue
        p = [pt(x + a, y + b, z + c) for a, b, c in q]
        xs += [a for a, _ in p]; ys += [b for _, b in p]
        f = shade(fill, k)
        polys.append(f'<polygon points="{" ".join(f"{a:.1f},{b:.1f}" for a, b in p)}" fill="{f}" stroke="{shade(f, 0.8)}" stroke-width="1.5" stroke-linejoin="round"/>')
side = max(max(xs) - min(xs), max(ys) - min(ys)) * 1.08
vx, vy = (min(xs) + max(xs) - side) / 2, (min(ys) + max(ys) - side) / 2
pathlib.Path(__file__).with_name("logo.svg").write_text(
    f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vx:.1f} {vy:.1f} {side:.1f} {side:.1f}" width="512" height="512">{"".join(polys)}</svg>\n')
