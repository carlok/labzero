// The live board in 3D, in plain WebGL 2. One square is one unit; the board lies in
// the x/z plane around the origin, White's side towards +z. It draws only when
// something moves.

/* ---------- shapes: triangles of position, normal and "accent" (1 = coloured part) */

const TURN = 2 * Math.PI, AROUND = 32;

/** A smooth line through the points, a few steps between each two. */
function smooth(points, closed = false, steps = 4) {
  const n = points.length, at = (i) => points[closed ? (i + n) % n : Math.max(0, Math.min(n - 1, i))];
  const line = [];
  for (let i = 0; i < (closed ? n : n - 1); i++) {
    const [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    for (let k = 0; k < steps; k++) {
      const t = k / steps;
      line.push([0, 1].map((j) => b[j] + 0.5 * t * (c[j] - a[j] + t * (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j] + t * (3 * (b[j] - c[j]) + d[j] - a[j])))));
    }
  }
  if (!closed) line.push(points[n - 1]);
  return line;
}

class Shape {
  data = [];
  constructor(accent = 0) { this.accent = accent; }
  triangle(...corners) { for (const [p, n] of corners) this.data.push(...p, ...n, this.accent); }
  quad(a, b, c, d) { this.triangle(a, b, c); this.triangle(a, c, d); }

  /** Turn a line of [radius, height] points, from bottom to top, around the vertical axis. */
  turn(line, x = 0, z = 0) {
    const normals = line.map((_, i) => {
      const [r0, y0] = line[Math.max(0, i - 1)], [r1, y1] = line[Math.min(line.length - 1, i + 1)];
      const l = Math.hypot(r1 - r0, y1 - y0) || 1;
      return [(y1 - y0) / l, (r0 - r1) / l];
    });
    const vertex = (i, k) => {
      const c = Math.cos(k * TURN / AROUND), s = Math.sin(k * TURN / AROUND), [r, y] = line[i], [n, m] = normals[i];
      return [[x + r * c, y, z + r * s], [n * c, m, n * s]];
    };
    for (let i = 0; i + 1 < line.length; i++) for (let k = 0; k < AROUND; k++) this.quad(vertex(i, k), vertex(i, k + 1), vertex(i + 1, k + 1), vertex(i + 1, k));
    return this;
  }
  ball(y, r, x = 0, z = 0) {
    return this.turn(Array.from({ length: 11 }, (_, i) => [r * Math.sin(i * Math.PI / 10), y - r * Math.cos(i * Math.PI / 10)]), x, z);
  }
  box(x, y, z, w, h, d) {
    for (const axis of [0, 1, 2]) for (const side of [-1, 1]) {
      const n = [0, 0, 0], half = [w / 2, h / 2, d / 2], u = (axis + 1) % 3, v = (axis + 2) % 3;
      n[axis] = side;
      const corner = (a, b) => {
        const p = [x, y, z];
        p[axis] += side * half[axis]; p[u] += a * half[u]; p[v] += b * half[v];
        return [p, n];
      };
      this.quad(corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1));
    }
    return this;
  }
  /** A block of a round wall, for the top of the rook. */
  block(inner, outer, low, high, from, to) {
    const at = (r, y, a, n) => [[r * Math.cos(a), y, r * Math.sin(a)], n];
    const parts = 5;
    for (let i = 0; i < parts; i++) {
      const a = from + (to - from) * i / parts, b = from + (to - from) * (i + 1) / parts;
      const out = (t, s = 1) => [s * Math.cos(t), 0, s * Math.sin(t)], up = [0, 1, 0];
      this.quad(at(outer, low, a, out(a)), at(outer, low, b, out(b)), at(outer, high, b, out(b)), at(outer, high, a, out(a)));
      this.quad(at(inner, low, a, out(a, -1)), at(inner, low, b, out(b, -1)), at(inner, high, b, out(b, -1)), at(inner, high, a, out(a, -1)));
      this.quad(at(inner, high, a, up), at(outer, high, a, up), at(outer, high, b, up), at(inner, high, b, up));
    }
    for (const [a, s] of [[from, 1], [to, -1]]) {
      const n = [s * Math.sin(a), 0, -s * Math.cos(a)];
      this.quad(at(inner, low, a, n), at(outer, low, a, n), at(outer, high, a, n), at(inner, high, a, n));
    }
    return this;
  }
  /** A flat outline in the x/y plane made into a thick piece with rounded edges. */
  thick(outline, half, edge) {
    const n = outline.length;
    const normal = outline.map((_, i) => {
      const [ax, ay] = outline[(i + n - 1) % n], [bx, by] = outline[(i + 1) % n], l = Math.hypot(bx - ax, by - ay);
      return [(by - ay) / l, (ax - bx) / l];
    });
    for (const s of [-1, 1]) {
      const ring = (angle) => outline.map(([x, y], i) => {
        const [nx, ny] = normal[i], inset = edge * (1 - Math.cos(angle)), c = Math.cos(angle), t = Math.sin(angle);
        return [[x - nx * inset, y - ny * inset, s * (half - edge + edge * t)], [nx * c, ny * c, s * t]];
      });
      const rings = [outline.map(([x, y], i) => [[x, y, 0], [...normal[i], 0]]), ...[0, 0.4, 0.8, 1.2, Math.PI / 2].map(ring)];
      for (let k = 0; k + 1 < rings.length; k++) for (let i = 0; i < n; i++) this.quad(rings[k][i], rings[k][(i + 1) % n], rings[k + 1][(i + 1) % n], rings[k + 1][i]);
      const cap = rings.at(-1);
      for (const [a, b, c] of fill(cap.map(([p]) => p))) this.triangle(cap[a], cap[b], cap[c]);
    }
    return this;
  }
}

