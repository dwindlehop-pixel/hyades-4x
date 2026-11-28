# §D. Mechanisms — the ranking's centrality term

*Part of the experiments record. Nothing here is normative. Table of contents: [`../README.md`](../README.md); how the record is organized: [`../AGENTS.md`](../AGENTS.md).*

---

## D.67 Where centrality is measured from: the centroid, a sum over centers, and the nearest center

*Supports `Hyades_autopilot_colonization_growth.md` §3.3–§3.4 and the closing of
T-07 ([#66](https://github.com/dwindlehop-pixel/hyades-4x/issues/66)). Bed:
`examples/tree_gradient` with `TG_SWEEP` (3 seats, standard galaxy, 1,500-yr
screen), CRN seeds 1, 7, 42, 31337, replication seeds 2, 3, 5, 11. Every figure
is the percentage change against the engine before this landing (centroid,
`centrality_scale = 150`, `w_hub = 1.2`), paired by seed, as a mean over seeds
± one standard error, with the count of seeds whose composite rose. The
4,000-yr objective was not run.*

**Symbols.** `K` is a world's `k_potential` (Band). `d` is a distance in ly.
`s` is `centrality_scale` (ly). `hub_value = K · c`, where `c` is the
centrality. **Composite** is the geometric mean of the three measurable tree
objectives, each divided by its value on the same seed's baseline run
(`examples/tree_gradient`'s module docs): Expansion (colony-years, `∫ C dt`),
Growth (`∫ V dt`), Production (`∫ F dt`).

### D.67.1 The centroid, swept over `s` (the shipped reference)

`c = exp(−d / s)` with `d` the distance to the unweighted centroid of the
empire's colonies. Four CRN seeds.

| `s` (ly) | composite | colony-years | Growth | Production |
|---|---|---|---|---|
| 25 | −1.46 ± 1.17 (1/4) | −0.58 ± 0.14 | −5.09 ± 1.79 | +1.44 ± 1.86 |
| 50 | −1.22 ± 1.34 (1/4) | −0.40 ± 0.21 | −4.70 ± 2.16 | +1.62 ± 2.48 |
| 75 | +0.07 ± 0.97 (2/4) | +0.10 ± 0.16 | −1.53 ± 2.37 | +1.76 ± 1.77 |
| 100 | −0.65 ± 1.08 (1/4) | +0.15 ± 0.22 | −2.99 ± 1.34 | +0.98 ± 1.94 |
| 250 | −1.13 ± 0.58 (1/4) | +0.21 ± 0.24 | −4.11 ± 0.46 | +0.58 ± 1.41 |
| 400 | −0.79 ± 0.91 (1/4) | +0.37 ± 0.17 | −3.69 ± 0.84 | +1.06 ± 2.10 |

No value beats 150 ly on the composite by more than 2 SE. Growth falls on both
sides of 150, so the default is at or near a local maximum of the composite.
That refutes T-07's recorded premise, taken on the old coverage objective, that
the optimum lay below 150.

### D.67.2 A sum over centers (refuted)

`c = Σ_centers exp(−d_c / s)`. Pooled over eight seeds at `s = 150`:

| arm | composite | colony-years | Growth | Production |
|---|---|---|---|---|
| CRN seeds | −1.87 ± 0.99 (1/4) | +5.69 ± 0.60 | −5.57 ± 2.06 | −5.23 ± 1.99 |
| replication seeds | −2.49 ± 1.34 (1/4) | +6.04 ± 0.38 | −5.03 ± 2.47 | −7.88 ± 1.55 |
| pooled, n = 8 | **−2.18 ± 0.78 (2/8)** | **+5.87 ± 0.34** (8/8 up) | −5.30 ± 1.49 | −6.56 ± 1.27 |

A cross-tree trade: about 6% more colony-years for about 6% less development,
with the composite 2.8 SE below the baseline.

- **The scale does not recover it.** Within the sum engine, `s` from 50 to
  400 ly moves colony-years by at most −1.42 ± 0.15 (at 50) and the composite
  by at most −1.56 ± 0.70.
- **The weight does not recover it.** `w_hub` at 0.1 / 0.3 / 0.6 / 2.4 gives a
  composite of −0.99 ± 0.84 / −2.31 ± 0.75 / −1.73 ± 0.53 / −2.61 ± 0.92 against
  the baseline, and Growth −4.45 ± 0.64 even at 0.1.
- **Ablation (scratch build, not landed):** the sum kept for classification,
  the score's hub term capped at one center's size,
  `w_hub · K · min(c, 1)`. Against the baseline: composite −0.13 ± 0.56,
  colony-years +0.48 ± 0.18, Growth −0.28 ± 2.16. So the trade travels through
  the score term, and a bounded term keeps the baseline's balance. Which branch
  the unbounded score moves (deepen-or-found, or target order) was not
  measured.

### D.67.3 The nearest center (shipped)

`c = max_centers exp(−d_c / s) = exp(−d_nearest / s)`. Eight seeds at `s = 150`:

| arm | composite | colony-years | Growth | Production |
|---|---|---|---|---|
| CRN seeds | +0.23 ± 0.74 (1/4) | +0.12 ± 0.07 | +0.02 ± 0.80 | +0.56 ± 1.47 |
| replication seeds | −0.94 ± 0.59 (1/4) | +0.18 ± 0.11 | −1.04 ± 1.35 | −1.94 ± 0.47 |
| pooled, n = 8 | **−0.36 ± 0.49 (2/8)** | +0.15 ± 0.06 | −0.51 ± 0.76 | −0.69 ± 0.86 |

Inside 1 SE of the baseline on the composite. The landed engine reproduces the
seed-1 run of this arm bit for bit (3,432,625.0 colony-years).
