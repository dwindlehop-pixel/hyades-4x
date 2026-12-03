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
def disk(c, rad, th, axis):  # flat disk normal to axis
    dx, dy, dz = X-c[0], Y-c[1], Z-c[2]
    a, b, n = {'x': (dy, dz, dx), 'y': (dx, dz, dy), 'z': (dx, dy, dz)}[axis]
    return (a*a + b*b <= rad*rad) & (abs(n) <= th)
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


# ---------- ship parts (round 4) ----------
# The reference images (Stars! Supernova Genesis ship designer) read as spaceships in clay because they are
# assembled from parts: pressure hulls, tanks, armor plates, struts and drive bells. Every form below is built
# from these (the author, 2026-12-01), arranged by its family's touch points (round 8, below).
def cyl(p, q, r):  # a cylinder with flat ends
    p = np.array(p, np.float32); q = np.array(q, np.float32); d = q - p; L2 = float(d @ d)
    t = ((X-p[0])*d[0] + (Y-p[1])*d[1] + (Z-p[2])*d[2]) / L2
    tc = np.clip(t, 0, 1)
    return (t >= 0) & (t <= 1) & ((X-p[0]-tc*d[0])**2 + (Y-p[1]-tc*d[1])**2 + (Z-p[2]-tc*d[2])**2 <= r*r)
def bell(p, q, r0, r1): return tcap(p, q, r0, r1)  # a drive bell flaring from r0 to r1
def strut(p, q, r=.014): return seg(p, q, r)
def sail(xa, xf, y0, h, sweep=.4, taper=.6, z0=0.0, down=False, th=.012, rib=.09):
    # a plated sail panel in the x-y plane (the Tempest's way to stand tall, in place of a mast): a framed plate
    # rising h from y0 (or hanging if down), swept back by sweep per unit height, its chord tapering to taper
    yp = (y0 - Y) if down else (Y - y0); t = np.clip(yp / h, 0, 1)
    front = xf - sweep*yp; back = xa - sweep*yp + (1 - taper)*(xf - xa)*t
    inside = (yp >= 0) & (yp <= h) & (X <= front) & (X >= back)
    frame = (X > front - .03) | (X < back + .03) | (yp > h - .03) | (np.mod(yp, rib) < .016)
    return inside & ((abs(Z - z0) <= th) | (frame & (abs(Z - z0) <= 2*th)))
def bank(c, k, w=.05, h=.04, d=.035, n=2):  # a missile launcher bank on the k flank: a boxy block whose top
    # carries an n x n grid of raised cell lids (missiles are reloaded slowly, so a ship carries many cells)
    x, y, z = c
    cells = sum_parts([box((x + (i - (n - 1)/2)*w*.9, y + h + .008, z + (j - (n - 1)/2)*d*.9), (w*.35, .008, d*.33)) for i in range(n) for j in range(n)])
    return box((x, y, z), (w, h, d)) | box((x - w*.2, y - h*.3, z + .4*d*k), (w*.8, h*.6, d*.7)) | cells
def turret(c, r=.03, aim=.12):  # a short drum with one barrel forward
    return cyl((c[0], c[1] - r*.6, c[2]), (c[0], c[1] + r*.6, c[2]), r) | seg(c, (c[0] + aim, c[1], c[2]), r*.3)

# ---------- family touch points (round 8, visual design §5.3.1) ----------
# A family keeps one set of touch points at every size, the way an EVE Online faction does (CCP, "Iconic Ships
# Reimagined - The Minmatar Rupture", 2017): a silhouette gesture, a construction, armor, windows, drives, weapons.
# Systems: an enclosed swollen body, raised bands, a glazed gallery at the bow, a collar of bells, pods on struts.
def sv_body(c, r, L=0.0):  # a sphere (L = 0) or a capsule whose straight part runs 2L along x
    if L <= 0: return ell(c, (r, r, r))
    return cyl((c[0] - L, c[1], c[2]), (c[0] + L, c[1], c[2]), r) | ell((c[0] + L, c[1], c[2]), (r*.9, r, r)) | ell((c[0] - L, c[1], c[2]), (r*.9, r, r))
def sv_bands(c, r, L, xs, th=.03):  # raised bands round the body at the given x offsets from its center
    def rad(dx):
        e = max(abs(dx) - L, 0.0); return r*np.sqrt(max(1 - (e/(r*.9 if L > 0 else r))**2, 0)) + .012
    return sum_parts([ntorus((c[0] + dx, c[1], c[2]), (1,0,0), rad(dx), th) for dx in xs])