/** Triangles that fill a flat outline (counter-clockwise): cut off one corner after another. */
function fill(points) {
  const left = points.map((_, i) => i), triangles = [];
  const area = (a, b, c) => (points[b][0] - points[a][0]) * (points[c][1] - points[a][1]) - (points[b][1] - points[a][1]) * (points[c][0] - points[a][0]);
  while (left.length > 2) {
    let cut = left.findIndex((b, i) => {
      const a = left.at(i - 1), c = left[(i + 1) % left.length];
      return area(a, b, c) > 0 && !left.some((p) => p !== a && p !== b && p !== c && area(a, b, p) >= 0 && area(b, c, p) >= 0 && area(c, a, p) >= 0);
    });
    if (cut < 0) cut = 0;
    triangles.push([left.at(cut - 1), left[cut], left[(cut + 1) % left.length]]);
    left.splice(cut, 1);
  }
  return triangles;
}

function pieces() {
  // Every piece stands on the same foot with a coloured ring, like the LabZero robot.
  const make = (r, body, more = () => {}) => {
    const plain = new Shape(0), ring = new Shape(1);
    plain.turn(smooth([[r - 0.02, 0], [r + 0.01, 0.05], [r - 0.01, 0.1], [r - 0.07, 0.13]]));
    ring.turn(smooth([[r - 0.09, 0.12], [r - 0.045, 0.15], [r - 0.09, 0.19]]));
    plain.turn(smooth([[r - 0.09, 0.18], ...body]));
    more(plain, ring);
    return new Float32Array([...plain.data, ...ring.data]);
  };
  const collar = (shape, y, r, neck) => shape.turn(smooth([[neck, y], [r, y + 0.025], [r, y + 0.05], [neck, y + 0.08]]));
  const head = [[-0.22, 0.26], [0.22, 0.26], [0.22, 0.4], [0.14, 0.55], [0.1, 0.68], [0.2, 0.72], [0.33, 0.69], [0.41, 0.77], [0.36, 0.9], [0.22, 1.07], [0.11, 1.17], [0.05, 1.33], [-0.03, 1.17], [-0.16, 1.02], [-0.25, 0.78], [-0.27, 0.5]];
  return {
    p: make(0.33, [[0.17, 0.3], [0.12, 0.46], [0.115, 0.56]], (s) => collar(s, 0.55, 0.2, 0.115).ball(0.78, 0.19)),
    r: make(0.37, [[0.22, 0.35], [0.2, 0.62], [0.21, 0.74]], (s) => {
      s.turn(smooth([[0.21, 0.74], [0.28, 0.8], [0.3, 0.86]])).turn([[0.3, 0.86], [0.3, 0.95]]).turn([[0.3, 0.95], [0, 0.95]]);
      for (let i = 0; i < 6; i++) s.block(0.19, 0.3, 0.95, 1.09, (i + 0.18) * TURN / 6, (i + 0.82) * TURN / 6);
    }),
    n: make(0.37, [[0.27, 0.25], [0.2, 0.3], [0, 0.31]], (s, ring) => {
      s.thick(smooth(head, true, 3), 0.15, 0.07);
      for (const side of [-1, 1]) ring.ball(0.98, 0.035, 0.12, side * 0.145);
    }),
    b: make(0.36, [[0.17, 0.35], [0.125, 0.62], [0.12, 0.8]], (s, ring) => {
      collar(s, 0.79, 0.22, 0.12).turn(smooth([[0.11, 0.86], [0.195, 0.97], [0.2, 1.07], [0.13, 1.23], [0.03, 1.33]]));
      ring.ball(1.36, 0.055);
    }),
    q: make(0.39, [[0.19, 0.42], [0.13, 0.8], [0.14, 1.02]], (s, ring) => {
      collar(s, 1.01, 0.24, 0.14).turn(smooth([[0.13, 1.08], [0.18, 1.2], [0.27, 1.4]])).turn(smooth([[0.27, 1.4], [0.2, 1.37], [0.12, 1.42], [0, 1.45]]));
      for (let i = 0; i < 8; i++) s.ball(1.42, 0.05, 0.255 * Math.cos(i * TURN / 8), 0.255 * Math.sin(i * TURN / 8));
      ring.ball(1.5, 0.075);
    }),
    k: make(0.4, [[0.2, 0.44], [0.145, 0.86], [0.15, 1.08]], (s, ring) => {
      collar(s, 1.07, 0.25, 0.15).turn(smooth([[0.14, 1.14], [0.19, 1.26], [0.26, 1.44]])).turn(smooth([[0.26, 1.44], [0.2, 1.51], [0.1, 1.54], [0, 1.55]]));
      ring.box(0, 1.68, 0, 0.075, 0.3, 0.075).box(0, 1.71, 0, 0.22, 0.075, 0.074);
    }),
  };
}

