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
# Offensive: warships that hunt. Predator cues as ship hardware, never anatomy (the author, 2026-12-01): a weapon
# reaching past the prow, a low armored brow over a sensor cluster, chines and dorsal armor ridges, a waist ahead
# of the drive, every line raked forward. The LOU the least round, the GOU the roundest of the three (§5.2).
def lou_fore(x0=-.08, x1=.46):  # the chined forebody, a diamond section sharpened to a blade nose
    return facet(x0, x1, lambda s: .075*(1 - s)**.8 + .008, lambda s: .1*(1 - s)**.7 + .008)
def lou_aft(x0=-.56, x1=-.2, h=.085, w=.11):  # the drive section, a heavier faceted block
    return facet(x0, x1, lambda s: h*(.8 + .2*s), lambda s: w*(.75 + .25*s))
def nozzle(p, q, r0, r1): return tcap(p, q, r0, r1)
def ridges(x0, x1, n, y, h, r=.012):  # dorsal armor ridges raked forward
    return sum_parts([tcap((x, y, 0), (x + .5*h, y + h, 0), r, .003) for x in np.linspace(x0, x1, n)])
M['LOU'] = lou_fore() | tcap((-.06,0,0),(-.22,0,0),.035,.035) | lou_aft() \
    | nozzle((-.56,0,0),(-.66,0,0),.045,.06) \
    | facet(.12, .34, lambda s: .03*(1 - s) + .005, lambda s: .07*(1 - s) + .01, y0=.06) \
    | mirror(lambda k: tcap((.2,-.01,.06*k),(.66,-.025,.035*k),.02,.008)) \
    | mirror(lambda k: ell((.1,0,.09*k),(.035,.03,.03))) \
    | mirror(lambda k: (abs(Y) < .012) & (X > -.56) & (X < -.18 - .9*(Z*k - .08)) & (Z*k > .06) & (Z*k < .08 + .55*(X + .56))) \
    | ridges(-.5, -.25, 3, .07, .07) \
    | (abs(Z) < .014) & (Y < 0) & (X > -.5) & (X < .1) & (Y > -.04 - .16*np.clip((X + .5)/.35, 0, 1)*np.clip((.1 - X)/.25, 0, 1))
# ROU: a hunter-killer on the engine's cylinder: a long chined hull, the prow lower than the shoulders, a spinal
# barrel jutting past the prow beneath it, a raked dorsal sensor mast, swept radiator fins, turret blisters, two drives low aft
M['ROU'] = tcap((-.46,.05,0),(.2,.03,0),.14,.11) \
    | facet(.12, .58, lambda s: .1*(1 - s)**.8 + .01, lambda s: .12*(1 - s)**.7 + .01, y0=-.01) \
    | tcap((.25,-.09,0),(.74,-.11,0),.035,.018) | facet(.05, .5, lambda s: .03*(1 - s) + .01, lambda s: .09*(1 - s) + .01, y0=-.09) \
    | (abs(Z) < .016) & (Y > .15) & (Y < .15 + .26*np.clip((X + .3)/.25, 0, 1)) & (X < -.02 - .45*(Y - .15)) \
    | mirror(lambda k: rell((-.2,-.03,.24*k),(-.75,-.15,.65*k),(0,1,0),(.22,.015,.07))) \
    | ell((-.02,.17,0),(.06,.04,.05)) | mirror(lambda k: ell((-.02,.03,.15*k),(.06,.05,.04))) \
    | mirror(lambda k: nozzle((-.44,-.04,.08*k),(-.62,-.05,.09*k),.05,.07)) \
    | ridges(-.42, -.15, 4, .17, .06, .014)
