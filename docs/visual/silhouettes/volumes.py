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
# assembled from parts: pressure hulls, tanks, armor cowls, struts, trusses and drive bells. Every form below
# is built from these; a lineage shows only in the gesture (the author, 2026-12-01).
def cyl(p, q, r):  # a cylinder with flat ends
    p = np.array(p, np.float32); q = np.array(q, np.float32); d = q - p; L2 = float(d @ d)
    t = ((X-p[0])*d[0] + (Y-p[1])*d[1] + (Z-p[2])*d[2]) / L2
    tc = np.clip(t, 0, 1)
    return (t >= 0) & (t <= 1) & ((X-p[0]-tc*d[0])**2 + (Y-p[1]-tc*d[1])**2 + (Z-p[2]-tc*d[2])**2 <= r*r)
def cowl(x0, x1, yc, R, th, ymin, zc=0.0):  # a curved armor plate: part of a cylindrical shell about the x axis
    rho = np.sqrt((Y - yc)**2 + (Z - zc)**2)
    return (X >= x0) & (X <= x1) & (rho <= R) & (rho >= R - th) & (Y - yc >= ymin*R)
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

M = {}
# Kept from earlier rounds: the LCV and GCV Unnamed forms, and Outrider (accepted by the author).
M['LCV'] = deck(lambda a: .5-1.0*a, lambda a: -.5+0*a, .6, lambda a: .075*(1-.6*a)) | box((-.32,.085,0),(.08,.08,.06))
M['GCV'] = rell((-.02,0,0),(1,0,0),(0,1,0),(.48,.25,.27)) \
    | mirror(lambda k: box((.0,.06,.44*k),(.52,.045,.13)) & (X < .52 - .8*(Z*k - .33))) | box((-.16,.165,.49),(.12,.06,.04)) | box((-.18,.255,.49),(.06,.03,.035)) \
    | mirror(lambda k: bell((-.42,0,.1*k),(-.56,0,.11*k),.05,.07) | bell((-.5,.06,.44*k),(-.62,.06,.44*k),.035,.05)) \
    | mirror(lambda k: sum_parts([box((x,.06,.3*k),(.05,.035,.06)) for x in (-.24,.12)]))
M['LCU'] = cyl((-.3,-.42,0),(.24,-.42,0),.1) | box((-.02,-.34,0),(.2,.05,.13)) | ell((.26,-.38,0),(.08,.07,.08)) \
    | mirror(lambda k: bell((-.3,-.44,.06*k),(-.42,-.44,.07*k),.04,.06)) \
    | sail(-.24, .16, -.3, .85, .42, .5, th=.02) | rell((-.38,.55,0),(1,-.2,0),(0,1,0),(.13,.03,.13))
M['GCU'] = ell((0,-.3,0),(.3,.22,.3)) | ntorus((0,-.3,0),(0,1,0),.29,.035) | cyl((0,-.14,0),(0,.142,0),.15) | cyl((0,.142,0),(0,.384,0),.11) \
    | cyl((0,.384,0),(0,.6,0),.08) | ntorus((0,.142,0),(0,1,0),.17,.03) | ntorus((0,.384,0),(0,1,0),.13,.025) | disk((0,.62,0),.16,.03,'y') \
    | sum_parts([bell((.12*np.cos(a),-.48,.12*np.sin(a)),(.14*np.cos(a),-.62,.14*np.sin(a)),.045,.065) for a in np.radians([0,120,240])]) \
    | sum_parts([(abs(-np.sin(a)*X + np.cos(a)*Z) < .06*(1 - .5*np.clip((np.cos(a)*X + np.sin(a)*Z)/.52, 0, 1))) & (np.cos(a)*X + np.sin(a)*Z > .08) & (np.cos(a)*X + np.sin(a)*Z < .52 - .5*(Y + .16)) & (Y > -.2) & (Y < .4) for a in np.radians([90,210,330])])
def lou_fore(x0=-.08, x1=.46):  # the chined forebody, a diamond section sharpened to a blade nose
    return facet(x0, x1, lambda s: .075*(1 - s)**.8 + .008, lambda s: .1*(1 - s)**.7 + .008)
M['Outrider'] = deck(lambda a: .55 - 1.5*a**1.15, lambda a: -.5 - .47*a**2.2, .64, lambda a: (.017 + .07*np.exp(-(a*.64/.11)**2))*(1-.7*a)) \
    | ell((.3,.05,0),(.1,.05,.08)) | ell((.68,.02,0),(.06,.06,.06))