/* ---------- drawing */

const VERTEX = `#version 300 es
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in float accent;
uniform mat4 camera, model;
out vec3 place, facing;
out float part;
out vec2 flatly;
void main() {
  vec4 world = model * vec4(position, 1.0);
  place = world.xyz;
  facing = mat3(model) * normal;
  part = accent;
  flatly = position.xz / 8.0 + 0.5;
  gl_Position = camera * world;
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec3 place, facing;
in float part;
in vec2 flatly;
uniform int kind;             // 0 piece, 1 top of the board, 2 one flat colour, 3 frame, 4 score
uniform sampler2D score;
uniform vec4 paint, accents;  // colours, light values from 0 to 1
uniform vec4 marks, before;   // the squares of the last move and of the one before: x, z, x, z
uniform vec3 lit;             // how bright: the move before, the last move's start, its end
uniform vec3 eye;
out vec4 colour;

const vec3 SUN = vec3(-0.41, 0.80, 0.44), LAMP = vec3(0.70, 0.45, -0.55);

vec3 light(vec3 base, float shine) {
  vec3 n = normalize(facing), v = normalize(eye - place);
  float sky = 0.5 + 0.5 * n.y;
  vec3 sum = base * (mix(vec3(0.20, 0.19, 0.19), vec3(0.46, 0.48, 0.52), sky)
           + 0.74 * vec3(1.0, 0.96, 0.90) * max(dot(n, SUN), 0.0)
           + 0.16 * vec3(0.6, 0.8, 1.0) * max(dot(n, LAMP), 0.0));
  float glint = pow(max(dot(n, normalize(SUN + v)), 0.0), 60.0);
  float rim = pow(1.0 - max(dot(n, v), 0.0), 4.0);
  return sum + shine * (0.55 * glint + 0.22 * rim * sky);
}

float chance(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p), u = f * f * (3.0 - 2.0 * f);
  return mix(mix(chance(i), chance(i + vec2(1, 0)), u.x), mix(chance(i + vec2(0, 1)), chance(i + vec2(1, 1)), u.x), u.y);
}
/** Wood with its grain along y: broad year rings, then fine fibres. From 0 to 1. */
float grain(vec2 p) {
  float bend = noise(p * vec2(1.6, 0.35)) * 2.2 + noise(p * vec2(5.0, 0.8)) * 0.35;
  float rings = 0.5 + 0.5 * sin((p.x * 2.6 + bend) * 6.2832);
  return 0.55 * rings + 0.25 * noise(p * vec2(26.0, 1.6)) + 0.2 * noise(p * vec2(80.0, 4.0));
}

void main() {
  if (kind == 2) { colour = paint; return; }
  if (kind == 4) { colour = vec4(paint.rgb, texture(score, flatly).a); return; }
  vec3 base = mix(paint.rgb, accents.rgb, part);
  float shine = 1.0;
  if (kind == 1) {
    // Squares with soft edges: a wave of period two squares, cut at half height.
    vec2 p = place.xz, wave = abs(fract((p + 0.5) * 0.5) - 0.5) * 2.0;
    vec2 s = clamp((wave - 0.5) / fwidth(p) + 0.5, 0.0, 1.0);
    float dark = s.x * (1.0 - s.y) + s.y * (1.0 - s.x);
    // Every square is its own piece of maple or walnut.
    vec2 cell = floor(p + 4.0);
    float g = grain(p * 0.8 + 17.0 * vec2(chance(cell), chance(cell + 9.0))), tone = 0.9 + 0.2 * chance(cell + 3.0);
    base = tone * mix(mix(vec3(0.80, 0.60, 0.36), vec3(0.66, 0.43, 0.21), g), mix(vec3(0.32, 0.130, 0.052), vec3(0.19, 0.068, 0.027), g), dark);
    vec4 a = abs(p.xyxy - before), b = abs(p.xyxy - marks);
    float glow = min(max(a.x, a.y), max(a.z, a.w)) < 0.5 ? lit.x : 0.0;
    if (max(b.x, b.y) < 0.5) glow = max(glow, lit.y);
    if (max(b.z, b.w) < 0.5) glow = max(glow, lit.z);
    base = mix(base, vec3(0.14, 0.62, 0.86), 0.5 * glow);
    shine = 0.25;
  }
  if (kind == 3) {
    vec2 p = abs(place.x) > 4.0 ? place.xz : place.zx;
    base *= 1.25 - 0.6 * grain(p * 0.9 + place.y * 0.7);
    shine = 0.4;
  }
  colour = vec4(pow(light(base, shine), vec3(1.0 / 2.2)), paint.a);
}`;

