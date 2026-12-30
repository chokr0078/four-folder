"""아이콘 — 폴더 안의 네 창.   python -X utf8 res/make_icon.py [보기용 png 폴더]"""
import pathlib, sys
from PIL import Image, ImageDraw
HERE = pathlib.Path(__file__).parent
im = Image.new('RGBA', (1024, 1024)); d = ImageDraw.Draw(im)
d.rounded_rectangle([60, 150, 500, 420], 70, fill=(214, 150, 26))
d.rounded_rectangle([60, 230, 964, 900], 70, fill=(255, 200, 61))
for x in (150, 532):
    for y in (320, 580): d.rounded_rectangle([x, y, x + 342, y + 230], 34, fill=(38, 38, 38) if (x, y) != (150, 320) else (30, 120, 190))
S = [16, 20, 24, 32, 40, 48, 64, 128, 256]; small = [im.resize((s, s), Image.LANCZOS) for s in S]
small[-1].save(HERE / 'app.ico', sizes=[(s, s) for s in S], append_images=small[:-1])
if len(sys.argv) > 1:
    o = Image.new('RGB', (560, 276), (32, 32, 32)); x = 10
    for s in (256, 128, 48, 32, 16): i = small[S.index(s)]; o.paste(i, (x, 10), i); x += s + 14
    o.save(pathlib.Path(sys.argv[1]) / 'icon.png')
