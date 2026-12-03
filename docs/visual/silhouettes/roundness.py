# Roundness of the clay forms (experiments §D.68.4), against the engine's eta (§5.1 of the visual design spec).
# eta = surface area of the equal-volume sphere / surface area. Surface area is the coarea integral of the
# gradient of the voxel mask smoothed by a 5-tap binomial kernel; a sphere reads 0.998 and a cylinder of
# length 4.2 diameters reads 2% above its analytic value (printed below as the calibration).
# Usage: python3 roundness.py [models...]
import sys, numpy as np, volumes as v
H = 2*v.D/(v.N - 1)
ENGINE = {'GSV':1.00,'MSV':.98,'GCV':.96,'GCU':.96,'GOU':.93,'LSV':.86,'LCV':.75,'LCU':.75,'ROU':.73,'LOU':.64}
def blur(f):
    k = np.array([1, 4, 6, 4, 1], float)/16
    for ax in range(3): f = sum(k[i]*np.roll(f, i - 2, ax) for i in range(5))
    return f
def eta(m):
    g = np.sqrt(sum(x**2 for x in np.gradient(blur(m.astype(float)))))
    return (36*np.pi*(m.sum()*H**3)**2)**(1/3) / (g.sum()*H**2)
if __name__ == '__main__':
    r = .12; L = 1.0; A = 2*np.pi*r*L + 2*np.pi*r*r; V = np.pi*r*r*L
    print(f"calibration: sphere {eta(v.X**2 + v.Y**2 + v.Z**2 < .4**2):.3f} (1.000); "
          f"cylinder {eta((v.Y**2 + v.Z**2 < r*r) & (abs(v.X) < L/2)):.3f} ({(36*np.pi*V*V)**(1/3)/A:.3f})")
    hull = lambda k: v.OF.get(k, k)  # a named Design is held to its hull's eta
    names = sys.argv[1:] or sorted(v.M, key=lambda k: (v.TIER[k], k != hull(k), k))
    for k in names: print(f"{k:11s} tier {v.TIER[k]}  clay {eta(v.M[k]):.3f}  engine {ENGINE[hull(k)]:.2f}" + ('' if k == hull(k) else f" ({hull(k)})"))
