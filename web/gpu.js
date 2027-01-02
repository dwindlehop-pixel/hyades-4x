// The GPU renderer (docs/Hyades_interface.md §7.3): WebGL2.
//
// Juicy mode draws what the module prepares (hv_prepare_lights) the way the
// CPU renderer in viewer/src/juicy.rs does, pass for pass:
//   1. every scene light, additively, into a half-float target at the camera's
//      size, with the same falloff 1/(1+q)^2 cut at q = 16. The worlds, hex
//      lines and glow are kept as pictures until the module says they changed.
//      The ships are uploaded once per replay interval and placed by the vertex
//      shader (viewer/src/swarm.rs does the same arithmetic on the CPU);
//   2. that target averaged in k×k blocks into a target k times coarser;
//   3. a separable box blur, BLUR_PASSES times, the last pass scaled by
//      BLOOM_WEIGHT;
//   4. the territory lights, additively, into the blurred target;
//   5. a composite: the scene plus the bilinear bloom, through 1 − e^(−x·E),
//      over the background — the palette's ink, g + (1 − g)·t in linear
//      light — and sRGB encoding.
// The constants come from the module (hv_juicy_constant), so the two
// renderers cannot drift apart on them.
//
// Tactical mode is rasterized by the module, pixel for pixel; the GPU only
// scales it up, nearest-neighbor.

const QUAD = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);

const LIGHT_VS = `#version 300 es
layout(location = 0) in vec2 corner;
layout(location = 1) in vec3 xyr;
layout(location = 2) in vec3 rgb;
uniform vec2 size;
uniform float scale;
out vec2 d;
out vec3 col;
out float rr;
void main() {
  float r = max(xyr.z * scale, 0.35);
  vec2 c = xyr.xy * scale;
  d = corner * 4.0 * r;
  vec2 p = c + d;
  rr = r;
  col = rgb;
  gl_Position = vec4(p.x / size.x * 2.0 - 1.0, 1.0 - p.y / size.y * 2.0, 0.0, 1.0);
}`;

const LIGHT_FS = `#version 300 es
precision highp float;
in vec2 d;
in vec3 col;
in float rr;
out vec4 o;
void main() {
  float q = dot(d, d) / (rr * rr);
  if (q > 16.0) discard;
  float k = 1.0 / ((1.0 + q) * (1.0 + q));
  o = vec4(col * k, 1.0);
}`;

// Where a ship's light stands: viewer/src/swarm.rs, `Ship::place`.
const SHIP = `#version 300 es
precision highp float;
precision highp int;
layout(location = 1) in vec4 from; // x, y (ly), vx, vy (ly/yr) at the interval's start
layout(location = 2) in vec4 to;   // and at its end
layout(location = 3) in vec4 slide; // its light's offset before, and in this layout
layout(location = 4) in uvec4 kind; // color, flags, the hulls it stands for, when it is wrecked
uniform vec2 size;
uniform vec2 center;
uniform vec2 view; // px per ly; light radius, px
uniform vec2 when; // years in the interval; the share of it gone
uniform vec2 layout_; // how much of a slide is left; 1 where stacks open into clusters
uniform vec3 tints[TINTS];
vec2 velocity(float s) {
  if ((kind.y & 16u) != 0u || when.x <= 0.0) return from.zw;
  return (6.0*s*s - 6.0*s) / when.x * (from.xy - to.xy) + (3.0*s*s - 4.0*s + 1.0) * from.zw + (3.0*s*s - 2.0*s) * to.zw;
}
vec2 place(float s) {
  vec2 p = from.xy - center;
  if ((kind.y & 16u) == 0u && when.x > 0.0) {
    float s2 = s * s, s3 = s2 * s;
    p = (2.0*s3 - 3.0*s2 + 1.0) * p + (s3 - 2.0*s2 + s) * when.x * from.zw
      + (3.0*s2 - 2.0*s3) * (to.xy - center) + (s3 - s2) * when.x * to.zw;
  }
  return size * 0.5 + vec2(p.x, -p.y) * view.x + layout_.y * view.y / 64.0 * mix(slide.zw, slide.xy, layout_.x);
}
// The light of its dot; none past a cluster's most dots, or once it is a wreck.
vec3 glow() {
  float n = layout_.y > 0.0 ? float(kind.z) / 16.0 : 1.0;
  if (kind.w > 0u && (when.y >= 1.0 || 1u + uint(max(when.y, 0.0) * 250.0) >= kind.w)) n = 0.0;
  return tints[kind.x] * ((kind.y & 1u) != 0u ? QUIET : HULL) * n;
}
vec4 clip(vec2 p) { return vec4(p.x / size.x * 2.0 - 1.0, 1.0 - p.y / size.y * 2.0, 0.0, 1.0); }
const vec4 NOWHERE = vec4(2.0, 2.0, 0.0, 1.0);
`;

