# Silhouette study (visual design §5.3, experiments §D.68.4): every named Design and every
# Unnamed form as coarse 3D volumes, x forward, y up, z starboard, longest extent about 1.
# These are massing studies for the silhouette check, not the game's meshes (§5.5 is).
import numpy as np
N = 176; D = 1.1
ax = np.linspace(-D, D, N, dtype=np.float32)
X, Y, Z = np.meshgrid(ax, ax, ax, indexing='ij')   # x forward, y up, z starboard
def ell(c, r): return ((X-c[0])/r[0])**2 + ((Y-c[1])/r[1])**2 + ((Z-c[2])/r[2])**2 <= 1
def box(c, h): return (abs(X-c[0]) <= h[0]) & (abs(Y-c[1]) <= h[1]) & (abs(Z-c[2]) <= h[2])
def seg(p, q, r):
    p = np.array(p, np.float32); q = np.array(q, np.float32); d = q - p; L2 = float(d @ d)
    t = np.clip(((X-p[0])*d[0] + (Y-p[1])*d[1] + (Z-p[2])*d[2]) / L2, 0, 1)
    return (X-p[0]-t*d[0])**2 + (Y-p[1]-t*d[1])**2 + (Z-p[2]-t*d[2])**2 <= r*r
def poly(pts, r):  # a chain of capsules
    m = np.zeros_like(X, bool)
    for a, b in zip(pts, pts[1:]): m |= seg(a, b, r)
    return m
def disk(c, rad, th, axis):  # flat disk normal to axis
    dx, dy, dz = X-c[0], Y-c[1], Z-c[2]
    a, b, n = {'x': (dy, dz, dx), 'y': (dx, dz, dy), 'z': (dx, dy, dz)}[axis]
    return (a*a + b*b <= rad*rad) & (abs(n) <= th)
def torus(c, R, r, axis):
    dx, dy, dz = X-c[0], Y-c[1], Z-c[2]
    a, b, n = {'x': (dy, dz, dx), 'y': (dx, dz, dy), 'z': (dx, dy, dz)}[axis]
    return (np.sqrt(a*a + b*b) - R)**2 + n*n <= r*r
def deck(le, te, halfspan, th, y0=0.0):  # planform from leading/trailing edge functions of |z|/halfspan
    a = np.clip(abs(Z)/halfspan, 0, 1.0001)
    xl, xt = le(a), te(a)
    c = np.clip((xl - X) / np.maximum(xl - xt, 1e-4), 0, 1)
    inside = (abs(Z) <= halfspan) & (X <= xl) & (X >= xt)
    h = th(a) * np.maximum(np.sin(np.pi * c), 0) ** 0.6
    return inside & (Y - y0 <= h) & (Y - y0 >= -0.5*h)

def tcap(p, q, r0, r1):  # a capsule tapering from radius r0 at p to r1 at q
    p = np.array(p, np.float32); q = np.array(q, np.float32); d = q - p; L2 = float(d @ d)
    t = np.clip(((X-p[0])*d[0] + (Y-p[1])*d[1] + (Z-p[2])*d[2]) / L2, 0, 1)
    r = r0 + (r1 - r0) * t
    return (X-p[0]-t*d[0])**2 + (Y-p[1]-t*d[1])**2 + (Z-p[2]-t*d[2])**2 <= r*r
def chain(pts, rs):
    m = np.zeros_like(X, bool)
    for (a, b), (r0, r1) in zip(zip(pts, pts[1:]), zip(rs, rs[1:])): m |= tcap(a, b, r0, r1)
    return m
def rell(c, u, up, r):  # an ellipsoid with its first axis along u
    u = np.array(u, float); u /= np.linalg.norm(u); w = np.cross(u, up); w /= np.linalg.norm(w); v = np.cross(w, u)
    dx, dy, dz = X-c[0], Y-c[1], Z-c[2]
    a = dx*u[0] + dy*u[1] + dz*u[2]; b = dx*v[0] + dy*v[1] + dz*v[2]; e = dx*w[0] + dy*w[1] + dz*w[2]
    return (a/r[0])**2 + (b/r[1])**2 + (e/r[2])**2 <= 1
