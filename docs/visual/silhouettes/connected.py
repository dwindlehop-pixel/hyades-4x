# Connected pieces of each clay form (experiments §D.68.4, §8 of the visual design spec): every form must be one
# body. Voxels are joined only across shared faces, so two parts touching at an edge or a corner count as apart.
# Usage: python3 connected.py [models...]
import sys, numpy as np, volumes as v
def pieces(m):
    """Sizes in voxels of the face-connected pieces of the mask m, largest first."""
    idx = np.flatnonzero(m); pos = np.full(m.size, -1, np.int64); pos[idx] = np.arange(idx.size)
    edges = []
    for ax in range(3):
        a = np.zeros(m.shape, bool); sl = [slice(None)]*3; sl[ax] = slice(0, -1); sr = [slice(None)]*3; sr[ax] = slice(1, None)
        a[tuple(sl)] = m[tuple(sl)] & m[tuple(sr)]
        i = np.flatnonzero(a); edges.append((pos[i], pos[i + m.strides[ax]//m.itemsize]))
    ea = np.concatenate([e[0] for e in edges]); eb = np.concatenate([e[1] for e in edges])
    lab = np.arange(idx.size)
    while True:  # hook each voxel to its smallest neighbor's label, then jump pointers until nothing changes
        old = lab.copy(); lo = np.minimum(lab[ea], lab[eb])
        np.minimum.at(lab, ea, lo); np.minimum.at(lab, eb, lo); np.minimum.at(lab, old, lab)
        while True:
            j = lab[lab]
            if np.array_equal(j, lab): break
            lab = j
        if np.array_equal(lab, old): break
    return sorted(np.bincount(lab)[np.unique(lab)].tolist(), reverse=True)
if __name__ == '__main__':
    for k in sys.argv[1:] or v.M:
        p = pieces(v.M[k]); print(f"{k:11s} {len(p)} piece{'s' if len(p) > 1 else ''}" + (f"  (voxels: {', '.join(map(str, p[:6]))})" if len(p) > 1 else ''), flush=True)