// A ship's light: one point, with the same falloff as LIGHT_FS.
const DOT_VS = `${SHIP}
flat out vec2 at;
flat out vec3 col;
flat out float rr;
void main() {
  vec2 p = place(when.y);
  at = vec2(p.x, size.y - p.y);
  rr = max(view.y, 0.35);
  col = glow();
  gl_PointSize = 8.0 * rr + 1.0;
  gl_Position = col == vec3(0.0) ? NOWHERE : clip(p);
}`;

const DOT_FS = `#version 300 es
precision highp float;
flat in vec2 at;
flat in vec3 col;
flat in float rr;
out vec4 o;
void main() {
  vec2 d = gl_FragCoord.xy - at;
  float q = dot(d, d) / (rr * rr);
  if (q > 16.0) discard;
  o = vec4(col / ((1.0 + q) * (1.0 + q)), 1.0);
}`;

// A streak of light, fading along its length: a plume, or with TRAIL a trail.
// One quad carries the line integral of the lights the CPU renderer lays along
// it (viewer/src/juicy.rs, `streak`).
const STREAK_VS = `${SHIP}
layout(location = 0) in vec2 corner;
uniform vec2 trail; // the share gone when the last frame was drawn; the longest trail, px
out vec2 d;
flat out vec3 col;
flat out float len;
void main() {
  float r = max(view.y, 0.35);
  vec2 p = place(when.y), along;
  bool on;
#ifdef TRAIL
  along = place(trail.x) - p;
  len = length(along);
  on = len > SHORTEST && len <= trail.y;
  col = glow() * 2.0;
#else
  vec2 v = velocity(when.y);
  float speed = length(v);
  uint drive = (kind.y >> 2) & 3u;
  along = drive == 2u ? vec2(v.x, -v.y) : vec2(-v.x, v.y);
  len = 6.0 + 12.0 * min(speed, 1.0);
  // One plume a cluster, its first hull's.
  on = speed > 0.0 && !(layout_.y > 0.0 && (kind.y & 32u) != 0u) && glow() != vec3(0.0);
  col = tints[uint(DRIVES) + drive] * PLUME;
#endif
  len /= r;
  col *= 1.5707963 / len;
  vec2 dir = on ? normalize(along) : vec2(0.0);
  d = vec2(corner.x < 0.0 ? -4.0 : len + 4.0, corner.y * 4.0);
  gl_Position = on ? clip(p + r * (dir * d.x + vec2(-dir.y, dir.x) * d.y)) : NOWHERE;
}`;

const STREAK_FS = `#version 300 es
precision highp float;
in vec2 d;
flat in vec3 col;
flat in float len;
out vec4 o;
void main() {
  float f = clamp(d.x / len, 0.0, 1.0), q = 1.0 + d.y * d.y;
  // The share of an endless line's light that lies between this one's ends.
  float u = (len - d.x) / sqrt(q), w = -d.x / sqrt(q);
  float part = 0.5 * (u / sqrt(1.0 + u * u) - w / sqrt(1.0 + w * w));
  o = vec4(col * (1.0 - f) * part / (q * sqrt(q)), 1.0);
}`;

const FULL_VS = `#version 300 es
layout(location = 0) in vec2 corner;
out vec2 uv;
void main() {
  uv = corner * 0.5 + 0.5;
  gl_Position = vec4(corner, 0.0, 1.0);
}`;

