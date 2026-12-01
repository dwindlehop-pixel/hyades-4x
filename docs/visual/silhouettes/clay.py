# Clay renders (experiments §D.68.4): each volume shaded from a few angles so its form can be judged,
# not only its outline. Usage: python3 clay.py OUT_DIR
import numpy as np, sys, os, importlib.util
from PIL import Image
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location('vol', os.path.join(here, 'volumes.py')); vol = importlib.util.module_from_spec(spec); spec.loader.exec_module(vol)
FAMILY = {'S': (214, 188, 150), 'C': (120, 196, 214), 'U': (200, 206, 222), 'O': (110, 112, 124)}
def family(k):
    h = vol.OF.get(k, k); return 'U' if h in ('LCU', 'GCU') else h[1]
VIEWS = {'hero': (.72, .34, .6), 'top': (0, 1, 0), 'side': (0, 0, 1), 'front': (1, 0, 0)}
def basis(d):
    d = np.asarray(d, float); d /= np.linalg.norm(d)
    if abs(d[1]) > .9: return d, np.array([0, 0, 1.]), np.array([1, 0, 0.])  # top: nose up the page
    u = np.cross([0, 1, 0], d); u /= np.linalg.norm(u); v = np.cross(d, u)
    return d, u, v
def render(k, view, px=220):
    m = vol.M[k]; s = 2*vol.D/(vol.N-1)
    P = np.argwhere(m).astype(float)*s; P -= (P.min(0) + P.max(0))/2
    d, u, v = basis(VIEWS[view])
    pu, pv = P@u, P@v; e = max(np.ptp(pu), np.ptp(pv)); sc = (px*.88)/e
    x = (pu - (pu.min() + pu.max())/2)*sc + px/2; y = -(pv - (pv.min() + pv.max())/2)*sc + px/2; z = P@d
    xi = np.clip(x.astype(int), 0, px-1); yi = np.clip(y.astype(int), 0, px-1)
    depth = np.full(px*px, -np.inf); np.maximum.at(depth, yi*px + xi, z); depth = depth.reshape(px, px)
    # fill pinholes left by the voxel spacing with the nearest neighbor's depth
    for _ in range(int(np.ceil(s*sc))):
        nb = np.max([np.roll(np.roll(depth, a, 0), b, 1) for a in (-1, 0, 1) for b in (-1, 0, 1)], 0)
        hole = ~np.isfinite(depth) & np.isfinite(nb)
        cnt = sum(np.isfinite(np.roll(np.roll(depth, a, 0), b, 1)) for a in (-1, 0, 1) for b in (-1, 0, 1))
        depth = np.where(hole & (cnt >= 3), nb, depth)
    ok = np.isfinite(depth); dz = np.where(ok, depth, np.nan)*sc
    base = np.where(ok, dz, np.nanmin(dz[ok]) - 5)
    for _ in range(2):  # smooth the voxel steps before taking normals
        base = sum(np.roll(np.roll(base, a, 0), b, 1) for a in (-1, 0, 1) for b in (-1, 0, 1))/9*ok + base*~ok
    gy, gx = np.gradient(base)
    n = np.stack([-gx, gy, np.ones_like(gx)], -1); n /= np.linalg.norm(n, axis=-1, keepdims=True)
    L = np.array([-.5, .55, .67]); L /= np.linalg.norm(L)
    lam = np.clip(n@L, 0, 1); rim = np.clip(1 - n[..., 2], 0, 1)**2
    shade = .18 + .78*lam**1.2 + .3*rim
    col = np.array(FAMILY[family(k)])/255.
    rgb = np.clip(shade[..., None]*col, 0, 1)
    img = np.zeros((px, px, 4), np.uint8); img[..., :3] = (rgb*255).astype(np.uint8); img[..., 3] = ok*255
    return Image.fromarray(img, 'RGBA')
if __name__ == '__main__':
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    for k in vol.M:
        for vname in VIEWS: render(k, vname, 260 if vname == 'hero' else 150).save(os.path.join(out, f'{k}_{vname}.png'))