const WHITE = { paint: [0.86, 0.84, 0.80, 1], accents: [0.72, 0.18, 0.04, 1] };
const BLACK = { paint: [0.035, 0.038, 0.045, 1], accents: [0.12, 0.55, 0.80, 1] };
const FRAME = { paint: [0.105, 0.042, 0.020, 1], accents: [0, 0, 0, 1] };
const MIDDLE = { paint: [0.72, 0.18, 0.04, 1], accents: [0, 0, 0, 1] };
// Stockfish's bar lies in a tray on the left of the frame, and the score stands on it.
const BAR = { width: 0.88, inside: 0.72, centre: 4.74, end: 5.18, top: 0.07, tray: 4.3, digits: 0.6 };
const LEANING = 0.95, ABOVE = Math.PI / 2 - 0.001, VIEW = Math.tan(0.24);
const MOVE = 420;   // milliseconds for a piece to reach its square
const SLIDE = 600;  // and for the bar to reach a new score
const ease = (t) => t * t * (3 - 2 * t);
const clamp = (t) => Math.max(0, Math.min(1, t));

/** A 4x4 matrix product, column by column. */
const times = (a, b) => Float32Array.from({ length: 16 }, (_, i) => [0, 1, 2, 3].reduce((sum, k) => sum + a[k * 4 + (i % 4)] * b[(i >> 2) * 4 + k], 0));