def ntorus(c, n, R, r):  # a torus about the axis n
    n = np.array(n, float); n /= np.linalg.norm(n)
    dx, dy, dz = X-c[0], Y-c[1], Z-c[2]
    h = dx*n[0] + dy*n[1] + dz*n[2]; rho = np.sqrt(np.maximum(dx*dx + dy*dy + dz*dz - h*h, 0))
    return (rho - R)**2 + h*h <= r*r
def facet(x0, x1, hy, hz, y0=0.0):  # a diamond-section body from x0 to x1; hy, hz are functions of s in [0,1] (0 at x0)
    s = np.clip((X - x0) / (x1 - x0), 0, 1)
    return (X >= x0) & (X <= x1) & (abs(Y - y0) / np.maximum(hy(s), 1e-4) + abs(Z) / np.maximum(hz(s), 1e-4) <= 1)
def mirror(f):  # build a part for z > 0 and its mirror image
    return f(1) | f(-1)

def sum_parts(parts):
    m = np.zeros_like(X, bool)
    for p in parts: m |= p
    return m

M = {}
# ---------- Unnamed forms ----------
# Systems: shells and carapaces that carry others inside. Rounder than Contact, rounder than Offensive (§5.2).
M['LSV'] = (ell((0,.02,0),(.46,.28,.33)) & (Y > -.1)) | ell((0,-.1,0),(.4,.06,.28)) | ell((.36,-.04,0),(.12,.08,.13)) \
    | (abs(Z) < .012) & ell((0,.02,0),(.47,.29,.34)) | box((-.42,-.12,0),(.06,.05,.09))
M['MSV'] = ell((0,0,0),(.45,.31,.31)) | ntorus((.18,0,0),(1,0,0),.3,.035) | ntorus((-.05,0,0),(1,0,0),.315,.035) | ntorus((-.27,0,0),(1,0,0),.27,.035) \
    | ell((.38,.07,0),(.12,.1,.14)) | ell((-.48,0,.1),(.07,.07,.07)) | ell((-.48,0,-.1),(.07,.07,.07))
M['GSV'] = ell((0,0,0),(.42,.42,.42)) | ntorus((.36,0,0),(1,0,0),.2,.04) | ntorus((-.42,0,0),(1,0,0),.28,.06)
# Contact: wings that search. A crew perch on top, an open sensor element.
M['LCV'] = deck(lambda a: .5-1.0*a, lambda a: -.5+0*a, .6, lambda a: .09*(1-.6*a)) | box((-.32,.1,0),(.08,.08,.06))
M['GCV'] = ell((0,0,0),(.32,.26,.26)) | (box((0,.08,0),(.36,.03,.56)) & (abs(X)/.36 + abs(Z)/.56 <= 1.6)) | (box((-.08,.2,0),(.26,.025,.42)) & (abs(X+.08)/.26 + abs(Z)/.42 <= 1.6))
M['LCU'] = box((0,-.42,0),(.28,.1,.2)) | (abs(Z) <= .04) & (Y >= -.35) & (Y <= .5) & (X <= .2 - .5*(Y+.35)) & (X >= -.15 - .45*(Y+.35)) | disk((-.25,.52,0),.14,.02,'y')
M['GCU'] = ell((0,-.25,0),(.3,.22,.25)) | ((X**2 + Z**2) <= (.14*(1-(Y+.05)/.7))**2) & (Y > -.05) & (Y < .62) | disk((0,.62,0),.18,.02,'y')
# Offensive: predators. Head low, every line raked forward, a weapon reaching past the nose; the LOU the least round, the GOU the roundest of the three.
M['LOU'] = facet(.28, .52, lambda s: .06*(1-s)+.01, lambda s: .07*(1-s)+.01) | rell((.17,.01,0),(1,.15,0),(0,1,0),(.13,.06,.075)) \
    | tcap((.06,0,0),(-.02,0,0),.025,.025) | facet(-.55, -.02, lambda s: .02+.11*np.maximum(np.sin(np.pi*s), 0)**.7, lambda s: .02+.12*np.maximum(np.sin(np.pi*s), 0)**.7) \
    | tcap((-.55,0,0),(-.72,-.04,0),.025,.004) \
    | mirror(lambda k: chain([(.46,-.02,.05*k),(.6,-.03,.12*k),(.72,-.04,.04*k)],[.025,.02,.005])) \
    | mirror(lambda k: rell((-.02,.06,.2*k),(-1,.1,.7*k),(0,1,0),(.3,.014,.09)))