# ---------- round 4: every form assembled from ship parts ----------
# Systems: pressure hulls and tanks under curved armor cowls; the roundest family.
M['LSV'] = cyl((-.32,0,0),(.3,0,0),.1) | (cowl(-.12, .3, 0, .15, .04, -.1) & (abs(Z) > .012)) | ell((.36,.0,0),(.09,.09,.1)) \
    | mirror(lambda k: cyl((-.06,.0,.1*k),(-.06,.18,.4*k),.0675) | ell((-.06,.18,.4*k),(.075,.075,.075))) \
    | mirror(lambda k: bell((-.3,0,.3*k),(-.42,0,.3*k),.05,.07)) | bell((-.34,0,0),(-.46,0,0),.06,.09) | sail(-.3, -.04, .14, .22, .5, .5) \
    | mirror(lambda k: (abs(Y + .02) < .01) & (Z*k > .1) & (Z*k < .32) & (X > -.32) & (X < -.12 - .5*(Z*k - .1)))
M['Taproot'] = cyl((-.3,.02,0),(.2,.02,0),.14) | (cowl(-.34, .2, .02, .2, .045, -.1) & (abs(Z) > .012)) | ell((.26,.0,0),(.09,.09,.1)) \
    | box((.02,-.17,0),(.13,.06,.09)) | bell((-.32,.02,0),(-.46,.02,0),.06,.1) \
    | mirror(lambda k: strut((-.02,-.08,.1*k),(.14,-.24,.32*k),.025) | cyl((.12,-.26,.33*k),(.6,-.3,.33*k),.055) | disk((.62,-.3,.33*k),.11,.022,'x'))
M['Wanderlust'] = cyl((-.24,0,0),(.12,0,0),.09) | ell((.18,.0,0),(.08,.08,.08)) | bell((-.26,0,0),(-.38,0,0),.05,.08) \
    | tcap((.22,0,0),(.66,0,0),.035,.022) | rell((.7,0,0),(1,0,0),(0,1,0),(.07,.04,.05)) \
    | mirror(lambda k: strut((-.08,.03,.07*k),(-.08,.08,.16*k)) | ((Z*k > .14) & (Z*k < .62) & (X > -.42 + .3*(Z*k - .14)) & (X < .02 - .25*(Z*k - .14)) & (abs(Y - .06 - .38*(Z*k - .14)) < .012)))
M['MSV'] = ell((0,0,0),(.3,.29,.29)) | sum_parts([ntorus((x,0,0),(1,0,0),.29*np.sqrt(max(1 - (x/.32)**2, 0)) + .02,.035) for x in (-.16,0,.16)]) \
    | cyl((.24,.02,0),(.62,.02,0),.1) | ell((.62,.06,0),(.06,.07,.08)) | cyl((-.28,0,0),(-.56,0,0),.13) \
    | sum_parts([bell((-.56,.07*np.sin(a),.07*np.cos(a)),(-.7,.09*np.sin(a),.09*np.cos(a)),.04,.06) for a in np.radians([90,210,330])]) \
    | cyl((-.44,-.24,.36),(.4,-.24,.36),.09) | strut((0,-.12,.15),(0,-.22,.3),.025) | strut((-.25,-.12,.15),(-.25,-.22,.3),.025) | sail(-.58, -.22, .1, .3, .5, .55) | sail(-.56, -.3, -.1, .18, .5, .55, down=True)
M['Seedfall'] = cyl((-.46,0,0),(.38,0,0),.08) | ntorus((-.06,0,0),(1,0,0),.34,.06) \
    | sum_parts([strut((-.06,0,0),(-.06,.34*np.sin(a),.34*np.cos(a)),.02) for a in np.radians([45,135,225,315])]) \
    | ell((.42,0,0),(.08,.12,.12)) | sum_parts([strut((.42,0,0),(.56,.18*np.sin(a),.18*np.cos(a)),.018) | ell((.58,.19*np.sin(a),.19*np.cos(a)),(.05,.035,.035)) for a in np.linspace(0, 2*np.pi, 7)[:-1]]) \
    | cyl((-.46,0,0),(-.6,0,0),.15) | mirror(lambda k: bell((-.6,0,.07*k),(-.72,0,.08*k),.05,.07))