# GOU: a battleship, rounded and massive, its prow split into two armored horns with the spinal gun between them;
# armor ridges down the back, broad flank sponsons with turret rows, a drive bank behind a narrowed neck
M['GOU'] = rell((-.08,.02,0),(1,.03,0),(0,1,0),(.48,.22,.27)) \
    | mirror(lambda k: rell((.46,-.02,.12*k),(1,-.05,-.12*k),(0,1,0),(.36,.12,.07))) \
    | tcap((.15,0,0),(.9,-.01,0),.065,.05) \
    | mirror(lambda k: rell((-.12,-.05,.25*k),(1,0,.1*k),(0,1,0),(.36,.08,.1))) \
    | mirror(lambda k: sum_parts([ell((x,.05,.31*k - .05*k*x),(.035,.035,.03)) for x in (-.36,-.2,-.04,.12)])) \
    | sum_parts([box((x,.24 - .1*((x + .1)/.5)**2,0),(.05,.03,.06)) for x in (-.4,-.25,-.1,.05,.2)]) \
    | ridges(-.46, .2, 6, .21, .06, .02) \
    | tcap((-.5,.02,0),(-.66,.01,0),.16,.12) \
    | sum_parts([nozzle((-.64,.01 + .09*np.sin(a),.09*np.cos(a)),(-.82,.01 + .11*np.sin(a),.11*np.cos(a)),.05,.065) for a in np.radians([90,18,162,234,306])])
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
# Vigil: the LOU hull with its magazine tower raised and swept forward, the box launcher on top aimed over the prow;
# two sensor prongs spread wide at the nose
M['Vigil'] = lou_fore(-.05, .38) | tcap((-.04,0,0),(-.16,0,0),.035,.035) | lou_aft(-.5, -.14, .09, .1) \
    | nozzle((-.5,0,0),(-.6,0,0),.045,.06) \
    | facet(-.36, -.12, lambda s: .03 + .0*s, lambda s: .035, y0=.08) | tcap((-.3,.08,0),(-.16,.34,0),.05,.035) | box((.0,.36,0),(.17,.04,.04)) \
    | mirror(lambda k: tcap((.18,0,.06*k),(.52,-.01,.13*k),.022,.008)) \
    | mirror(lambda k: (abs(Y) < .012) & (X > -.5) & (X < -.12 - .9*(Z*k - .08)) & (Z*k > .06) & (Z*k < .08 + .5*(X + .5))) \
    | ridges(-.12, .2, 4, .06, .05)
# Tripwire: a low wide arrowhead slab under a raised armored hatch, a launcher sponson on each flank,
# four sensor spars angled down from the sponsons, two drives aft
M['Tripwire'] = ((abs(Z) < .3*np.clip((.44 - X)/.5, 0, 1)) & (X > -.42) & (abs(Y) < .045 - .05*abs(Z))) \
    | ((abs(Z) < .1*np.clip((.42 - X)/.25, 0, 1.3)) & (X > -.1) & (X < .4) & (Y > .03 + .25*(X + .1)) & (Y < .06 + .25*(X + .1))) \
    | mirror(lambda k: box((-.08,.02,.33*k),(.24,.08,.05))) | mirror(lambda k: box((.13,.05,.33*k),(.06,.05,.04))) \
    | mirror(lambda k: chain([(.1,-.02,.36*k),(.3,-.09,.46*k)],[.016,.004]) | chain([(-.1,-.02,.37*k),(.06,-.1,.52*k)],[.016,.004])) \
    | mirror(lambda k: nozzle((-.42,0,.1*k),(-.52,0,.11*k),.035,.05)) \
    | sum_parts([ell((.27, .07, (i - 1.5)*.04), (.012, .012, .012)) for i in range(4)])

SIZE = {'L':12.0,'M':19.2,'G':30.7}
HULL = {'LSV':'L','LCV':'L','LCU':'L','LOU':'L','MSV':'M','ROU':'M','GSV':'G','GCV':'G','GCU':'G','GOU':'G',
 'Taproot':'L','Wanderlust':'L','Outrider':'L','Watchfire':'L','Seedfall':'M','Tradewind':'M','Hearthland':'G','Plenty':'G','Manifest':'G','Vigil':'L','Tripwire':'L'}
OF = {'Taproot':'LSV','Wanderlust':'LSV','Outrider':'LCV','Watchfire':'LCV','Seedfall':'MSV','Tradewind':'MSV','Hearthland':'GSV','Plenty':'GSV','Manifest':'GCV','Vigil':'LOU','Tripwire':'LOU'}
