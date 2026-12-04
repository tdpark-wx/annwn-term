import math, random, sys

seed = int(sys.argv[2]) if len(sys.argv) > 2 else 1
random.seed(seed)
segs = []  # (x1, y1, x2, y2, width) in upright tree space; y grows upward

def grow(x, y, ang, length, width, depth):
    steps = 4
    w0 = width
    for i in range(steps):
        ang += random.uniform(-0.14, 0.14)
        step = length / steps
        nx = x + math.sin(ang) * step
        ny = y + math.cos(ang) * step
        w1 = width * (1 - 0.35 * (i + 1) / steps)
        segs.append((x, y, nx, ny, (w0 + w1) / 2))
        x, y, w0 = nx, ny, w1
        # occasional side twig partway along
        if depth > 1 and i == 1 and random.random() < 0.55:
            side = random.choice([-1, 1])
            grow(x, y, ang + side * random.uniform(0.6, 1.0), length * 0.55, width * 0.55, depth - 2)
    if depth <= 0:
        return
    n = 3 if (depth >= 5 and random.random() < 0.5) else 2
    for k in range(n):
        off = (k - (n - 1) / 2) * random.uniform(0.7, 1.0) + random.uniform(-0.15, 0.15)
        grow(x, y, ang + off, length * random.uniform(0.72, 0.84), width * 0.62, depth - 1)

TRUNK = 20
segs.append((0, 2, 0, TRUNK, 15))
grow(0, TRUNK, 0.0, 26, 15, 6)

# fit the crown into the icon: tree space -> icon space (flipped vertically)
xs = [s[0] for s in segs] + [s[2] for s in segs]
ys = [s[1] for s in segs] + [s[3] for s in segs]
minx, maxx, maxy = min(xs), max(xs), max(ys)
half = max(abs(minx), abs(maxx))
sx = 112 / (2 * half)
sy = 122 / maxy
sc = min(sx, sy)
sy = sy if sy < sc * 1.4 else sc * 1.4
cx = 0

SX = sx
SY = min(sy, sx * 1.4)
sc = (SX + SY) / 2
def tx(x): return 64 + x * SX
def ty(y): return -2 + y * SY

out = []
for x1, y1, x2, y2, w in segs:
    out.append(f'<path d="M{tx(x1):.1f} {ty(y1):.1f} L{tx(x2):.1f} {ty(y2):.1f}" stroke-width="{max(w * sc, 0.9):.2f}"/>')

flare = ('<path d="M{l:.1f} -4 C{l2:.1f} 8 {m:.1f} 14 {m:.1f} {e:.1f} L{n:.1f} {e:.1f} '
         'C{n:.1f} 14 {r2:.1f} 8 {r:.1f} -4 Z" fill="#0c0d16" stroke="none"/>').format(
    l=64 - 30, l2=64 - 12, m=64 - 7, n=64 + 7, r2=64 + 12, r=64 + 30, e=ty(TRUNK) + 2)

svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128">
  <defs>
    <clipPath id="r"><rect width="128" height="128" rx="26"/></clipPath>
    <radialGradient id="back" cx="0.5" cy="0.58" r="0.68">
      <stop offset="0" stop-color="#e9fff6"/>
      <stop offset="0.3" stop-color="#8cf7d6"/>
      <stop offset="0.68" stop-color="#2a6f7a"/>
      <stop offset="1" stop-color="#11121c"/>
    </radialGradient>
  </defs>
  <g clip-path="url(#r)">
    <rect width="128" height="128" fill="url(#back)"/>
    <g fill="none" stroke="#0c0d16" stroke-linecap="round" stroke-linejoin="round">
      {flare}
      {chr(10).join("      " + p for p in out).strip()}
    </g>
  </g>
</svg>
'''
open(sys.argv[1], 'w').write(svg)
print(len(segs), 'segments', 'scale', round(sc, 2))