const DOWN_FS = `#version 300 es
precision highp float;
uniform sampler2D src;
uniform int k;
out vec4 o;
void main() {
  ivec2 size = textureSize(src, 0);
  ivec2 base = ivec2(gl_FragCoord.xy) * k;
  vec3 sum = vec3(0.0);
  for (int y = 0; y < 8; y++) {
    if (y >= k) break;
    for (int x = 0; x < 8; x++) {
      if (x >= k) break;
      ivec2 p = base + ivec2(x, y);
      if (p.x < size.x && p.y < size.y) sum += texelFetch(src, p, 0).rgb;
    }
  }
  o = vec4(sum / float(k * k), 1.0);
}`;

const BLUR_FS = `#version 300 es
precision highp float;
uniform sampler2D src;
uniform ivec2 dir;
uniform int radius;
uniform float gain;
out vec4 o;
void main() {
  ivec2 size = textureSize(src, 0);
  ivec2 p = ivec2(gl_FragCoord.xy);
  vec3 sum = vec3(0.0);
  for (int i = -8; i <= 8; i++) {
    if (i < -radius || i > radius) continue;
    ivec2 q = clamp(p + dir * i, ivec2(0), size - 1);
    sum += texelFetch(src, q, 0).rgb;
  }
  o = vec4(gain * sum / float(2 * radius + 1), 1.0);
}`;

const COMPOSITE_FS = `#version 300 es
precision highp float;
uniform sampler2D scene;
uniform sampler2D bloom;
uniform float exposure;
uniform vec3 ground;
in vec2 uv;
out vec4 o;
float encode(float v) {
  v = clamp(v, 0.0, 1.0);
  return v <= 0.0031308 ? 12.92 * v : 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}
void main() {
  vec3 x = texture(scene, uv).rgb + texture(bloom, uv).rgb;
  vec3 t = ground + (1.0 - ground) * (1.0 - exp(-max(x, 0.0) * exposure));
  o = vec4(encode(t.r), encode(t.g), encode(t.b), 1.0);
}`;

const COPY_FS = `#version 300 es
precision highp float;
uniform sampler2D src;
out vec4 o;
void main() { o = texelFetch(src, ivec2(gl_FragCoord.xy), 0); }`;

const BLIT_FS = `#version 300 es
precision highp float;
uniform sampler2D src;
in vec2 uv;
out vec4 o;
void main() { o = vec4(texture(src, vec2(uv.x, 1.0 - uv.y)).rgb, 1.0); }`;

function program(gl, vs, fs) {
  const p = gl.createProgram();
  for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    gl.attachShader(p, s);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  const u = {};
  const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < n; i++) {
    const name = gl.getActiveUniform(p, i).name;
    u[name] = gl.getUniformLocation(p, name);
  }
  return { p, u };
}

/// The next ships are taken in at most `TAKE_FRAMES` frames, at least
/// `TAKE_BYTES` in each.
const TAKE_FRAMES = 8, TAKE_BYTES = 1 << 20;

/// The constants the module shares with the renderer (hv_juicy_constant).
export function juicyConstants(hv) {
  const names = ["downsample", "weight", "exposure", "radius", "passes", "hull", "quiet", "plume", "shortestTrail", "shipBytes", "tints"];
  return Object.fromEntries(names.map((k, i) => [k, hv.hv_juicy_constant(i)]));
}

