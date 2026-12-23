"""Lay out the unmodified camera captures from f2_review.js for review."""
from pathlib import Path
from PIL import Image, ImageDraw

root = Path('art/preview/character-studio/f2')

def sheet(name, rows, columns, tile=300):
    image = Image.new('RGB', (tile * len(columns), (tile + 24)*len(rows)), '#18202b')
    draw = ImageDraw.Draw(image)
    for y, prefix in enumerate(rows):
        for x, suffix in enumerate(columns):
            stem = prefix + suffix
            p = x*tile, y*(tile+24)
            draw.text((p[0]+6, p[1]+5), stem.replace('_', ' '), fill='white')
            with Image.open(root / f'{stem}.png') as frame:
                image.paste(frame.resize((tile,tile), Image.Resampling.LANCZOS), (p[0],p[1]+24))
    image.save(root / f'{name}.jpg', quality=94)

bodies = ['human_female', 'human_male', 'dark_elf_female', 'dark_elf_male', 'broad', 'narrow']
sheet('scalp', bodies, ['-front','-three','-side','-rear','-top'], 270)
sheet('clay', ['human_female', 'dark_elf_male'], ['-three','-three-clay','-side','-side-clay','-top-clay'])
sheet('equipment', bodies, ['-kit','-wrist','-belt'], 280)
sheet('poses', ['shoulder_lift_L','deep_crouch','twist'], ['', '-wrist'], 360)
sheet('actions', ['walk','gaze','windup','contact','recover','strike','shield'], ['', '-hand', '-head'], 300)
sheet('alpha', ['opaque','blend','cut'], ['-side','-rear'])