def sv_gallery(c, r, L):  # a glazed brow over the bow
    return ell((c[0] + L + r*.45, c[1] + r*.42, c[2]), (r*.42, r*.32, r*.62))
def sv_collar(x, c, r, n, rot=90):  # a neck behind the body, a ring, and n bells set radially
    a = np.radians(rot + np.arange(n)*360/n); x1 = x - .6*r
    return cyl((x, c[1], c[2]), (x1, c[1], c[2]), r*.75) | ntorus((x1, c[1], c[2]), (1,0,0), r*.72, r*.12) \
        | sum_parts([bell((x1, c[1] + .45*r*np.sin(t), c[2] + .45*r*np.cos(t)), (x1 - .5*r, c[1] + .55*r*np.sin(t), c[2] + .55*r*np.cos(t)), .22*r, .32*r) for t in a])
def sv_pod(attach, c, r, L, sr=.025):  # a pod hung on a strut
    return strut(attach, c, sr) | sv_body(c, r, L)
# Contact (vehicles and units alike): a swept wing, lying flat on a vehicle and standing upright on a unit, a crew
# island, an open sensor element, nacelles faired into the trailing edge.
def wing(apex, span, chord, sweep, th, tip=.25, up=False):
    # planform in (along x, across s): leading edge apex - sweep*s, chord tapering to tip*chord; thickness th tapering
    s = (Y - apex[1]) if up else np.abs(Z - apex[2]); t = (Z - apex[2]) if up else (Y - apex[1])
    a = np.clip(s/span, 0, 1); xl = apex[0] - sweep*s; xt = xl - chord*(1 - (1 - tip)*a)
    c = np.clip((xl - X)/np.maximum(xl - xt, 1e-4), 0, 1); h = th*(1 - .6*a)*np.maximum(np.sin(np.pi*c), 0)**.6
    return (s >= 0) & (s <= span) & (X <= xl) & (X >= xt) & (t <= h) & (t >= -.5*h)
def cv_nacelle(c, r, L=.12):  # a nacelle faired into a trailing edge, its bell aft
    return ell(c, (L, r, r)) | bell((c[0] - L*.8, c[1], c[2]), (c[0] - L*1.4, c[1], c[2]), r*.7, r)
def cv_island(c, h=(.06,.04,.04)):  # the crew island: a block with a lit brow
    return box(c, h) | box((c[0] - h[0]*.2, c[1] + h[1]*1.6, c[2]), (h[0]*.5, h[1]*.6, h[2]*.8))
# Offensive: a wedge of angular armor (an inverted pyramid in section, the prow lower than the shoulders), a spinal
# weapon past the prow, batteries in rows along the flanks, a dorsal sail aft, a flat stern with bells in a row, a keel.
def ou_wedge(x0, x1, w, ht, hb, y0=0.0, drop=.6):
    s = np.clip((X - x0)/(x1 - x0), 0, 1)
    W = w*np.where(s < .45, 1.0, ((1 - s)/.55)**.8) + .006
    yc = y0 - drop*hb*s**1.5; top = ht*np.where(s < .45, 1.0, ((1 - s)/.55)**.9) + .004; bot = hb*np.where(s < .45, 1.0, ((1 - s)/.55)**.6) + .004
    up = (Y >= yc) & (Y <= yc + top) & (np.abs(Z) <= W*(1 - .35*(Y - yc)/np.maximum(top, 1e-4)))
    dn = (Y < yc) & (Y >= yc - bot) & (np.abs(Z) <= W*(1 - (yc - Y)/np.maximum(bot, 1e-4)))
    return (X >= x0) & (X <= x1) & (up | dn)
def ou_stern(x, y, zs, r):  # bells in a row across a flat stern
    return sum_parts([bell((x, y, z), (x - 1.3*r, y, z), .7*r, r) for z in zs])
def ou_battery(xs, y, z, kind='turret', **kw):  # a row of turrets or launcher banks along a flank
    return sum_parts([turret((x, y, z), **kw) for x in xs]) if kind == 'turret' else sum_parts([bank((x, y, z), np.sign(z), **kw) for x in xs])