/// Brings the module's juicy mode to this instant and gives what it prepared,
/// as views of the module's memory: good until the next call into it.
export function juicyStage(hv, constants) {
  hv.hv_prepare_lights();
  const ground = [0, 1, 2].map((ch) => hv.hv_juicy_ground(ch));
  // Every call into the module comes before the first view: a call can move
  // its memory.
  const at = [0, 1, 2].map((k) => [hv.hv_lights_ptr(k), hv.hv_lights_len(k) * 6]);
  const ships = [0, 1].map((next) => [0, 1].map((part) => [hv.hv_ships_ptr(next, part), hv.hv_ships_len(next, part)]));
  const motion = hv.hv_motion_ptr(), tints = hv.hv_tints_ptr();
  const versions = [0, 1, 2].map((k) => hv.hv_version(k));
  const memory = hv.memory.buffer;
  const [now, next] = ships.map((parts, k) => ({
    version: versions[k + 1], count: parts[0][1] + parts[1][1], plumed: parts[0][1],
    parts: parts.map(([p, n]) => new Uint8Array(memory, p, n * constants.shipBytes)),
  }));
  const [moving, scene, territory] = at.map(([p, n]) => new Float32Array(memory, p, n));
  return {
    ground, moving, next,
    still: { version: versions[0], scene, territory },
    swarm: {
      ...now,
      motion: new Float32Array(memory, motion, 10),
      tints: new Float32Array(memory, tints, constants.tints * 3),
    },
  };
}