M['ROU'] = rell((-.05,.05,0),(1,-.1,0),(0,1,0),(.36,.17,.19)) | rell((.32,-.04,0),(1,-.2,0),(0,1,0),(.22,.08,.12)) \
    | tcap((.32,-.1,0),(.62,-.12,0),.05,.02) \
    | (abs(Z) < .018) & (Y > .12) & (Y < .12 + .3*np.clip((X + .25)/.25, 0, 1)) & (X < .02 - .4*(Y - .12)) \
    | mirror(lambda k: rell((-.08,-.1,.3*k),(-.7,-.35,.6*k),(0,1,0),(.22,.02,.07))) \
    | tcap((-.4,.03,0),(-.66,.06,0),.08,.02) | (abs(Z) < .015) & (X < -.58) & (X > -.78) & (abs(Y - .05) < .2*(-.58 - X)/.2) \
    | mirror(lambda k: ell((.08,-.02,.17*k),(.05,.04,.04)))
# GOU: a leviathan, rounded and massive, its prow split by an open jaw that glows in its throat
jaw_ = (X > .02) & (abs(Y + .02 - .02*np.clip((X - .02)/.4, 0, 1)) < .015 + .2*np.clip((X - .02)/.45, 0, 1))
M['GOU'] = (rell((.2,-.04,0),(1,-.1,0),(0,1,0),(.36,.22,.27)) & ~jaw_) | rell((-.22,.06,0),(1,.08,0),(0,1,0),(.4,.27,.3)) \
    | tcap((-.55,.04,0),(-.92,.0,0),.17,.03) | mirror(lambda k: rell((-.88,0,.12*k),(-.6,0,.8*k),(0,1,0),(.16,.02,.05))) \
    | sum_parts([tcap((x, .25 + .1*np.exp(-((x + .2)/.35)**2), 0), (x - .12, .45 + .08*np.exp(-((x + .2)/.35)**2), 0), .035, .004) for x in np.linspace(-.6, .2, 7)]) \
    | mirror(lambda k: rell((-.15,-.12,.28*k),(-.6,-.3,.75*k),(0,1,0),(.3,.025,.09))) \
    | sum_parts([tcap((x, -.02 + .2*np.clip((x - .02)/.45, 0, 1) + .03, z), (x + .02, -.02 + .2*np.clip((x - .02)/.45, 0, 1) - .04, z), .018, .003) for x in (.25, .37, .48) for z in (-.1, 0, .1)]) \
    | sum_parts([tcap((x, -.04 - .2*np.clip((x - .02)/.45, 0, 1) - .02, z), (x + .02, -.04 - .2*np.clip((x - .02)/.45, 0, 1) + .05, z), .018, .003) for x in (.25, .37, .48) for z in (-.1, 0, .1)]) \
    | mirror(lambda k: ell((.32,.14,.17*k),(.035,.03,.03)))
# ---------- named Designs ----------
M['Taproot'] = ell((-.02,.1,0),(.36,.24,.3)) | ell((.32,.05,0),(.1,.08,.1)) \
    | mirror(lambda k: chain([(-.1,-.1,.18*k),(.2,-.26,.44*k),(.56,-.36,.42*k),(.74,-.3,.16*k)],[.1,.09,.07,.025]))
# Wanderlust: a moth that flew toward a star and kept going
M['Wanderlust'] = rell((-.05,0,0),(1,0,0),(0,1,0),(.24,.12,.13)) | ell((.2,.02,0),(.08,.075,.085)) \
    | mirror(lambda k: (rell((-.02,.04,.3*k),(-.25,0,1*k),(0,1,0),(.3,.012,.2)) | rell((-.24,.02,.22*k),(-.8,0,.6*k),(0,1,0),(.2,.012,.13))) & (Z*k > .05)) \
    | mirror(lambda k: chain([(.24,.06,.04*k),(.4,.14,.13*k),(.55,.17,.27*k),(.62,.14,.42*k)],[.013,.011,.009,.005])) \
    | mirror(lambda k: sum_parts([chain([(x, y, z*k), (x + .05, y + .03, (z + .07)*k)], [.006, .003]) for x, y, z in [(.3,.1,.07),(.36,.13,.1),(.42,.15,.15),(.48,.16,.2),(.54,.17,.26),(.58,.16,.32)]]))