M['Tradewind'] = cyl((-.5,0,0),(.42,0,0),.05) | ell((.46,.03,0),(.1,.09,.09)) \
    | sum_parts([box((x,.0,.12*k),(.07,.07,.06)) | box((x,.13,0),(.07,.06,.07)) for x in (-.36,-.2,-.04,.12,.28) for k in (-1,1)]) \
    | sum_parts([box((x,.25,0),(.07,.06,.07)) for x in (-.2,-.04,.12)]) | box((-.04,.37,0),(.07,.06,.07)) \
    | cyl((-.5,0,0),(-.62,0,0),.11) | mirror(lambda k: bell((-.62,0,.05*k),(-.74,0,.06*k),.04,.06)) \
    | mirror(lambda k: strut((.3,0,.15*k),(.1,-.04,.4*k),.02) | box((.2,-.02,.28*k),(.05,.04,.04)) | box((.12,-.04,.38*k),(.05,.04,.04))) \
    | ((X < -.46) & (X > -.7) & (abs(Y - .14) < .012) & (abs(Z) < .4*(-.46 - X)/.24 + .03))
# GSV: stately. A great sphere riding level in a broad plated skirt that trails aft like a train, a tall sail above and a shorter
# one below set over its after half (the Tempest's proportion), an iris forward and a drive collar flush aft
M['GSV'] = ell((.14,0,0),(.4,.4,.4)) | ntorus((.48,0,0),(1,0,0),.2,.04) \
    | ((((X - .14)/.7)**2 + (Z/.72)**2 < 1) & (X < .1 - .25*abs(Z)) & ~((abs(Z) < .48) & (X < -.36)) & (abs(Y) < .022 + .02*np.clip(1 - np.sqrt((X - .14)**2 + Z**2)/.6, 0, 1))) \
    | cyl((-.2,0,0),(-.72,0,0),.15) | ntorus((-.46,0,0),(1,0,0),.16,.03) | cyl((-.72,0,0),(-.82,0,0),.22) | ntorus((-.82,0,0),(1,0,0),.2,.035) \
    | sum_parts([bell((-.82,.12*np.sin(a),.12*np.cos(a)),(-.9,.13*np.sin(a),.13*np.cos(a)),.05,.065) for a in np.radians([45,135,225,315])]) \
    | sail(-.78, -.1, .14, .36, .45, .5) | sail(-.74, -.2, -.14, .26, .45, .5, down=True)
M['Hearthland'] = ell((0,0,0),(.34,.34,.34)) | ntorus((0,0,0),(.71,.71,0),.62,.05) \
    | sum_parts([strut((0,0,0),(.62*np.cos(a)*.71, .62*np.cos(a)*(-.71), .62*np.sin(a)),.022) for a in np.radians([0,90,180,270])]) \
    | ell((.05,.3,.05),(.14,.1,.14)) | ell((-.12,.3,-.08),(.1,.08,.1)) | ell((.1,.26,-.16),(.08,.07,.08)) \
    | cyl((-.3,0,0),(-.48,0,0),.16) | sum_parts([bell((-.48,.08*np.sin(a),.08*np.cos(a)),(-.62,.1*np.sin(a),.1*np.cos(a)),.05,.07) for a in np.radians([90,210,330])])
# Plenty: a stepped hull widening toward a cargo mouth at the prow, containers stacked in front of it
M['Plenty'] = cyl((-.5,.08,0),(-.24,.06,0),.15) | cyl((-.24,.04,0),(.06,.02,0),.24) | cyl((.06,.0,0),(.32,0,0),.33) \
    | cowl(.08, .3, 0, .38, .05, .6) | cowl(-.22, .04, .02, .29, .045, .6) | ntorus((.33,0,0),(1,0,0),.33,.04) | ntorus((.06,.01,0),(1,0,0),.26,.03) \
    | sum_parts([box((.4 + .09*i, -.18 + .12*j, (k - 1.5)*.11), (.04, .05, .05)) for i in range(3) for j in range(4) for k in range(4) if (i + j + k) % 2 == 0 and abs(j - 1.5) + abs(k - 1.5) < 3]) \
    | mirror(lambda k: strut((.36,.0,.3*k),(.7,.0,.2*k),.016)) | box((-.12,.42,0),(.12,.08,.05)) | sail(-.3, -.02, .48, .14, .5, .6) \
    | mirror(lambda k: cyl((-.4,-.12,.46*k),(.12,-.12,.46*k),.08) | strut((-.14,-.08,.28*k),(-.14,-.12,.4*k),.025)) \
    | sum_parts([bell((-.5,.08 + .08*np.sin(a),.08*np.cos(a)),(-.64,.08 + .1*np.sin(a),.1*np.cos(a)),.045,.065) for a in np.radians([90,210,330])])
