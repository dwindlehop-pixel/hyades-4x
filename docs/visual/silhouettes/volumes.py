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

M = {}
# ---------- Unnamed forms ----------
M['LSV'] = ell((0,0,0),(.45,.3,.32)) | ell((.38,.05,0),(.14,.12,.12)) | box((-.42,-.14,0),(.08,.08,.1))
M['LCV'] = deck(lambda a: .5-1.0*a, lambda a: -.5+0*a, .6, lambda a: .09*(1-.6*a)) | box((-.32,.1,0),(.08,.08,.06))
M['LCU'] = box((0,-.42,0),(.28,.1,.2)) | (abs(Z) <= .04) & (Y >= -.35) & (Y <= .5) & (X <= .2 - .5*(Y+.35)) & (X >= -.15 - .45*(Y+.35)) | disk((-.25,.52,0),.14,.02,'y')
M['LOU'] = (abs(Y)/.09 + abs(Z)/.11 <= 1-0.55*np.clip(X/.5,0,1)) & (abs(X) <= .5) | box((.3,.07,0),(.14,.03,.06)) | (abs(Z) <= .02) & (X < -.3) & (X > -.5) & (abs(Y) < .17*(-.3-X)/.2)
M['MSV'] = ell((0,0,0),(.42,.3,.3)) | torus((-.05,0,0),.31,.045,'x') | ell((.33,.08,0),(.12,.1,.13)) | ell((-.45,0,.1),(.07,.07,.07)) | ell((-.45,0,-.1),(.07,.07,.07))
M['ROU'] = ell((0,.05,0),(.48,.22,.24)) | box((0,-.2,0),(.3,.05,.03)) | ell((0,0,.25),(.07,.07,.07)) | ell((0,0,-.25),(.07,.07,.07)) | ell((0,.25,0),(.07,.06,.07))
M['GSV'] = ell((0,0,0),(.42,.42,.42)) | torus((.36,0,0),.2,.04,'x') | torus((-.42,0,0),.28,.06,'x')
M['GCV'] = ell((0,0,0),(.32,.26,.26)) | (box((0,.08,0),(.36,.03,.56)) & (abs(X)/.36 + abs(Z)/.56 <= 1.6)) | (box((-.08,.2,0),(.26,.025,.42)) & (abs(X+.08)/.26 + abs(Z)/.42 <= 1.6))
M['GCU'] = ell((0,-.25,0),(.3,.22,.25)) | ((X**2 + Z**2) <= (.14*(1-(Y+.05)/.7))**2) & (Y > -.05) & (Y < .62) | disk((0,.62,0),.18,.02,'y')
M['GOU'] = (abs(Y)/.17 + abs(Z)/.4 <= 1) & (X > -.5) & (X < .3) | box((.4,0,.15),(.12,.06,.06)) | box((.4,0,-.15),(.12,.06,.06)) | box((0,.17,0),(.4,.04,.04))
# ---------- named Designs ----------
M['Taproot'] = ell((.05,.1,0),(.38,.26,.3)) | ell((.38,.05,0),(.1,.08,.1)) \
    | poly([(-.2,-.1,.16),(.2,-.32,.26),(.55,-.4,.18)],.045) | poly([(-.2,-.1,-.16),(.2,-.32,-.26),(.55,-.4,-.18)],.045)
M['Wanderlust'] = ell((-.55,0,0),(.32,.17,.17)) | seg((-.25,0,0),(.75,0,0),.025) | disk((.78,0,0),.36,.02,'x')
M['Outrider'] = deck(lambda a: .55 - 1.5*a**1.15, lambda a: -.5 - .47*a**2.2, .64, lambda a: (.017 + .07*np.exp(-(a*.64/.11)**2))*(1-.7*a)) \
    | ell((.3,.05,0),(.1,.05,.08)) | ell((.68,.02,0),(.06,.06,.06))