def keel(x0, x1, y, h):  # a ventral keel plate
    return (np.abs(Z) < .012) & (Y < y) & (X > x0) & (X < x1) & (Y > y - h*np.clip((X - x0)/(.3*(x1 - x0)), 0, 1)*np.clip((x1 - X)/(.4*(x1 - x0)), 0, 1))
def fin(k, y, z0, z1, aft, fore, th=.01):  # a flat radiator fin on the k flank from z0 to z1 out; aft and fore give
    d = Z*k - z0                               # its trailing and leading edges as x against the distance d past z0
    return (abs(Y - y) < th) & (d > 0) & (Z*k < z1) & (X > aft(d)) & (X < fore(d))

# ---------- the forms (round 8) ----------
# Each form is a function of b, the scale of its primary mass (body, wing thickness or wedge). B holds the b that puts
# the form in its hull's roundness tier (§5.2, experiments §D.68.4), found by bisection with roundness.eta.
FORM = {}
def form(f): FORM[f.__name__] = f; return f
# --- Systems ---
@form
def LSV(b):
    r = .13*b
    return sv_body((0,0,0), r, .16) | sv_bands((0,0,0), r, .16, (-.12, .08)) | sv_gallery((0,0,0), r, .16) | sv_collar(-.16 - .85*r, (0,0,0), r, 3) \
        | mirror(lambda k: sv_pod((0,.06,.1*k), (0,.2,.38*k), .065, .08) | fin(k, -.02, .1, .43, lambda d: -.4, lambda d: -.18 - .5*d)) \
        | sail(-.42, -.24, .1, .2, .5, .5)
@form
def Taproot(b):
    r = .16*b
    return sv_body((0,.02,0), r, .12) | sv_bands((0,.02,0), r, .12, (-.1, .1)) | sv_gallery((0,.02,0), r, .12) | sv_collar(-.12 - .85*r, (0,.02,0), r, 3) \
        | box((.02,-.17,0),(.13,.06,.09)) | mirror(lambda k: strut((-.02,-.08,.1*k),(.14,-.24,.32*k),.025) | cyl((.12,-.26,.33*k),(.6,-.3,.33*k),.055) | disk((.62,-.3,.33*k),.11,.022,'x'))
@form
def Wanderlust(b):
    r = .09*b
    return sv_body((-.06,0,0), r, .14) | sv_bands((-.06,0,0), r, .14, (-.08,)) | sv_gallery((-.06,0,0), r, .14) | sv_collar(-.2 - .85*r, (0,0,0), r, 3) \
        | tcap((.18,0,0),(.66,0,0),.035,.022) | rell((.7,0,0),(1,0,0),(0,1,0),(.07,.04,.05)) \
        | mirror(lambda k: strut((-.08,.03,.07*k),(-.08,.08,.16*k)) | ((Z*k > .14) & (Z*k < .62) & (X > -.42 + .3*(Z*k - .14)) & (X < .02 - .25*(Z*k - .14)) & (abs(Y - .06 - .38*(Z*k - .14)) < .012)))
@form
def MSV(b):
    r = .3*b
    return sv_body((0,0,0), r) | sv_bands((0,0,0), r, 0, (-.16*b, 0, .16*b)) | cyl((r - .06,.02,0),(.6,.02,0),.1) | ell((.6,.06,0),(.08,.08,.1)) \
        | sv_collar(-.86*r, (0,0,0), .2, 3) | sv_pod((-.1,-.15,.2), (-.02,-.26,r + .1), .09, .32) | sail(-.62, -.28, .12, .3, .5, .55) | sail(-.6, -.36, -.12, .18, .5, .55, down=True)
@form
def Seedfall(b):
    r = .2*b
    return sv_body((0,0,0), r, .22) | sv_bands((0,0,0), r, .22, (-.2, .2)) | sv_gallery((0,0,0), r, .22) | ntorus((-.02,0,0),(1,0,0),.42,.055) \
        | sum_parts([strut((-.02,0,0),(-.02,.42*np.sin(a),.42*np.cos(a)),.022) for a in np.radians([45,135,225,315])]) \
        | sum_parts([strut((.42,0,0),(.58,.2*np.sin(a),.2*np.cos(a)),.018) | ell((.6,.21*np.sin(a),.21*np.cos(a)),(.05,.04,.04)) for a in np.linspace(0, 2*np.pi, 7)[:-1]]) \
        | sv_collar(-.22 - .9*r, (0,0,0), .17, 3)