/// A WebGL2 renderer on `canvas`, or null when the browser cannot run one
/// (no WebGL2, or no renderable half-float target).
export function createGpu(canvas, constants) {
  const gl = canvas.getContext("webgl2", { antialias: false, premultipliedAlpha: false, preserveDrawingBuffer: true });
  if (!gl || !gl.getExtension("EXT_color_buffer_float")) return null;
  const light = program(gl, LIGHT_VS, LIGHT_FS);
  const down = program(gl, FULL_VS, DOWN_FS);
  const blur = program(gl, FULL_VS, BLUR_FS);
  const composite = program(gl, FULL_VS, COMPOSITE_FS);
  const blit = program(gl, FULL_VS, BLIT_FS);
  const copy = program(gl, FULL_VS, COPY_FS);
  const constant = (source, extra = "") => {
    const float = (x) => (Number.isInteger(x) ? `${x}.0` : String(x));
    const names = { TINTS: constants.tints, DRIVES: constants.tints - 4, HULL: float(constants.hull), QUIET: float(constants.quiet), PLUME: float(constants.plume), SHORTEST: float(constants.shortestTrail) };
    return source.replace("\n", "\n" + extra + Object.entries(names).map(([k, v]) => `#define ${k} ${v}\n`).join(""));
  };
  const dot = program(gl, constant(DOT_VS), DOT_FS);
  const plume = program(gl, constant(STREAK_VS), STREAK_FS);
  const trail = program(gl, constant(STREAK_VS, "#define TRAIL\n"), STREAK_FS);

  const quad = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, quad);
  gl.bufferData(gl.ARRAY_BUFFER, QUAD, gl.STATIC_DRAW);
  const instances = gl.createBuffer();

  const fullVao = gl.createVertexArray();
  gl.bindVertexArray(fullVao);
  gl.bindBuffer(gl.ARRAY_BUFFER, quad);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const lightVao = gl.createVertexArray();
  gl.bindVertexArray(lightVao);
  gl.bindBuffer(gl.ARRAY_BUFFER, quad);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, instances);
  gl.enableVertexAttribArray(1);
  gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 0);
  gl.vertexAttribDivisor(1, 1);
  gl.enableVertexAttribArray(2);
  gl.vertexAttribPointer(2, 3, gl.FLOAT, false, 24, 12);
  gl.vertexAttribDivisor(2, 1);

  // Ships in one buffer, drawn once as points and once as the instances of a
  // quad. Two buffers: one is drawn while the other takes the next ships.
  const shipVao = (ships, per) => {
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    if (per) {
      gl.bindBuffer(gl.ARRAY_BUFFER, quad);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, ships);
    gl.vertexAttribPointer(1, 4, gl.FLOAT, false, constants.shipBytes, 0);
    gl.vertexAttribPointer(2, 4, gl.FLOAT, false, constants.shipBytes, 16);
    gl.vertexAttribPointer(3, 4, gl.SHORT, false, constants.shipBytes, 32);
    gl.vertexAttribIPointer(4, 4, gl.UNSIGNED_BYTE, constants.shipBytes, 40);
    for (const i of [1, 2, 3, 4]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribDivisor(i, per);
    }
    return vao;
  };
  const fleet = () => {
    const buffer = gl.createBuffer();
    return { buffer, dots: shipVao(buffer, 0), streaks: shipVao(buffer, 1), version: 0, size: 0, taken: 0 };
  };
  let drawn = fleet(), spare = fleet();
  gl.bindVertexArray(null);

  const targets = {};
  function target(name, w, h, format, filter) {
    let t = targets[name];
    if (t && t.w === w && t.h === h) return t;
    if (t) { gl.deleteTexture(t.tex); gl.deleteFramebuffer(t.fb); }
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    const [internal, fmt, type] = format === "half" ? [gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT] : [gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE];
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, w, h, 0, fmt, type, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    t = targets[name] = { tex, fb, w, h };
    return t;
  }

  function bindTarget(t) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, t ? t.fb : null);
    gl.viewport(0, 0, t ? t.w : canvas.width, t ? t.h : canvas.height);
  }

  function fullscreen(prog, textures, uniforms) {
    gl.useProgram(prog.p);
    textures.forEach(([name, tex], i) => {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.uniform1i(prog.u[name], i);
    });
    uniforms?.(prog.u);
    gl.bindVertexArray(fullVao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  function lights(data, count, w, h, scale) {
    if (!count) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, instances);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STREAM_DRAW);
    gl.useProgram(light.p);
    gl.uniform2f(light.u.size, w, h);
    gl.uniform1f(light.u.scale, scale);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.bindVertexArray(lightVao);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
    gl.disable(gl.BLEND);
  }

  const K = constants.downsample, WEIGHT = constants.weight, EXPOSURE = constants.exposure;
  const RADIUS = constants.radius, PASSES = constants.passes;

  function add(t) {
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    fullscreen(copy, [["src", t.tex]]);
    gl.disable(gl.BLEND);
  }

  /// Takes up to `most` more bytes of a swarm's ships into a fleet's buffer.
  function take(fleet, { version, parts }, most) {
    const total = parts[0].length + parts[1].length;
    gl.bindBuffer(gl.ARRAY_BUFFER, fleet.buffer);
    if (fleet.version !== version) {
      [fleet.version, fleet.taken] = [version, 0];
      // New storage, so a frame still being drawn keeps the old; with room to
      // grow, since a fleet does.
      if (fleet.size < total) fleet.size = Math.ceil(total * 1.25);
      gl.bufferData(gl.ARRAY_BUFFER, fleet.size, gl.DYNAMIC_DRAW);
    }
    for (let start = 0, i = 0; i < parts.length; start += parts[i++].length) {
      const from = Math.max(0, fleet.taken - start), to = Math.min(parts[i].length, from + most);
      if (from >= to) continue;
      gl.bufferSubData(gl.ARRAY_BUFFER, start + from, parts[i], from, to - from);
      fleet.taken += to - from;
      most -= to - from;
    }
  }

  /// Takes some of the next interval's ships, so none wait on the frame that
  /// first draws them.
  function takeAhead(next) {
    if (!next.version || next.version === drawn.version) return;
    take(spare, next, Math.max(TAKE_BYTES, Math.ceil((next.count * constants.shipBytes) / TAKE_FRAMES)));
  }

  /// Draws the ships, taking first what it has not taken ahead.
  function drawShips(swarm, w, h) {
    if (swarm.version !== drawn.version) [drawn, spare] = [spare, drawn];
    take(drawn, swarm, Infinity);
    const { count, plumed, motion, tints } = swarm;
    const [cx, cy, scale, radius, span, share, shareWas, keep, spread, longest] = motion;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    const pass = (prog, vao, draw) => {
      const u = prog.u;
      gl.useProgram(prog.p);
      gl.uniform2f(u.size, w, h);
      gl.uniform2f(u.center, cx, cy);
      gl.uniform2f(u.view, scale, radius);
      gl.uniform2f(u.when, span, share);
      gl.uniform2f(u.layout_, keep, spread);
      gl.uniform2f(u.trail ?? null, shareWas, longest);
      gl.uniform3fv(u["tints[0]"], tints);
      gl.bindVertexArray(vao);
      draw();
    };
    const streaks = (n) => () => gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, n);
    pass(plume, drawn.streaks, streaks(plumed));
    if (longest > 0) pass(trail, drawn.streaks, streaks(count));
    pass(dot, drawn.dots, () => gl.drawArrays(gl.POINTS, 0, count));
    gl.disable(gl.BLEND);
  }

  /// Draws the juicy mode at `w × h` (the camera's size) into `out`: null for
  /// the canvas, or a target name to read back. `stage` is what the module
  /// prepared (`juicyStage`).
  let stillVersion = "";
  function juicy(stage, w, h, out = null) {
    const hdr = target("hdr", w, h, "half", gl.LINEAR);
    const bw = Math.ceil(w / K), bh = Math.ceil(h / K);
    let a = target("bloomA", bw, bh, "half", gl.LINEAR);
    let b = target("bloomB", bw, bh, "half", gl.LINEAR);
    const still = target("still", w, h, "half", gl.NEAREST);
    const glow = target("glow", bw, bh, "half", gl.NEAREST);
    gl.clearColor(0, 0, 0, 1);
    const version = `${stage.still.version} ${w} ${h}`;
    if (version !== stillVersion) {
      for (const [t, list, scale] of [[still, stage.still.scene, 1], [glow, stage.still.territory, 1 / K]]) {
        bindTarget(t);
        gl.clear(gl.COLOR_BUFFER_BIT);
        lights(list, list.length / 6, t.w, t.h, scale);
      }
      stillVersion = version;
    }
    bindTarget(hdr);
    fullscreen(copy, [["src", still.tex]]);
    lights(stage.moving, stage.moving.length / 6, w, h, 1);
    if (stage.swarm.count) drawShips(stage.swarm, w, h);
    takeAhead(stage.next);
    bindTarget(a);
    fullscreen(down, [["src", hdr.tex]], (u) => gl.uniform1i(u.k, K));
    for (let pass = 0; pass < PASSES; pass++) {
      for (const dir of [[1, 0], [0, 1]]) {
        const last = pass === PASSES - 1 && dir[1] === 1;
        bindTarget(b);
        fullscreen(blur, [["src", a.tex]], (u) => {
          gl.uniform2i(u.dir, dir[0], dir[1]);
          gl.uniform1i(u.radius, RADIUS);
          gl.uniform1f(u.gain, last ? WEIGHT : 1);
        });
        [a, b] = [b, a];
      }
    }
    bindTarget(a);
    add(glow);
    const dest = out ? target(out, w, h, "byte", gl.NEAREST) : null;
    bindTarget(dest);
    fullscreen(composite, [["scene", hdr.tex], ["bloom", a.tex]], (u) => {
      gl.uniform1f(u.exposure, EXPOSURE);
      gl.uniform3f(u.ground, ...stage.ground);
    });
    return dest;
  }

  /// Draws a module-rasterized RGBA frame onto the canvas, scaled with
  /// `filter` (NEAREST for tactical pixels).
  function frame(rgba, w, h, filter) {
    const t = target("frame", w, h, "byte", filter);
    gl.bindTexture(gl.TEXTURE_2D, t.tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
    bindTarget(null);
    fullscreen(blit, [["src", t.tex]]);
  }

  /// RGBA bytes of a named target, top row first (the module's layout).
  function read(name) {
    const t = targets[name];
    const px = new Uint8Array(t.w * t.h * 4);
    gl.bindFramebuffer(gl.FRAMEBUFFER, t.fb);
    gl.readPixels(0, 0, t.w, t.h, gl.RGBA, gl.UNSIGNED_BYTE, px);
    const flipped = new Uint8Array(px.length), row = t.w * 4;
    for (let y = 0; y < t.h; y++) flipped.set(px.subarray(y * row, (y + 1) * row), (t.h - 1 - y) * row);
    return flipped;
  }

  return { gl, constants, juicy, frame, read, NEAREST: gl.NEAREST, LINEAR: gl.LINEAR };
}