M['Outrider'] = deck(lambda a: .55 - 1.5*a**1.15, lambda a: -.5 - .47*a**2.2, .64, lambda a: (.017 + .07*np.exp(-(a*.64/.11)**2))*(1-.7*a)) \
    | ell((.3,.05,0),(.1,.05,.08)) | ell((.68,.02,0),(.06,.06,.06))
# Watchfire: a night bird on a branch, wings folded, a great head with two eyes turned toward the dark
M['Watchfire'] = deck(lambda a: .2 - .8*a**1.1, lambda a: -.55 - .2*a**2, .55, lambda a: (.03 + .07*np.exp(-(a*.55/.16)**2))*(1-.6*a)) \
    | ell((-.08,.07,0),(.3,.1,.2)) | ell((.22,.2,0),(.15,.21,.3)) | mirror(lambda k: ell((.35,.22,.13*k),(.07,.1,.1))) \
    | mirror(lambda k: tcap((.2,.36,.2*k),(.08,.56,.3*k),.045,.006)) | mirror(lambda k: chain([(.15,0,.06*k),(.2,-.1,.07*k),(.27,-.14,.05*k)],[.02,.015,.008]))
# Seedfall: a nautilus carrying its young, a coiled chambered shell with a crown of docking arms at its mouth
th_ = np.linspace(0, 8.2, 60); r_ = .05*np.exp(.26*th_); ph_ = -1.047 - (8.2 % (2*np.pi))
sp_ = [(-.08 + r*np.cos(t + ph_), .08 + r*np.sin(t + ph_), 0) for r, t in zip(r_, th_)]
M['Seedfall'] = chain(sp_, list(.55*r_)) \
    | sum_parts([chain([sp_[-1], (sp_[-1][0] + .18 + .1*abs(np.cos(a)), sp_[-1][1] + .22*np.sin(a), .22*np.cos(a)), (sp_[-1][0] + .32, sp_[-1][1] + .26*np.sin(a), .3*np.cos(a))], [.04, .03, .012]) for a in np.linspace(0, 2*np.pi, 7)[:-1]])
# Tradewind: a humpback on a long migration, ribbed belly, pectoral racks as long as the hull is wide, laden
M['Tradewind'] = rell((0,0,0),(1,-.05,0),(0,1,0),(.5,.15,.17)) | rell((.12,-.06,0),(1,0,0),(0,1,0),(.32,.12,.15)) \
    | mirror(lambda k: chain([(.15,-.06,.14*k),(-.05,-.14,.4*k),(-.2,-.18,.58*k)],[.045,.035,.015])) \
    | mirror(lambda k: box((.0,-.15,.36*k),(.05,.04,.04)) | box((-.12,-.17,.48*k),(.045,.035,.035))) \
    | (X < -.45) & (X > -.68) & (abs(Y) < .02) & (abs(Z) < .35*(-.45 - X)/.23 + .03)
# Hearthland: a world carried to a new sky, wearing a tilted ring of gardens, mountain terraces on its upper half
M['Hearthland'] = ell((0,0,0),(.34,.34,.34)) | ntorus((0,0,0),(.34,.94,0),.56,.05) | (ntorus((0,0,0),(.34,.94,0),.56,.09) & (abs(Y - .34*X*.36) < .03)) \
    | ell((-.02,.32,.04),(.2,.08,.2)) | ell((-.02,.38,.04),(.13,.08,.13)) | ell((-.02,.45,.04),(.06,.07,.06)) \
    | ntorus((0,.1,0),(0,0,1),.3,.015) & (Y > .25)
# Plenty: a harbor that sails, a skirt of piers at its waist with ships at every one, and a long wake of containers
hp_ = [(.32 - .9*t, .25*np.sin(np.pi*t)**1.2 - .05 + .35*t**3, 0) for t in np.linspace(0, 1, 24)]
M['Plenty'] = (chain(hp_, [.38*(1 - t)**1.1 + .03 for t in np.linspace(0, 1, 24)]) & ~ell((.5,-.05,0),(.28,.3,.3))) \
    | ntorus((.26,-.05,0),(1,0,0),.33,.04) \
    | sum_parts([box((.36 + .1*i, -.22 + .07*((i*7) % 3), (i % 3 - 1)*.09), (.04, .035, .035)) for i in range(6)])