@form
def Tradewind(b):  # a banded hull riding a deck of containers
    r = .14*b; c = (0,.06,0)
    return sv_body(c, r, .3) | sv_bands(c, r, .3, (-.2, 0, .2)) | sv_gallery(c, r, .3) | sv_collar(-.3 - .85*r, c, r, 3) \
        | box((0, -r*.2 - .1, 0), (.36, .012, .42)) | sum_parts([box((x, -r*.2 - .05, z), (.075, .04, .075)) for x in (-.27,-.09,.09,.27) for z in (-.33,-.17,.17,.33)]) \
        | mirror(lambda k: sum_parts([strut((x,.0,.06*k),(x,-r*.2 - .1,.2*k),.02) for x in (-.2, .2)])) | sail(-.62, -.36, .16, .28, .5, .5)
@form
def GSV(b):
    r = .4*b
    return sv_body((.14,0,0), r) | sv_bands((.14,0,0), r, 0, (-.2*b, 0, .2*b)) | ntorus((.14 + .85*r,0,0),(1,0,0),.5*r,.04) \
        | cyl((-.2,0,0),(-.62,0,0),.15) | ntorus((-.42,0,0),(1,0,0),.16,.03) | sv_collar(-.62, (0,0,0), .24, 4, 45) \
        | sail(-.78, -.1, .14, .36, .45, .5) | sail(-.74, -.2, -.14, .26, .45, .5, down=True)
@form
def Hearthland(b):
    r = .34*b
    return sv_body((0,0,0), r) | sv_bands((0,0,0), r, 0, (-.17*b, .17*b)) | ntorus((0,0,0),(.71,.71,0),.62,.05) \
        | sum_parts([strut((0,0,0),(.62*np.cos(a)*.71, .62*np.cos(a)*(-.71), .62*np.sin(a)),.022) for a in np.radians([0,90,180,270])]) \
        | ell((.05,.88*r,.05),(.14,.1,.14)) | ell((-.12,.88*r,-.08),(.1,.08,.1)) | ell((.1,.76*r,-.16),(.08,.07,.08)) | sv_collar(-.88*r, (0,0,0), .22, 3)
@form
def Plenty(b):
    c = (0,0,0); r = .3*b
    return sv_body(c, r, .14) | sv_bands(c, r, .14, (-.12, .06)) | ntorus((.14 + .75*r,0,0),(1,0,0),.8*r,.05) \
        | sum_parts([box((.14 + .8*r + .07*i, -.12 + .12*j, (k - 1)*.12), (.035, .05, .05)) for i in range(2) for j in range(3) for k in range(3) if (i + j + k) % 2 == 0]) \
        | sv_collar(-.14 - .85*r, c, .2, 3) | mirror(lambda k: sv_pod((-.05,-.1,.2*k), (-.05,-.16,(r + .14)*k), .08, .22)) | sail(-.68, -.4, .12, .28, .5, .55)
# --- Contact ---
@form
def LCV(b): return wing((.5,0,0), .6, 1.0, .9, .075*b) | cv_island((-.3,.1,0)) | mirror(lambda k: cv_nacelle((-.42,.0,.2*k), .04))
@form
def Outrider(b):
    return deck(lambda a: .55 - 1.5*a**1.15, lambda a: -.5 - .47*a**2.2, .64, lambda a: (.017*b + .07*b*np.exp(-(a*.64/.11)**2))*(1-.7*a)) \
        | ell((.3,.05,0),(.1,.05,.08)) | ell((.68,.02,0),(.06,.06,.06)) | mirror(lambda k: cv_nacelle((-.4,.0,.16*k), .035))
@form
def Watchfire(b):
    return wing((.2,0,0), .55, .75, .8, .1*b) \
        | cv_island((-.08,.1,0),(.16,.05,.08)) | strut((.08,.06,0),(.16,.18,0),.03) | cyl((.18,.2,-.38),(.18,.2,.38),.06) \
        | mirror(lambda k: disk((.24,.2,.38*k),.14,.02,'x') | sail(-.3, -.06, .1, .2, .6, .5, z0=.1*k)) \
        | turret((-.02,-.02,-.36)) | mirror(lambda k: cv_nacelle((-.48,.0,.14*k), .04))
@form
def LCU(b):
    return box((-.04,-.42,0),(.26,.06,.1)) | wing((.16,-.36,0), .85, .5, .42, .07*b, tip=.45, up=True) | cv_island((.16,-.32,0)) \
        | mirror(lambda k: cv_nacelle((-.28,-.42,.1*k), .045)) | rell((-.2,.5,0),(1,-.2,0),(0,1,0),(.13,.03,.13))