# Contact: decks and wings with a crew superstructure and an open sensor element.
M['Watchfire'] = deck(lambda a: .2 - .8*a**1.1, lambda a: -.55 - .2*a**2, .55, lambda a: (.03 + .07*np.exp(-(a*.55/.16)**2))*(1-.6*a)) \
    | box((-.08,.08,0),(.2,.05,.1)) | strut((.08,.06,0),(.16,.18,0),.03) | cyl((.18,.2,-.38),(.18,.2,.38),.06) \
    | mirror(lambda k: disk((.24,.2,.38*k),.14,.02,'x') | sail(-.3, -.06, .1, .2, .6, .5, z0=.1*k)) \
    | turret((-.02,-.02,-.36)) | mirror(lambda k: bell((-.5,.0,.14*k),(-.62,0,.15*k),.035,.05))
wall_ = box((-.05,.08,.44),(.36,.06,.03))
M['Manifest'] = ell((0,0,0),(.34,.2,.28)) | (ell((-.02,-.04,0),(.48,.06,.5))) | facet(.3, .82, lambda s: .1*(1 - s) + .01, lambda s: .14*(1 - s) + .01, y0=-.02) | wall_ \
    | sum_parts([cyl((x,-.04,.44),(x,.24,.44),.05) | seg((x,.2,.44),(x + .16,.2,.44),.014) for x in (-.36,-.12,.12,.34)]) \
    | ell((-.08,.1,-.2),(.16,.14,.14)) | ell((.14,.06,-.3),(.09,.1,.09)) | ell((-.28,.06,-.34),(.08,.11,.08)) \
    | sum_parts([bell((-.5,-.02,z),(-.62,-.02,z),.05,.07) for z in (-.24,0,.24)])
# Offensive: angular armor over a cylindrical core, weapons past the prow, drive bells aft.
M['LOU'] = facet(-.42, .12, lambda s: .06, lambda s: .075) | lou_fore(.05, .46) | facet(-.06, .3, lambda s: .03*(1 - s) + .005, lambda s: .08*(1 - s) + .01, y0=.06) \
    | cyl((-.46,0,0),(-.26,0,0),.07) | bell((-.46,0,0),(-.58,0,0),.05,.075) \
    | mirror(lambda k: seg((.18,-.01,.055*k),(.66,-.02,.035*k),.014)) \
    | mirror(lambda k: turret((.02,0,.085*k),.025,.08)) \
    | mirror(lambda k: strut((-.34,0,.08*k),(-.34,-.04,.19*k)) | box((-.36,-.06,.29*k),(.16,.01,.15))) \
    | (abs(Z) < .012) & (Y < 0) & (X > -.42) & (X < .05) & (Y > -.03 - .13*np.clip((X + .42)/.3, 0, 1)*np.clip((.05 - X)/.2, 0, 1)) \
    | mirror(lambda k: (abs(Y) < .01) & (Z*k > .07) & (Z*k < .2) & (X > -.3 + .8*(Z*k - .07)) & (X < .25 - 1.2*(Z*k - .07)))
M['Vigil'] = cyl((-.38,0,0),(.1,0,0),.065) | lou_fore(.05, .4) | cyl((-.42,0,0),(-.24,0,0),.09) | bell((-.42,0,0),(-.54,0,0),.05,.075) \
    | sail(-.36, -.06, .06, .26, -.3, .7) | mirror(lambda k: sum_parts([bank((x, -.005, .11*k), k, .055, .05, .045) for x in (-.17, -.04, .09)])) \
    | mirror(lambda k: seg((.15,0,.055*k),(.5,-.01,.12*k),.014)) \
    | mirror(lambda k: strut((-.3,0,.08*k),(-.3,-.04,.15*k)) | box((-.32,-.06,.22*k),(.1,.01,.09)))