# Manifest: a walled city on the march, a ram for a prow, a curtain wall of towers along one flank, the city lit behind it
wall_ = (np.sqrt((X + .05)**2 + (Z + .1)**2) > .5) & (np.sqrt((X + .05)**2 + (Z + .1)**2) < .55) & (Z > -.02) & (Y > -.04) & (Y < .2)
M['Manifest'] = ell((0,0,0),(.34,.2,.28)) | (ell((-.02,-.04,0),(.48,.06,.5))) | tcap((.32,0,0),(.78,-.02,0),.13,.02) | wall_ \
    | sum_parts([((X - (-.05 + .52*np.cos(a)))**2 + (Z - (-.1 + .52*np.sin(a)))**2 < .055**2) & (Y > -.04) & (Y < .32) | ell((-.05 + .52*np.cos(a), .33, -.1 + .52*np.sin(a)), (.06, .05, .06)) for a in np.radians([25, 65, 105, 145])]) \
    | ell((-.05,.12,-.18),(.24,.2,.2)) | ell((.12,.08,-.3),(.12,.14,.12)) | ell((-.22,.1,-.32),(.1,.16,.1))
# Vigil: a scorpion over its burrow, claws open, its tail arched over its back with the sting poised
M['Vigil'] = rell((.08,0,0),(1,0,0),(0,1,0),(.22,.06,.14)) & (Y > -.05) | facet(-.42, -.1, lambda s: .05, lambda s: .06 + .05*s) \
    | chain([(-.38,.02,0),(-.5,.18,0),(-.45,.36,0),(-.25,.47,0),(-.04,.46,0),(.1,.38,0)],[.05,.045,.04,.035,.03,.012]) \
    | mirror(lambda k: chain([(.22,0,.1*k),(.38,0,.2*k),(.52,0,.19*k),(.7,0,.12*k)],[.03,.03,.035,.008])) \
    | mirror(lambda k: tcap((.52,0,.19*k),(.66,0,.27*k),.025,.006)) \
    | mirror(lambda k: sum_parts([chain([(x,0,.1*k),(x - .04,.05,.26*k),(x - .09,-.1,.32*k)],[.018,.014,.006]) for x in (.12,.0,-.12)]))
# Tripwire: a trapdoor spider, flat and wide, legs drawn in under the rim of its lid, waiting for the ground to shake
M['Tripwire'] = ((abs(X)/.3 + abs(Z)/.36 <= 1.3) & (abs(X) < .28) & (abs(Z) < .32) & (Y > -.04) & (Y < .03 + .22*np.clip(X/.28,0,1))) \
    | sum_parts([chain([(.2*np.cos(a), 0, .25*np.sin(a)), (.42*np.cos(a), .1, .45*np.sin(a)), (.56*np.cos(a), -.12, .54*np.sin(a))], [.025, .018, .005]) for a in np.radians([20, 55, 120, 160, -20, -55, -120, -160])]) \
    | sum_parts([ell((.27, .02 + .02*j, (i - 1.5)*.035), (.015, .012, .012)) for i in range(4) for j in range(2)])

SIZE = {'L':12.0,'M':19.2,'G':30.7}
HULL = {'LSV':'L','LCV':'L','LCU':'L','LOU':'L','MSV':'M','ROU':'M','GSV':'G','GCV':'G','GCU':'G','GOU':'G',
 'Taproot':'L','Wanderlust':'L','Outrider':'L','Watchfire':'L','Seedfall':'M','Tradewind':'M','Hearthland':'G','Plenty':'G','Manifest':'G','Vigil':'L','Tripwire':'L'}
OF = {'Taproot':'LSV','Wanderlust':'LSV','Outrider':'LCV','Watchfire':'LCV','Seedfall':'MSV','Tradewind':'MSV','Hearthland':'GSV','Plenty':'GSV','Manifest':'GCV','Vigil':'LOU','Tripwire':'LOU'}