@form
def GCV(b):
    return rell((-.02,0,0),(1,0,0),(0,1,0),(.44*b,.22*b,.26*b)) | wing((.62,0,0), .6, 1.2, 1.0, .07) | cv_island((-.2,.24,.3),(.1,.06,.04)) \
        | mirror(lambda k: cv_nacelle((-.56,.0,.12*k), .06) | cv_nacelle((-.62,.0,.36*k), .045))
@form
def GCU(b):  # the GCV's swept wing stood upright on a round core, the island at its foot and a dish at its tip
    return rell((0,-.24,0),(1,0,0),(0,1,0),(.38*b,.26*b,.3*b)) | wing((.22,-.1,0), .72, .62, .5, .1, tip=.4, up=True) | cv_island((.24,.02,0),(.08,.05,.05)) \
        | mirror(lambda k: cv_nacelle((-.36,-.26,.16*k), .07)) | disk((-.16,.64,0),.17,.03,'y') | wing((.1,-.4,0), .26, .5, .5, .08, tip=.5)
@form
def Manifest(b):
    return ell((0,0,0),(.34*b,.2*b,.28*b)) | wing((.4,-.02,0), .5, .95, .9, .06) | facet(.3, .82, lambda s: .1*(1 - s) + .01, lambda s: .14*(1 - s) + .01, y0=-.02) | box((-.05,.08,.44),(.36,.06,.03)) \
        | sum_parts([cyl((x,-.04,.44),(x,.24,.44),.05) | seg((x,.2,.44),(x + .16,.2,.44),.014) for x in (-.36,-.12,.12,.34)]) \
        | ell((-.08,.1,-.2),(.16,.14,.14)) | ell((.14,.06,-.3),(.09,.1,.09)) | ell((-.28,.06,-.34),(.08,.11,.08)) \
        | mirror(lambda k: cv_nacelle((-.5,-.02,.2*k), .05))
# --- Offensive ---
@form
def LOU(b):
    return ou_wedge(-.42, .46, .085*b, .05*b, .08*b) | mirror(lambda k: seg((.2,-.03,.05*k),(.66,-.05,.035*k),.014)) \
        | mirror(lambda k: ou_battery((-.12, .04), .02, (.085*b)*k, r=.022, aim=.07)) | sail(-.38, -.16, .05*b, .2, .6, .5) \
        | ou_stern(-.42, 0, (-.04, .04), .035) | keel(-.4, .1, -.06*b, .1) | mirror(lambda k: fin(k, 0, .07, .22, lambda d: -.36 + .8*d, lambda d: .18 - 1.2*d))
@form
def Vigil(b):
    return ou_wedge(-.38, .4, .085*b, .05*b, .08*b) | mirror(lambda k: seg((.15,-.02,.055*k),(.56,-.03,.12*k),.014)) \
        | sail(-.36, -.06, .05*b, .3, -.3, .7) | mirror(lambda k: ou_battery((-.17, -.04, .09), -.005, (.03 + .08*b)*k, kind='bank', w=.045, h=.04, d=.04)) \
        | ou_stern(-.38, 0, (-.04, .04), .035) | keel(-.36, .1, -.06*b, .1) | mirror(lambda k: fin(k, 0, .1, .3, lambda d: -.36 + .8*d, lambda d: .02 - d))
@form
def Tripwire(b):
    return ((abs(Z) < .3*np.clip((.44 - X)/.5, 0, 1)) & (X > -.42) & (abs(Y) < (.045 - .05*abs(Z))*b)) \
        | ((abs(Z) < .1*np.clip((.42 - X)/.25, 0, 1.3)) & (X > -.1) & (X < .4) & (Y > .03 + .25*(X + .1)) & (Y < .06 + .25*(X + .1))) \
        | mirror(lambda k: cyl((-.32,.0,.33*k),(.2,.0,.33*k),.05) | ou_battery((-.22, -.06, .1), .03, .33*k, kind='bank', w=.06, h=.045, d=.05) | strut((-.1,0,.2*k),(-.1,.02,.3*k),.02)) \
        | mirror(lambda k: seg((.15,-.02,.37*k),(.32,-.09,.46*k),.012) | seg((-.25,-.02,.37*k),(-.4,-.09,.48*k),.012)) \
        | ou_stern(-.42, 0, (-.1, .1), .035) | sail(-.4, -.24, .03, .12, .6, .5)