M['Tripwire'] = ((abs(Z) < .3*np.clip((.44 - X)/.5, 0, 1)) & (X > -.42) & (abs(Y) < .045 - .05*abs(Z))) \
    | ((abs(Z) < .1*np.clip((.42 - X)/.25, 0, 1.3)) & (X > -.1) & (X < .4) & (Y > .03 + .25*(X + .1)) & (Y < .06 + .25*(X + .1))) \
    | mirror(lambda k: cyl((-.32,.0,.33*k),(.2,.0,.33*k),.05) | sum_parts([bank((x, .03, .33*k), k, .06, .045, .05) for x in (-.22, -.06, .1)]) | strut((-.1,0,.2*k),(-.1,.02,.3*k),.02)) \
    | mirror(lambda k: seg((.15,-.02,.37*k),(.32,-.09,.46*k),.012) | seg((-.25,-.02,.37*k),(-.4,-.09,.48*k),.012)) \
    | mirror(lambda k: bell((-.42,0,.1*k),(-.52,0,.11*k),.035,.05))
M['ROU'] = cyl((-.44,.03,0),(.2,.02,0),.11) \
    | facet(.12, .6, lambda s: .1*(1 - s)**.8 + .01, lambda s: .12*(1 - s)**.7 + .01, y0=-.01) \
    | cyl((.2,-.1,0),(.74,-.11,0),.026) | box((.02,-.1,0),(.2,.04,.07)) \
    | sail(-.4, -.08, .1, .28, .7, .5) \
    | mirror(lambda k: strut((-.2,-.02,.12*k),(-.24,-.06,.26*k),.022) | cyl((-.52,-.06,.27*k),(-.02,-.06,.27*k),.06) | bell((-.52,-.06,.27*k),(-.64,-.06,.27*k),.05,.07)) \
    | turret((.0,.13,0),.035,.14) | mirror(lambda k: turret((.04,.02,.11*k),.03,.12)) \
    | mirror(lambda k: (abs(Y + .0) < .012) & (Z*k > .3) & (Z*k < .6) & (X > -.5) & (X < -.2 - .6*(Z*k - .3)))
M['GOU'] = rell((-.08,.02,0),(1,.03,0),(0,1,0),(.48,.2,.25)) \
    | mirror(lambda k: facet(.2, .76, lambda s: .13*(1 - s)**.6 + .02, lambda s: .08*(1 - s)**.6 + .01, y0=-.02) & (Z*k > .03) & (abs(Z) < .2)) \
    | cyl((.15,0,0),(.9,-.01,0),.05) \
    | mirror(lambda k: cyl((-.46,-.06,.3*k),(.26,-.06,.3*k),.085) | strut((-.1,-.04,.2*k),(-.1,-.06,.28*k),.03)) \
    | mirror(lambda k: sum_parts([turret((x,.04,.3*k),.035,.1) for x in (-.36,-.18,0,.18)])) \
    | box((-.3,.23,0),(.14,.04,.08)) | box((-.32,.3,0),(.08,.04,.05)) | sail(-.62, -.3, .28, .3, .6, .5) | sail(-.6, -.32, -.18, .18, .6, .5, down=True) \
    | sum_parts([turret((x,.21,0),.04,.14) for x in (-.06,.12)]) \
    | cyl((-.52,.02,0),(-.66,.01,0),.17) \
    | sum_parts([bell((-.64,.01 + .1*np.sin(a),.1*np.cos(a)),(-.82,.01 + .12*np.sin(a),.12*np.cos(a)),.05,.07) for a in np.radians([90,18,162,234,306])]) \
    | mirror(lambda k: (abs(Y + .06) < .012) & (Z*k > .38) & (Z*k < .5) & (X > -.46) & (X < -.1 - .8*(Z*k - .38)))

SIZE = {'L':12.0,'M':19.2,'G':30.7}
HULL = {'LSV':'L','LCV':'L','LCU':'L','LOU':'L','MSV':'M','ROU':'M','GSV':'G','GCV':'G','GCU':'G','GOU':'G',
 'Taproot':'L','Wanderlust':'L','Outrider':'L','Watchfire':'L','Seedfall':'M','Tradewind':'M','Hearthland':'G','Plenty':'G','Manifest':'G','Vigil':'L','Tripwire':'L'}
OF = {'Taproot':'LSV','Wanderlust':'LSV','Outrider':'LCV','Watchfire':'LCV','Seedfall':'MSV','Tradewind':'MSV','Hearthland':'GSV','Plenty':'GSV','Manifest':'GCV','Vigil':'LOU','Tripwire':'LOU'}
