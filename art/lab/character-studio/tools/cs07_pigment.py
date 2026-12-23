"""Original pigment studies in hm08 UV coordinates. No light bake or photo inputs."""
from pathlib import Path
import numpy as np
from PIL import Image

assets = Path("tools/character-studio/assets")
rng = np.random.default_rng(7201)


def image(data):
    return Image.fromarray(np.clip(data, 0, 255).astype(np.uint8))


def cloud(n):
    layer = Image.fromarray(rng.standard_normal((n, n)).astype('f'))
    return np.asarray(layer.resize((2048, 2048), Image.Resampling.BICUBIC))


grain = 218 + 5*cloud(31) + 6*cloud(148) + 5*cloud(610) + 7*cloud(2048)
flush = 6*cloud(76)
skin = np.stack([grain+flush, grain, grain-flush*.65], axis=-1)
# Face island: from forehead to jaw along U. Warm temples and eartips,
# plum lip pigment, ash brows, kohl at the outer canthus and fine flecks.
y, x = np.mgrid[700:1416, 1490:2048]
face = skin[700:1416, 1490:]
d = abs(y-1058.5)


def mark(a, b, w, h, delta):
    falloff = np.exp(-((x-a)/w)**2 - ((d-b)/h)**2)
    face[:] += falloff[..., None] * delta


mark(1730, 292, 54, 52, [20, -47, -32])
mark(1764, 105, 45, 61, [17, -20, -15])
mark(1778, 0, 16, 25, [17, -18, -17])
mark(1796, 18, 5, 8, [-83, -99, -93])
mark(1863, 0, 19, 59, [-16, -72, -59])
mark(1860, 0, 5, 64, [-60, -75, -74])
mark(1716-.08*(d-77), 77, 31, 56, [-85, -101, -86])
mark(1711-.14*(d-77), 83, 12, 48, [-86, -85, -78])
mark(1728-.16*(d-77), 75, 7, 44, [-58, -59, -53])
mark(1740-.16*(d-77), 89, 2, 36, [-20, -20, -14])
mark(1705-.48*(d-110), 119, 3, 23, [-90, -94, -89])
brow = 1676 + .012*(d-86)**2 - .10*(d-86)
fibre = .72 + .23*np.cos(d*2.2+x*.96) + .14*rng.standard_normal(x.shape)
mark(brow, 77, 9, 47, [-83, -95, -90])
mark(brow+1, 70, 5.8, 43, fibre[..., None]*[-152, -142, -141])
mark(1676, 12, 22, 2.3, [-23, -23, -22])
for _ in range(180):
    i, j = rng.normal(1760, 16), rng.normal(104, 21)
    a, b = int(i)-1490, int(1058+rng.choice([-1, 1])*j)-700
    face[b:b+2, a:a+2] -= rng.uniform(6, 51)
# One pale broken diagonal scar through the left brow.
scar = y-969-.33*(x-1674)-1.6*np.sin(x*.21)
face += (np.exp(-(scar/2.1)**2-((x-1688)/39)**2)*98)[..., None]
image(skin).save(assets/"deep_skin.jpg", quality=94, subsampling=0)

# Magnify the two eye islands 16x. Ring widths calibrated to the front poles.
y, x = np.mgrid[:512, :512]
u = (x+.5)/4+1536
v = (y+.5)/4+64
a, b = abs(u-1611.17)-42.1, v-101.25
r, phi = np.hypot(a, b), np.arctan2(b, a)
ray = 19*np.sin(41*phi+r)+23*np.cos(phi*58)+12*np.cos(phi*17-r*3)
iris = np.stack([204+ray, 105+ray-9*r, 32+ray*.45], axis=-1)
eyes = np.where((r < 2.93)[..., None], iris, [158, 146, 141])
eyes[(r < 1.13) | ((r > 2.48) & (r < 3.14))] = [21, 16, 21]
image(eyes).save(assets/"deep_eyes.png")

# Directional ribbons of pale and graphite fibres, tapered at the root.
y, x = np.mgrid[:512, :256]
v = (y-8)/496
u = (x-8)/240
u += .032*np.sin(5*v+np.cos(12.566*u)) + .006*np.sin(13*v+6.283*u)
value = 173 + 30*v - 50*np.exp(-v*7)
for n, amp in [(7, 27), (19, 19), (63, 28), (182, 34)]:
    value += amp*np.interp(u, np.arange(n)/n, rng.standard_normal(n), period=1)
value += 9*np.sin(1090*u+15*v)
image(np.stack([value-5, value, value+6], axis=-1)).save(assets/"ash.png")