@form
def ROU(b):
    return ou_wedge(-.5, .62, .15*b, .09*b, .13*b) | cyl((.3,-.08,0),(.78,-.1,0),.026) \
        | sail(-.46, -.12, .08*b, .28, .7, .5) | mirror(lambda k: ou_battery((-.24, -.06, .12), .02, .14*b*k, r=.03, aim=.1)) | turret((.04,.1*b,0),.035,.14) \
        | ou_stern(-.5, 0, (-.08, 0, .08), .045) | keel(-.48, .2, -.1*b, .1) | mirror(lambda k: fin(k, -.02, .14, .42, lambda d: -.5, lambda d: -.2 - .6*d, .012))
@form
def GOU(b):
    return rell((-.08,.02,0),(1,.03,0),(0,1,0),(.48,.2*b,.25*b)) \
        | mirror(lambda k: facet(.2, .76, lambda s: .13*(1 - s)**.6 + .02, lambda s: .08*(1 - s)**.6 + .01, y0=-.02) & (Z*k > .03) & (abs(Z) < .2)) \
        | cyl((.15,0,0),(.9,-.01,0),.05) \
        | mirror(lambda k: cyl((-.5,-.06,.3*k),(.26,-.06,.3*k),.085) | strut((-.1,-.04,.2*k),(-.1,-.06,.28*k),.03) | ou_battery((-.36,-.18,0,.18), .04, .3*k, r=.035, aim=.1)) \
        | box((-.3,.23,0),(.14,.04,.08)) | box((-.32,.3,0),(.08,.04,.05)) | sail(-.62, -.3, .28, .3, .6, .5) | sail(-.6, -.32, -.18, .18, .6, .5, down=True) \
        | ou_battery((-.06, .12), .21, 0, r=.04, aim=.14) | box((-.56,.0,0),(.06,.12,.22)) | ou_stern(-.62, 0, (-.16,-.08,0,.08,.16), .05) \
        | mirror(lambda k: fin(k, -.06, .38, .5, lambda d: -.46, lambda d: -.1 - .8*d, .012))

# The roundness tier of each form (1 roundest), and the b that meets it. Every form sits in the tier of its hull's
# engine eta (§5.1): a named Design is held to its hull's place in the order, like the hull's own Unnamed form.
TIER = {'GSV':1,'Hearthland':1,'Plenty':1,'MSV':2,'Seedfall':2,'Tradewind':2,'GCV':3,'GCU':3,'Manifest':3,'GOU':4,
        'LSV':5,'Taproot':5,'Wanderlust':5,'LCV':6,'LCU':6,'Outrider':6,'Watchfire':6,'ROU':7,'LOU':8,'Vigil':8,'Tripwire':8}
B = {'GSV': 0.769, 'Hearthland': 1.058, 'Plenty': 0.824, 'MSV': 0.824, 'Seedfall': 1.253, 'Tradewind': 1.377, 'GCV': 0.974,
     'GCU': 0.781, 'Manifest': 1.000, 'GOU': 0.963, 'LSV': 0.631, 'Taproot': 0.765, 'Wanderlust': 1.343, 'LCV': 1.349,
     'LCU': 1.093, 'Outrider': 1.437, 'Watchfire': 1.386, 'ROU': 0.691, 'LOU': 0.518, 'Vigil': 0.469, 'Tripwire': 1.029}
M = {k: f(B[k]) for k, f in FORM.items()}

SIZE = {'L':12.0,'M':19.2,'G':30.7}
HULL = {'LSV':'L','LCV':'L','LCU':'L','LOU':'L','MSV':'M','ROU':'M','GSV':'G','GCV':'G','GCU':'G','GOU':'G',
 'Taproot':'L','Wanderlust':'L','Outrider':'L','Watchfire':'L','Seedfall':'M','Tradewind':'M','Hearthland':'G','Plenty':'G','Manifest':'G','Vigil':'L','Tripwire':'L'}
OF = {'Taproot':'LSV','Wanderlust':'LSV','Outrider':'LCV','Watchfire':'LCV','Seedfall':'MSV','Tradewind':'MSV','Hearthland':'GSV','Plenty':'GSV','Manifest':'GCV','Vigil':'LOU','Tripwire':'LOU'}

