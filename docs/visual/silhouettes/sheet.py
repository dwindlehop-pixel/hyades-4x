# Silhouette sheet (experiments §D.68.4): each model in five views at 4x its zoom 1 size.
# Usage: python3 sheet.py volumes.py out.png [label]
import numpy as np, sys, importlib.util
from PIL import Image, ImageDraw, ImageFont
def load(path):
    spec = importlib.util.spec_from_file_location('m' + str(abs(hash(path))), path); m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m
VIEWS = [('top', (0,1,0)), ('side', (0,0,1)), ('front', (1,0,0)), ('oblique', (.55,.65,.52)), ('below-rear', (-.6,-.5,.62))]
SS = 4
def render(sil, k, d, px):
    m = sil.M[k]; pts = np.argwhere(m).astype(float) * (2*sil.D/(sil.N-1)); pts -= pts.mean(0)
    e = max(np.ptp(pts, 0)); sc = (px*SS) / e
    d = np.asarray(d, float); d /= np.linalg.norm(d)
    up = np.array([0,1,0.]) if abs(d[1]) < .9 else np.array([-1,0,0.])
    u = np.cross(up, d); u /= np.linalg.norm(u); v = np.cross(d, u)
    if d[1] > .9: u, v = np.array([0,0,1.]), np.array([1,0,0.])   # top view: nose up the page
    P = np.stack([pts @ u, -(pts @ v)], 1) * sc
    return P
def sheet(path, out, names=None, label=''):
    sil = load(path); names = names or list(sil.M)
    font = ImageFont.load_default()
    cell = int(31*SS*1.25); colw = 132; cols = 1
    blockw = colw + len(VIEWS)*cell; rows = (len(names) + cols - 1)//cols
    img = Image.new('RGB', (cols*blockw + 20, rows*cell + 40), (14, 17, 28)); dr = ImageDraw.Draw(img)
    dr.text((10, 8), label, fill=(200, 205, 220), font=font)
    for c in range(cols):
        for j, (vn, _) in enumerate(VIEWS): dr.text((10 + c*blockw + colw + j*cell + 4, 24), vn, fill=(120, 130, 155), font=font)
    for i, k in enumerate(names):
        r, c = i % rows, i // rows; x0, y0 = 10 + c*blockw, 40 + r*cell
        hull = sil.OF.get(k)
        dr.text((x0, y0 + cell//2 - 12), k, fill=(235, 235, 245), font=font)
        dr.text((x0, y0 + cell//2 + 2), (hull + ' Design' if hull else 'Unnamed') + ' · ' + sil.HULL[k] + ' ' + str(sil.SIZE[sil.HULL[k]]) + ' px', fill=(130, 140, 165), font=font)
        for j, (vn, d) in enumerate(VIEWS):
            P = render(sil, k, d, sil.SIZE[sil.HULL[k]])
            cx, cy = x0 + colw + j*cell + cell//2, y0 + cell//2
            a = np.zeros((cell, cell), bool)
            q = np.round(P + cell/2).astype(int); q = q[(q >= 0).all(1) & (q < cell).all(1)]
            a[q[:, 1], q[:, 0]] = True
            sp = int(np.ceil(2*sil.D/(sil.N-1) * (sil.SIZE[sil.HULL[k]]*SS) / max(np.ptp(np.argwhere(sil.M[k]), 0) * (2*sil.D/(sil.N-1)))))
            b = a.copy()
            for dy in range(-sp, sp+1):
                for dx in range(-sp, sp+1): b |= np.roll(np.roll(a, dy, 0), dx, 1)
            a = b
            col = (120, 200, 255) if hull else (175, 180, 195)
            rgb = np.zeros((cell, cell, 3), np.uint8); rgb[a] = col
            tile = Image.fromarray(rgb); mask = Image.fromarray((a*255).astype(np.uint8))
            img.paste(tile, (cx - cell//2, cy - cell//2), mask)
    img.save(out)
if __name__ == '__main__':
    sheet(sys.argv[1], sys.argv[2], label=sys.argv[3] if len(sys.argv) > 3 else '')