M['Watchfire'] = M['LCV'] | box((-.5,.08,0),(.22,.07,.26)) | box((-.5,.22,0),(.15,.07,.17)) | box((-.5,.36,0),(.08,.07,.09)) | ell((-.5,.48,0),(.06,.06,.06))
M['Seedfall'] = ell((0,0,0),(.38,.27,.27)) | (ell((.05,0,0),(.5,.42,.62)) & ~ell((.05,0,0),(.45,.37,.57)) & (X > -.2) & (abs(Y) > .14)) | (ell((.32,0,0),(.4,.3,.5)) & ~ell((.32,0,0),(.36,.26,.46)) & (X > .1) & (abs(Y) > .1)) \
    | ell((-.02,-.42,0),(.26,.09,.11))
M['Tradewind'] = ell((0,0,0),(.4,.28,.28)) | torus((.05,0,0),.29,.04,'x') \
    | box((-.15,.33,0),(.3,.06,.22)) | box((-.25,-.08,.38),(.42,.17,.1)) | box((-.25,-.08,-.38),(.42,.17,.1))
th = np.arctan2(Z, Y); spiral = np.abs(((X + .28) - (th/(2*np.pi))*.56 + .28) % .56 - .28) < .07
M['Hearthland'] = ell((0,0,0),(.34,.34,.34)) | (ell((0,0,0),(.48,.48,.48)) & spiral & (abs(X) < .34)) \
    | ell((.12,.33,.16),(.16,.14,.16)) | ell((-.14,.3,-.18),(.13,.12,.13)) | seg((0,-.34,0),(0,-.52,0),.03) | ell((0,-.6,0),(.16,.07,.1))
M['Plenty'] = ell((.25,0,0),(.32,.32,.32)) | box((-.4,0,0),(.38,.06,.06)) | box((-.4,.1,0),(.36,.04,.04)) | box((-.4,-.1,0),(.36,.04,.04)) \
    | ell((.25,0,.33),(.12,.1,.1)) | ell((.25,0,-.33),(.12,.1,.1)) | ell((.25,.33,0),(.12,.1,.1)) | ell((.25,-.33,0),(.12,.1,.1)) | torus((.55,0,0),.2,.05,'x')
M['Manifest'] = ell((0,0,0),(.3,.22,.22)) | box((-.02,.0,.25),(.4,.36,.08)) | box((-.02,-.12,-.3),(.42,.035,.25)) \
    | ell((.15,-.06,-.42),(.05,.05,.05)) | ell((-.15,-.06,-.42),(.05,.05,.05)) | (X > .3) & (X < .5) & (abs(Y) + abs(Z)*0.7 < .3*(.5-X)/.2)
M['Vigil'] = (abs(Y+.15)/.07 + abs(Z)/.09 <= 1-0.5*np.clip(X/.5,0,1)) & (abs(X) <= .5) | box((-.05,.05,0),(.06,.22,.05)) \
    | box((.12,.3,0),(.2,.03,.04)) | box((.3,.3,0),(.04,.06,.26)) | (abs(Z) <= .015) & (X < -.3) & (X > -.5) & (Y+.15 > -.12*(-.3-X)/.2) & (Y < -.15 + .12*(-.3-X)/.2)
M['Tripwire'] = (abs(Y)/.05 + abs(Z)/.08 <= 1) & (abs(X) <= .45) | ((abs(Y + .3*abs(Z)) <= .03) & (X < .05 + .6*abs(Z)) & (X > -.45 + .5*abs(Z)) & (abs(Z) < .6)) | (box((.1,.09,0),(.2,.07,.05)) & (Y - .02 < .14*(1 - abs(X-.1)/.2)))

SIZE = {'L':12.0,'M':19.2,'G':30.7}
HULL = {'LSV':'L','LCV':'L','LCU':'L','LOU':'L','MSV':'M','ROU':'M','GSV':'G','GCV':'G','GCU':'G','GOU':'G',
 'Taproot':'L','Wanderlust':'L','Outrider':'L','Watchfire':'L','Seedfall':'M','Tradewind':'M','Hearthland':'G','Plenty':'G','Manifest':'G','Vigil':'L','Tripwire':'L'}
OF = {'Taproot':'LSV','Wanderlust':'LSV','Outrider':'LCV','Watchfire':'LCV','Seedfall':'MSV','Tradewind':'MSV','Hearthland':'GSV','Plenty':'GSV','Manifest':'GCV','Vigil':'LOU','Tripwire':'LOU'}
