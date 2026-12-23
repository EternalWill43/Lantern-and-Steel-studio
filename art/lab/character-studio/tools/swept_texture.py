"""Original LAS proof. Deterministic pigment groups; no photo inputs or light bake."""
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw

out = Path('art/preview/character-studio/f2b')
out.mkdir(exist_ok=True, parents=True)
# The test arrows point towards the ends. First generate and inspect with
# the diagnostic camera pass before judging the pigment tile.
grid = Image.new('RGB', (256,512), '#253043')
d = ImageDraw.Draw(grid)
for x in range(8,248,30):
    for y in range(8,504,62):
        d.rectangle((x,y,x+29,y+61), outline='#6495aa')
        d.line((x+15,y+7,x+15,y+44), fill='#ffffff',width=3)
        d.polygon([(x+6,y+38),(x+24,y+38),(x+15,y+54)], fill='#ffbd44')
        d.rectangle((x+11,y+6,x+19,y+13),fill='#ee4055')
grid.save(out/'flow.png')

rng = np.random.default_rng(200412)
y,x = np.mgrid[:512,:256]
v = np.clip((y-8)/496,0,1)
u = (x-8)/240
tau = 2*np.pi
u = u + .014*np.sin(tau*(v*.8+u*2)) + .006*np.cos(tau*(v*1.6-u*3))
def pigment(n):
    knots = rng.normal(0,1,n)
    z = (u*n)%n
    i = np.floor(z).astype(int)
    f = .5-.5*np.cos(np.pi*(z-i))
    return knots[i%n]*(1-f) + knots[(i+1)%n]*f

bundles = pigment(14)
grain = pigment(67)
fibres = pigment(185)
# Interrupted, gently wandering ribbons of lighter and darker pigment.
streak = np.sin(tau*v + pigment(34)*1.6)
wisps = pigment(130)
value = 169 + bundles*17 + grain*19 + fibres*21 + streak*12 + v*16
value += wisps*14*np.cos(tau*v*1.7+grain)
value += 10*np.cos(tau*v*1.35+bundles*.65)
value -= 27*np.exp(-v*12)
rgb = np.stack([value+5, value+grain*3, value-7+bundles*5],axis=-1)
Image.fromarray(np.clip(np.rint(rgb),45,255).astype('uint8')).save(
    'tools/character-studio/assets/swept.png')