/** Returns null if the browser has no WebGL 2. */
export function create(canvas, { still = false, lost = () => {} } = {}) {
  const gl = canvas.getContext("webgl2", { antialias: true, stencil: true });
  if (!gl) return null;
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  const uniform = Object.fromEntries(["camera", "model", "kind", "paint", "accents", "marks", "before", "lit", "eye"].map((name) => [name, gl.getUniformLocation(program, name)]));

  const mesh = (data) => {
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    [3, 3, 1].forEach((size, i) => {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, size, gl.FLOAT, false, 28, [0, 12, 24][i]);
    });
    return { array, count: data.length / 7 };
  };
  const shapes = Object.fromEntries(Object.entries(pieces()).map(([name, data]) => [name, mesh(data)]));
  const up = [0, 1, 0];
  const top = new Shape();
  top.quad([[-4, 0, 4], up], [[4, 0, 4], up], [[4, 0, -4], up], [[-4, 0, -4], up]);
  const frame = new Shape();
  for (const s of [-1, 1]) frame.box(0, -0.16, s * 4.15, 8.6, 0.34, 0.3).box(s * 4.15, -0.16, 0, 0.3, 0.34, 8);
  const block = new Shape();
  block.box(0, 0, 0, 1, 1, 1);
  const board = { top: mesh(new Float32Array(top.data)), frame: mesh(new Float32Array(frame.data)), block: mesh(new Float32Array(block.data)) };

  /* The score is a small picture of the text. */
  const paper = Object.assign(document.createElement("canvas"), { width: 120, height: 80 }), pen = paper.getContext("2d");
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  function write(text) {
    pen.clearRect(0, 0, 120, 80);
    pen.font = `600 68px ${getComputedStyle(canvas).fontFamily}`;
    pen.textAlign = "center";
    pen.textBaseline = "middle";
    pen.fillText(text, 60, 43, 90);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, paper);
    gl.generateMipmap(gl.TEXTURE_2D);
  }

  /* The state: men by the page's own objects, so that a moved piece stays the same. */
  let men = new Map(), leaving = [], marks = [99, 99, 99, 99], before = marks, moved = -MOVE;
  let bar = null;  // { share, text, from, now, start }
  let yaw = 0, home = 0, pitch = ABOVE, swing = null, frameId = 0;
  const spot = (square) => ["abcdefgh".indexOf(square[0]) - 3.5, 4.5 - square[1]];
  const ask = () => { frameId ||= requestAnimationFrame(draw); };
  // Every movement ends on time and is drawn to its end, also where the browser gives few frames.
  const finish = (time) => { ask(); setTimeout(() => draw(performance.now()), time + 30); };

  const left = () => (home ? 1 : -1);  // the left side for whoever sits at the front

  function camera() {
    const [sy, cy, sp, cp] = [Math.sin(yaw), Math.cos(yaw), Math.sin(pitch), Math.cos(pitch)];
    const right = [cy, 0, -sy], back = [sy * cp, sp, cy * cp], over = [-sy * sp, cp, -cy * sp];
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // As near as possible with the whole board and its pieces in the picture.
    const ends = [];
    for (const x of [-1, 1]) for (const z of [-1, 1]) ends.push([4.3 * x, -0.33, 4.3 * z], [4.3 * x, 0, 4.3 * z], [3.7 * x, 1.6, 3.7 * z]);
    if (bar) for (const z of [-1, 1]) for (const y of [-0.33, BAR.top]) ends.push([left() * BAR.end, y, 4.3 * z]);
    const shape = canvas.width / canvas.height;
    const span = (distance) => {
      let west = 9, east = -9, low = 9, high = -9;
      for (const p of ends) {
        const depth = (distance - dot(p, back)) * VIEW, x = dot(p, right) / depth, y = dot(p, over) / depth;
        west = Math.min(west, x); east = Math.max(east, x);
        low = Math.min(low, y); high = Math.max(high, y);
      }
      return { fits: Math.max((east - west) / shape, high - low) / 2 < 0.985, aside: (east + west) / 2, middle: (high + low) / 2 };
    };
    let near = 8, far = 80;
    for (let i = 0; i < 24; i++) { const d = (near + far) / 2; if (span(d).fits) far = d; else near = d; }
    const { aside, middle } = span(far), eye = back.map((v) => v * far), n = far - 8, f = far + 8;
    const see = Float32Array.from([right[0], over[0], back[0], 0, right[1], over[1], back[1], 0, right[2], over[2], back[2], 0, 0, 0, -far, 1]);
    const lens = Float32Array.from([1 / VIEW / shape, 0, 0, 0, 0, 1 / VIEW, 0, 0, aside / shape, middle, -(f + n) / (f - n), -1, 0, 0, -2 * f * n / (f - n), 0]);
    return { matrix: times(lens, see), eye, right, over };
  }

  function draw(now) {
    cancelAnimationFrame(frameId);
    frameId = 0;
    let moving = false;
    if (swing) {
      const t = clamp((now - swing.start) / swing.time), e = ease(t);
      yaw = swing.yaw + (swing.toYaw - swing.yaw) * e;
      pitch = swing.pitch + (swing.toPitch - swing.pitch) * e;
      if (t < 1) moving = true;
      else { const done = swing.done; swing = null; done?.(); }
    }
    // Where every piece is at this moment.
    const placed = [];
    for (const [m, man] of men) {
      let [x, z] = man.to, y = 0;
      if (man.from) {
        const t = clamp((now - man.start) / MOVE), e = ease(t);
        x = man.from[0] + (x - man.from[0]) * e;
        z = man.from[1] + (z - man.from[1]) * e;
        y = Math.sin(Math.PI * t) * (/n/i.test(m.name) ? 1.1 : 0.25);
        if (t < 1) moving = true; else man.from = null;
      }
      man.now = [x, z];
      placed.push([m.name, x, y, z, 1]);
    }
    leaving = leaving.filter((m) => {
      const t = clamp((now - m.start) / MOVE);
      if (t < 1) { placed.push([m.name, m.at[0], -0.4 * t, m.at[1], 1 - t]); moving = true; }
      return t < 1;
    });

    // The light of a move goes with its piece: the old one goes out and the starting square
    // lights up as the piece leaves, the end as it lands.
    const t = still ? 1 : clamp((now - moved) / MOVE);
    if (t < 1) moving = true;

    if (bar) {
      const t = still ? 1 : clamp((now - bar.start) / SLIDE);
      bar.now = bar.from + (bar.share - bar.from) * ease(t);
      if (t < 1) moving = true;
    }

    const { matrix, eye, right, over } = camera();
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.stencilMask(255);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT | gl.STENCIL_BUFFER_BIT);
    gl.uniformMatrix4fv(uniform.camera, false, matrix);
    gl.uniform3fv(uniform.eye, eye);
    gl.uniform4fv(uniform.marks, marks);
    gl.uniform4fv(uniform.before, before);
    gl.uniform3f(uniform.lit, 1 - clamp(3 * t), clamp(3 * t), ease(clamp(2.5 * t - 1.5)));
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    const put = ({ array, count }, kind, { paint, accents }, model) => {
      gl.uniform1i(uniform.kind, kind);
      gl.uniform4fv(uniform.paint, paint);
      gl.uniform4fv(uniform.accents, accents);
      gl.uniformMatrix4fv(uniform.model, false, model);
      gl.bindVertexArray(array);
      gl.drawArrays(gl.TRIANGLES, 0, count);
    };
    const unit = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
    const all = (kind, look, before) => {
      for (const [name, x, y, z, size] of placed) {
        const white = name !== name.toLowerCase();
        // Knights look sideways towards the other side, or one would only see their backs.
        const a = /n/i.test(name) ? (white ? 0.65 : 0.65 + Math.PI) : 0, c = size * Math.cos(a), s = size * Math.sin(a);
        const model = [c, 0, -s, 0, 0, size, 0, 0, s, 0, c, 0, x, y, z, 1];
        put(shapes[name.toLowerCase()], kind, look ?? (white ? WHITE : BLACK), before ? times(before, model) : model);
      }
    };
    const flat = (r, g, b, a) => ({ paint: [r, g, b, a], accents: [0, 0, 0, 1] });

    // 1. The top of the board marks where reflections and shadows may be drawn.
    gl.enable(gl.STENCIL_TEST);
    gl.stencilFunc(gl.ALWAYS, 1, 255);
    gl.stencilOp(gl.KEEP, gl.KEEP, gl.REPLACE);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    put(board.top, 2, flat(0.5, 0.49, 0.48, 1), unit);
    // 2. The pieces upside down, then the top over them, slightly see-through.
    gl.stencilFunc(gl.EQUAL, 1, 255);
    gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP);
    gl.enable(gl.DEPTH_TEST);
    all(0, null, [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
    gl.disable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    put(board.top, 1, flat(0, 0, 0, 0.84), unit);
    // 3. Shadows: the pieces pressed flat along the light, each spot darkened once.
    gl.stencilOp(gl.KEEP, gl.KEEP, gl.INCR);
    all(2, flat(0.05, 0.05, 0.08, 0.3), [1, 0, 0, 0, 0.41 / 0.8, 0, -0.44 / 0.8, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
    gl.disable(gl.STENCIL_TEST);
    gl.disable(gl.BLEND);
    // 4. The frame and the pieces.
    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    put(board.frame, 3, FRAME, unit);
    all(0, null);
    // 5. The bar: White's part begins at White's side of the board.
    if (bar) {
      // It is as long as the eight squares, so its middle is the middle of the board.
      const x = left() * BAR.centre, front = -left(), edge = 4 - 8 * bar.now;
      const lay = (kind, look, width, height, y, from, to) => put(board.block, kind, look, [width, 0, 0, 0, 0, height, 0, 0, 0, 0, to - from, 0, x, y, (from + to) / 2, 1]);
      lay(3, FRAME, BAR.width, 0.34, -0.16, -BAR.tray, BAR.tray);
      lay(0, BLACK, BAR.inside, 0.14, 0, -4, edge);
      lay(0, WHITE, BAR.inside, 0.14, 0, edge, 4);
      lay(0, MIDDLE, BAR.inside, 0.14, 0.01, -0.03, 0.03);
      if (bar.text) {
        // It stands at the near end of the bar, or just behind that part if it is too short.
        const near = 4 - front * edge, fits = near >= BAR.digits, dark = (front > 0) === fits;
        const z = front * (4 - (fits ? 0 : near) - BAR.digits / 2);
        // It faces the viewer, so that it is upright and easy to read from every side. A
        // little nearer to the eye than the bar, it looks the same and is not cut off.
        const at = [x, BAR.top, z].map((n, i) => n + 0.02 * (eye[i] - n));
        const [w, h] = [0.75 / 8, 0.5 / 8];
        gl.enable(gl.BLEND);
        put(board.top, 4, dark ? flat(0.06, 0.065, 0.075, 1) : flat(0.96, 0.95, 0.92, 1), [...right.map((n) => n * w), 0, 0, 0, 0, 0, ...over.map((n) => -n * h), 0, ...at, 1]);
        gl.disable(gl.BLEND);
      }
    }
    if (moving) ask();
  }

  function turnTo(toYaw, toPitch, time, done) {
    swing = { yaw, pitch, toYaw, toPitch, start: performance.now(), time: still ? 0.001 : time, done };
    finish(time);
  }

  const size = new ResizeObserver(() => {
    const [wide, high] = [canvas.clientWidth, canvas.clientHeight].map((n) => Math.round(n * Math.min(2, devicePixelRatio)));
    if (!wide || (canvas.width === wide && canvas.height === high)) return ask();
    Object.assign(canvas, { width: wide, height: high });  // this empties it, so draw at once
    draw(performance.now());
  });
  size.observe(canvas);

  /* Turning: drag, or the arrow keys. A finger turns sideways and still scrolls the page. */
  let drag = null;
  const tilt = (value) => Math.max(0.3, Math.min(ABOVE, value));
  canvas.addEventListener("pointerdown", (e) => {
    if (e.button) return;
    drag = [e.clientX, e.clientY];
    swing = null;
    canvas.setPointerCapture(e.pointerId);
  });
  canvas.addEventListener("pointermove", (e) => {
    if (!drag) return;
    yaw -= (e.clientX - drag[0]) * 0.009;
    if (e.pointerType === "mouse") pitch = tilt(pitch + (e.clientY - drag[1]) * 0.007);
    drag = [e.clientX, e.clientY];
    ask();
  });
  for (const type of ["pointerup", "pointercancel"]) canvas.addEventListener(type, () => { drag = null; });
  canvas.addEventListener("dblclick", () => turnTo(home, LEANING, 500));
  canvas.addEventListener("keydown", (e) => {
    const step = { ArrowLeft: [-0.2, 0], ArrowRight: [0.2, 0], ArrowUp: [0, 0.12], ArrowDown: [0, -0.12] }[e.key];
    if (!step) return;
    e.preventDefault();
    swing = null;
    yaw += step[0];
    pitch = tilt(pitch + step[1]);
    ask();
  });
  canvas.addEventListener("webglcontextlost", lost);

  return {
    /** next: a map from square to the page's objects with a name such as "N" or "p". */
    update(next, blackBelow, move) {
      const old = men, start = performance.now();
      men = new Map();
      for (const [square, m] of next) {
        const to = spot(square), before = old.get(m);
        old.delete(m);
        const away = before && (before.to[0] !== to[0] || before.to[1] !== to[1]);
        men.set(m, away && !still ? { to, from: before.now ?? before.to, start } : { ...before, to });
      }
      if (!still) for (const [m, { to }] of old) leaving.push({ name: m.name, at: to, start });
      const squares = move ? [...spot(move.slice(0, 2)), ...spot(move.slice(2, 4))] : [99, 99, 99, 99];
      if (String(squares) !== String(marks)) { before = marks; marks = squares; moved = start; }
      const side = blackBelow ? Math.PI : 0;
      if (side !== home) {
        const half = side - home;
        yaw += half;
        if (swing) { swing.yaw += half; swing.toYaw += half; }  // also in the middle of a swing
        home = side;
      }
      finish(MOVE);
    },
    /** Stockfish's bar: White's share from 0 to 1 and the score, or null for no bar. */
    judge(score) {
      if (bar && score && bar.share === score.share && bar.text === score.text) return;
      if (score && score.text !== bar?.text) write(score.text);
      bar = score && { ...score, from: bar?.now ?? score.share, now: bar?.now ?? score.share, start: performance.now() };
      finish(SLIDE);
    },
    /** From straight above, where it looks like the flat board, down to the table. */
    enter() { yaw = home; pitch = ABOVE; turnTo(home, LEANING, 1100); },
    leave(done) { yaw = home + Math.atan2(Math.sin(yaw - home), Math.cos(yaw - home)); turnTo(home, ABOVE, 500, done); },
  };
}
