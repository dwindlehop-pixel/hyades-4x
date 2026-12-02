# Orientation-free silhouette comparison (experiments §D.68.4). Usage: python3 compare.py THRESHOLD [PX|true|shape] [out.tsv]
# Projects each model along 40 view directions, aligns each silhouette on its principal axis and
# compares under 4 reflections. 'true' draws each hull at its zoom 1 length (12 / 19.2 / 30.7 px). 'shape' scales
# every view to fill 24 px on its own, so it compares outlines with size removed, the way a thumbnail shows them.
# difference = pixels in one silhouette and not the other / the larger silhouette's pixels.
import numpy as np, itertools, sys, importlib.util
import os
spec = importlib.util.spec_from_file_location('sil', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'volumes.py')); sil = importlib.util.module_from_spec(spec); spec.loader.exec_module(sil)
MODE = sys.argv[2] if len(sys.argv) > 2 else '24'
THR = float(sys.argv[1]) if len(sys.argv) > 1 else 0.08; TRUE = MODE == 'true'; SHAPE = MODE == 'shape'; PX = 24 if TRUE or SHAPE else float(MODE)
# view directions: a Fibonacci lattice on the half sphere (d and -d give mirror images; reflections are tested)
K = 40
i = np.arange(K) + 0.5; phi = np.arccos(1 - i / K); th = np.pi * (1 + 5**0.5) * i
DIRS = np.stack([np.sin(phi)*np.cos(th), np.cos(phi), np.sin(phi)*np.sin(th)], 1)
AXES = {'top': (0,1,0), 'side': (0,0,1), 'front': (1,0,0)}
def raster(P):
    P = P - P.mean(0)
    c = np.cov(P.T); w, v = np.linalg.eigh(c); P = P @ v[:, ::-1]   # major axis horizontal
    P = np.round(P).astype(int); P -= P.min(0)
    a = np.zeros(P.max(0) + 1, bool); a[P[:, 0], P[:, 1]] = True
    return a
def proj(pts, d, scale):
    d = np.asarray(d, float); d /= np.linalg.norm(d)
    u = np.cross(d, [0, 1, 0] if abs(d[1]) < .9 else [1, 0, 0]); u /= np.linalg.norm(u); v = np.cross(d, u)
    Q = np.stack([pts @ u, pts @ v], 1) * scale
    if SHAPE: Q *= (PX - 1) / max(np.ptp(Q, 0).max(), 1e-9)
    return raster(Q)
def diff(a, b):
    best = 1.0
    for fx in (False, True):
        for fy in (False, True):
            bb = b[::-1 if fx else 1, ::-1 if fy else 1]
            H = max(a.shape[0], bb.shape[0]); W = max(a.shape[1], bb.shape[1])
            A = np.zeros((H, W), bool); B = np.zeros((H, W), bool)
            A[(H-a.shape[0])//2:][:a.shape[0], (W-a.shape[1])//2:][:, :a.shape[1]] = a
            B[(H-bb.shape[0])//2:][:bb.shape[0], (W-bb.shape[1])//2:][:, :bb.shape[1]] = bb
            best = min(best, (A ^ B).sum() / max(A.sum(), B.sum()))
    return best
S = {}
for k, m in sil.M.items():
    pts = np.argwhere(m).astype(float) * (2*sil.D/(sil.N-1))
    e = max(np.ptp(pts, 0)); sc = ((sil.SIZE[sil.HULL[k]] if TRUE else PX) - 1) / e
    sub = pts[::max(1, len(pts)//60000)]
    S[k] = {'dirs': [proj(sub, d, sc) for d in DIRS], **{n: proj(sub, d, sc) for n, d in AXES.items()}}
names = list(S)
rows = []
for a, b in itertools.combinations(names, 2):
    D = np.array([[diff(x, y) for y in S[b]['dirs']] for x in S[a]['dirs']])
    worst = D.min()
    frac = ((D.min(1) < THR).mean() + (D.min(0) < THR).mean()) / 2   # share of either's views confusable with some view of the other
    same = max(diff(S[a][n], S[b][n]) for n in AXES)                # spec §8: best single named view
    rows.append(dict(a=a, b=b, worst=float(worst), frac=float(frac), same=float(same)))
rows.sort(key=lambda r: (-r['frac'], r['worst']))
out = sys.argv[3] if len(sys.argv) > 3 else None
if out:
    with open(out, 'w') as f:
        f.write('a\tb\tworst_difference\tconfusable_share\tbest_axis_view_difference\n')
        for r in rows: f.write('%s\t%s\t%.4f\t%.4f\t%.4f\n' % (r['a'], r['b'], r['worst'], r['frac'], r['same']))
print(f'{len(names)} models, {K} view directions, ' + ('each hull at its zoom 1 length' if TRUE else 'each view scaled to fill 24 px' if SHAPE else f'{PX:g} px') + f', threshold {THR:.0%}')
print('%-11s %-11s %7s %10s %9s' % ('A', 'B', 'worst', 'confusable', 'best axis view'))
for r in rows:
    if r['frac'] > 0 or r['same'] < THR:
        print('%-11s %-11s %6.0f%% %9.0f%% %8.0f%%' % (r['a'], r['b'], 100*r['worst'], 100*r['frac'], 100*r['same']))
