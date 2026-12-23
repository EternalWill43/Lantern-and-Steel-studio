"""Original metal, leather, brass and blackened iron swatches."""
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw

rng = np.random.default_rng(7129)


def noise(n, h=None):
    return np.asarray(Image.fromarray(rng.standard_normal((h or n, n)).astype('f'))
                      .resize((512, 512), Image.Resampling.BICUBIC))


def swatch(base, metal=True):
    v = 9*noise(12) + 6*noise(64) + 9*noise(512) + 4*noise(220, 17)
    rust = np.maximum(noise(14)+.6*noise(83)+.6*noise(431)-1.22, 0)
    rgb = np.array(base)+v[..., None]+rust[..., None]*[14, -10, -24]
    im = Image.fromarray(np.clip(rgb, 4, 255).astype('uint8'))
    d = ImageDraw.Draw(im, 'RGBA')
    for _ in range(480 if metal else 85):
        x, y = rng.integers(512, size=2)
        dx, dy = rng.normal(0, [7, 17])
        d.line((x, y, x+dx, y+dy), (243, 231, 206, int(rng.integers(10, 85))))
    return im


if __name__ == '__main__':
    atlas = Image.new('RGB', (1024, 1024))
    for i, rgb in enumerate([(199, 203, 205), (91, 53, 36), (179, 134, 85), (88, 88, 94)]):
        atlas.paste(swatch(rgb, i != 1), (512*(i % 2), 512*(i//2)))
    atlas.save(Path("tools/character-studio/assets/forge.jpg"), quality=94)
