"""Original LAS woven wool cloak tile (engineering fixture, not production art)."""
from pathlib import Path
import numpy as np
from PIL import Image
rng=np.random.default_rng(501)
y,x=np.mgrid[:128,:128]
warp=np.sin(2*np.pi*x/8)*3.0+np.sin(2*np.pi*x/16)*4.0
weft=np.sin(2*np.pi*y/8)*3.0+np.sin(2*np.pi*y/16)*4.0
cross=4.0*np.sin(2*np.pi*x/16)*np.sin(2*np.pi*y/16)
noise=rng.normal(0,4.0,(128,128))
v=94+warp+weft+cross+noise
rgb=np.stack([v*0.82,v*0.96,v*1.08],axis=-1)
img=Image.fromarray(np.clip(np.rint(rgb),20,220).astype('uint8'))
out=Path('art/preview/character-studio/f5');out.mkdir(parents=True,exist_ok=True)
img.save('tools/character-studio/assets/cloak.png')
img.save(out/'cloak_texture.png')
