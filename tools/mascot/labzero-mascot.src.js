/* LabZero mascot viewer. Finds every [data-labzero-mascot] element, loads
   labzero.glb from the folder of this script (or the URL given as the attribute's
   value) and shows it in place of the fallback image inside the element.
   If WebGL is missing or the model fails to load, the image simply stays.
   If the page gives the element a CSS `left`, the robot starts there, walks to
   left = 0 and later takes short strolls between the two places. mood() changes its
   face and posture. */
import {
  AdditiveBlending, CanvasTexture, CapsuleGeometry, DirectionalLight, Group, HemisphereLight, Mesh,
  MeshBasicMaterial, NeutralToneMapping, PCFShadowMap, PMREMGenerator, PerspectiveCamera, PlaneGeometry,
  Scene, SphereGeometry, Sprite, SpriteMaterial, TorusGeometry, WebGLRenderer,
} from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';

const REST_YAW = 0.17;                 // the logo's own three-quarter angle
const SIDE_YAW = 1.12;                 // turned this far when it walks
const STEP = 0.55, PACE = 2.7;         // how far a foot swings and the speed, in model units
const HIP = 1.55;                      // the height the legs swing from
const MOODS = { think: 'dots', happy: 'smile', sad: 'round', even: 'line' };   // and the eye of each
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const ease = (t) => t * t * (3 - 2 * t);

function radial(stops) {
  const c = document.createElement('canvas'); c.width = c.height = 128;
  const g = c.getContext('2d'), r = g.createRadialGradient(64, 64, 0, 64, 64, 64);
  stops.forEach(([o, col]) => r.addColorStop(o, col));
  g.fillStyle = r; g.fillRect(0, 0, 128, 128);
  return new CanvasTexture(c);
}

/** The triangles of a mesh on one side (-1 left, 1 right): the ankle rings are one mesh for both legs. */
function half(mesh, side) {
  const { index, attributes: { position } } = mesh.geometry, keep = [];
  for (let i = 0; i < index.count; i += 3) {
    const corners = [0, 1, 2].map((k) => index.getX(i + k));
    if (position.getX(corners[0]) * side > 0) keep.push(...corners);
  }
  const part = mesh.clone();
  part.geometry = mesh.geometry.clone();
  part.geometry.setIndex(keep);
  return part;
}

/** Group parts around a joint, so that they turn around it. */
function joint(parent, x, y, parts) {
  const group = new Group();
  group.position.set(x, y, 0);
  parent.add(group);
  for (const part of parts) { part.position.sub(group.position); group.add(part); }
  return group;
}

export async function mount(el, data) {
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  let resting = false;                                       // paused by the visitor
  const quiet = () => calm.matches || resting;
  const renderer = new WebGLRenderer({ antialias: true, alpha: true, powerPreference: 'low-power' });
  renderer.toneMapping = NeutralToneMapping;
  renderer.toneMappingExposure = 0.92;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = PCFShadowMap;

  const scene = new Scene();
  const pm = new PMREMGenerator(renderer);
  scene.environment = pm.fromScene(new RoomEnvironment(), 0.04).texture;
  scene.environmentIntensity = 0.42;
  pm.dispose();
  scene.add(new HemisphereLight(0xffffff, 0x6e625c, 0.75));
  const key = new DirectionalLight(0xfff6ee, 1.75);
  key.position.set(-5, 13, 9);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  Object.assign(key.shadow.camera, { left: -6, right: 6, top: 7, bottom: -6, near: 1, far: 34 });
  key.shadow.radius = 5; key.shadow.normalBias = 0.05;
  key.target.position.set(0, 4, 0);
  scene.add(key, key.target);
  const back = new DirectionalLight(0xcfe6ff, 0.7);
  back.position.set(6, 6, -9); scene.add(back);

  const camera = new PerspectiveCamera(20, 1, 1, 120);
  camera.position.set(0.12, 5.9, 29.5); camera.lookAt(0.12, 4.42, 0);

  const loader = new GLTFLoader();
  const gltf = data ? await loader.parseAsync(data, '') : await loader.loadAsync(el.dataset.labzeroMascot || new URL('labzero.glb', import.meta.url).href);
  const node = (n) => gltf.scene.getObjectByName(n);
  const bot = new Group(); bot.add(gltf.scene); scene.add(bot);
  gltf.scene.traverse((o) => { if (o.isMesh) { o.castShadow = o.receiveShadow = true; } });
  const eye = node('eye'), knight = node('knight'), arm = node('arm_wave'), hand = node('hand'), hip = node('arm_hip'), torso = node('torso');
  eye.traverse((o) => { if (o.isMesh) { o.castShadow = o.receiveShadow = false; o.material.toneMapped = false; } });

  const rings = [node('ankle_black'), node('ankle_orange')];
  const legs = [['l', -1], ['r', 1]].map(([name, side]) => {
    const foot = joint(node('legs'), side * 1.13, 0.6, [node('foot_' + name)]);
    const leg = joint(node('legs'), side * 1.07, HIP, [node('leg_' + name), foot, ...rings.map((r) => half(r, side))]);
    return { leg, foot, side };
  });
  for (const r of rings) r.removeFromParent();

  // The eye is a disc. Other moods show other shapes in the same place, one at a time.
  const disc = eye.children[0], spot = disc.position.clone(), size0 = disc.scale.clone();
  const shape = (...parts) => {
    const group = new Group();
    for (const [geometry, x = 0, turned = 0] of parts) {
      const part = new Mesh(geometry, disc.material);
      part.position.x = x; part.rotation.z = turned; group.add(part);
    }
    group.position.copy(spot); group.visible = false; eye.add(group);
    return group;
  };
  const end = new SphereGeometry(0.065, 16, 12), ball = new SphereGeometry(0.115, 20, 14);
  const faces = {
    round: disc,
    smile: shape([new TorusGeometry(0.21, 0.065, 12, 32, Math.PI)], [end, -0.21], [end, 0.21]),
    line: shape([new CapsuleGeometry(0.06, 0.36, 6, 14), 0, Math.PI / 2]),
    dots: shape([ball, -0.4], [ball], [ball, 0.4]),
  };
  faces.smile.position.y -= 0.09;

  // Eye glow, and a soft contact shadow that fades when the robot leaves the ground.
  const glow = new Sprite(new SpriteMaterial({ map: radial([[0, 'rgba(120,220,255,.75)'], [0.45, 'rgba(60,170,255,.28)'], [1, 'rgba(0,80,255,0)']]), blending: AdditiveBlending, depthWrite: false, depthTest: false }));
  glow.scale.setScalar(0.92); glow.position.set(0.52, 0, 0.84); eye.add(glow);
  const floor = new Mesh(new PlaneGeometry(8.4, 4.6), new MeshBasicMaterial({ map: radial([[0, 'rgba(0,0,0,.62)'], [0.5, 'rgba(0,0,0,.26)'], [1, 'rgba(0,0,0,0)']]), transparent: true, depthWrite: false }));
  floor.rotation.x = -Math.PI / 2; floor.position.y = -0.02; scene.add(floor);

  const canvas = renderer.domElement;
  canvas.setAttribute('aria-hidden', 'true');
  canvas.style.cssText = 'display:block;width:100%;height:100%;touch-action:pan-y;cursor:grab';
  for (const c of el.children) c.style.display = 'none';
  el.append(canvas);
  el.classList.add('is-live');
  el.tabIndex = 0; el.setAttribute('role', 'button');
  el.setAttribute('aria-label', 'LabZero mascot: a robot shaped like a zero with a chess knight on its head. Press to make it hop and wave; arrow keys turn it.');

  // ---- state -------------------------------------------------------------
  let yaw = REST_YAW, spin = 0, dragging = false, moved = 0, lastX = 0, lastT = 0, released = -1e9;
  let look = 0.52, lookTo = 0.52, lean = 0, leanTo = 0;
  let waveAt = -1e9, hopAt = -1e9, blinkAt = 1.8, twitchAt = 6, t = 0, prev = 0, raf = 0, visible = true;
  // Walking: place 0 is home, 1 is where the page put it, `range` pixels to the right.
  let mood = '', since = 0, face = 'round', cheerAt = 0;
  const feel = { think: 0, happy: 0, sad: 0, even: 0 };      // how much of each mood shows, 0 to 1
  let range = 0, place = 1, goal = null, gait = 0, stride = 0, turn = 0, strollAt = 0.6, over = false, unit = 1;
  const wave = () => { if (t - waveAt > 2.2) waveAt = t; };
  const low = () => mood === 'sad' || mood === 'even';
  function setMood(name) {
    name = MOODS[name] ? name : '';
    if (name === mood) return;
    mood = name; since = cheerAt = t;
    if (quiet()) draw();
  }
  const play = () => { if (quiet()) { draw(); return; } hopAt = t; waveAt = t; start(); };

  addEventListener('pointermove', (e) => {
    if (dragging || e.pointerType === 'touch') return;
    const b = el.getBoundingClientRect();
    const dx = clamp((e.clientX - b.left - b.width / 2) / Math.max(240, innerWidth / 3), -1, 1);
    lookTo = dx * 0.6; leanTo = dx * 0.22;
    if (quiet()) { look = lookTo; draw(); }
  }, { passive: true });
  document.documentElement.addEventListener('pointerleave', () => { lookTo = 0.52; leanTo = 0; });

  canvas.addEventListener('pointerdown', (e) => {
    dragging = true; moved = 0; lastX = e.clientX; lastT = e.timeStamp; spin = 0;
    canvas.setPointerCapture(e.pointerId); canvas.style.cursor = 'grabbing';
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    const dx = e.clientX - lastX, k = 5.2 / Math.max(200, el.clientWidth);
    yaw += dx * k; moved += Math.abs(dx);
    spin = dx * k / Math.max(1, e.timeStamp - lastT) * 1000;
    lastX = e.clientX; lastT = e.timeStamp;
    if (quiet()) draw();
  });
  const up = (e) => {
    if (!dragging) return;
    dragging = false; released = t; canvas.style.cursor = 'grab';
    if (e.type === 'pointerup' && moved < 6) play();
  };
  canvas.addEventListener('pointerup', up); canvas.addEventListener('pointercancel', up);
  // It stands still while the mouse is on it, so that one can click it.
  canvas.addEventListener('pointerenter', (e) => { if (e.pointerType !== 'touch') { over = true; wave(); } });
  canvas.addEventListener('pointerleave', () => { over = false; });
  el.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); play(); }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault(); yaw += e.key === 'ArrowLeft' ? -0.35 : 0.35; released = t; draw();
    }
  });

  // ---- walking -----------------------------------------------------------
  const nearest = (angle) => angle + Math.round((yaw - angle) / (2 * Math.PI)) * 2 * Math.PI;
  function put() { el.style.transform = range ? `translateX(${((place - 1) * range).toFixed(2)}px)` : ''; }
  function walk(dt) {
    const busy = over || dragging || t - hopAt < 1.05 || t - released < 2.5 || el.matches(':focus-visible');
    if (goal === null && !busy && range > 12 && t > strollAt) goal = place > 0.02 ? 0 : range < 120 ? 1 : 0.5 + 0.5 * Math.random();
    const left = goal === null ? 0 : (goal - place) * range, way = Math.sign(left);
    if (goal !== null && Math.abs(left) < 0.5) {
      place = goal;
      if (goal === 0) { if (!low()) waveAt = t + 0.5; strollAt = t + 13 + Math.random() * 9; } else strollAt = t + 1.5 + Math.random() * 2;
      goal = null;
    }
    const turned = way && Math.abs(yaw - nearest(way * SIDE_YAW)) < 0.45;
    const wanted = turned && !busy ? clamp(Math.abs(left) / unit, 0.4, 1) : 0;
    gait += (wanted - gait) * (1 - Math.exp(-9 * dt));
    if (way && turned) {
      const go = Math.min(Math.abs(left), gait * PACE * (1 - 0.5 * feel.sad) * unit * dt);
      place += way * go / range;
      stride += go / unit * 1.3 / STEP;                      // the standing foot stays on its spot
      put();
    }
    // The knight on its head looks where it goes.
    let ahead = way ? (way < 0 ? Math.PI : 0) - yaw : 0;
    ahead -= Math.round(ahead / (2 * Math.PI)) * 2 * Math.PI;
    turn += (ahead - turn) * (1 - Math.exp(-6 * dt));
    return busy || !way ? null : nearest(way * SIDE_YAW);
  }

  // ---- animation ---------------------------------------------------------
  function pose() {
    const still = quiet(), { think, happy, sad, even } = feel;
    const h = clamp((t - hopAt) / 1.05, 0, 1);              // crouch, jump, land
    let y = 0, sq = 1;
    if (!still && h > 0 && h < 1) {
      if (h < 0.18) sq = 1 - 0.07 * ease(h / 0.18);
      else if (h < 0.74) { const u = (h - 0.18) / 0.56; y = 4 * u * (1 - u) * 0.55; sq = 1 + 0.035 * Math.sin(u * Math.PI); }
      else sq = 1 - 0.06 * Math.sin((h - 0.74) / 0.26 * Math.PI);
    }
    const breathe = still ? 0 : Math.sin(t * 1.9) * (1 + 2 * sad);
    const big = Math.min(1, gait * 1.4), swing = big * Math.sin(stride), lift = big * Math.cos(stride);
    bot.position.y = y - 0.1 * swing * swing; bot.scale.set(1 / Math.sqrt(sq), sq, 1 / Math.sqrt(sq));
    bot.rotation.y = yaw + lean;
    bot.rotation.z = still ? 0 : Math.sin(t * 0.95) * 0.008 - 0.055 * lift + 0.03 * even * Math.sin(t * 2.2);
    bot.rotation.x = 0.07 * sad;
    floor.material.opacity = 1 - y * 0.7; floor.scale.setScalar(1 - y * 0.16);
    floor.scale.x *= 1 - 0.35 * Math.abs(Math.sin(bot.rotation.y));
    for (const { leg, foot, side } of legs) {
      leg.rotation.x = side * swing * Math.asin(STEP / HIP);
      leg.position.y = HIP + 0.17 * Math.max(0, -side * lift);
      foot.rotation.x = -0.5 * leg.rotation.x;
    }

    knight.rotation.y = turn + (h > 0.18 && h < 0.86 && !still ? ease((h - 0.18) / 0.68) * Math.PI * 2 : 0);
    knight.rotation.z = 0.16 * think - 0.42 * sad + (still ? 0 : 0.03 * think * Math.sin(t * 1.3));
    knight.rotation.x = 0.2 * even;
    knight.position.y = 7 + (still ? 0 : y * 0.22 + breathe * 0.012);
    const w = clamp((t - waveAt) / 2.2, 0, 1), env = still ? 0 : Math.sin(Math.min(1, w) * Math.PI) * (1 - clamp(sad + even + happy, 0, 1));
    // Thinking it taps its head, happy it throws both arms up, sad it lets them hang, and
    // after a draw it holds a hand out flat: so-so.
    const beat = still ? 0 : Math.sin(t * 9), tap = still ? 0 : Math.max(0, Math.sin(t * 7)) * (Math.sin(t * 1.1) > 0 ? 1 : 0);
    const held = 1 - env, stays = 1 - big;
    arm.rotation.z = env * (0.10 + 0.13 * Math.sin(w * Math.PI * 6)) + breathe * 0.012
      + held * (think * stays * (0.5 - 0.09 * tap) + happy * (0.32 + 0.14 * beat) - 1.95 * sad - 0.72 * even);
    hand.rotation.z = env * 0.30 * Math.sin(w * Math.PI * 6 - 0.7) + held * (think * stays * 0.3 - 0.35 * even);
    hand.rotation.x = still ? 0 : held * even * 0.55 * Math.sin(t * 5);
    hip.rotation.z = breathe * 0.01 - happy * (0.55 - 0.14 * beat) + 0.1 * sad;
    arm.rotation.x = 0.2 * swing;
    hip.rotation.x = arm.rotation.x - Math.PI * happy;       // it swings forward and up, elbow outwards
    torso.scale.set(1 + breathe * 0.0025, 1, 1 + breathe * 0.006);

    // It changes its eye behind a blink.
    const next = MOODS[mood] ?? 'round', b = clamp((t - blinkAt) / 0.17, 0, 1);
    if (next !== face && (still || (b >= 0.5 && b < 1))) face = next;
    else if (next !== face && b <= 0) blinkAt = t;
    for (const name in faces) faces[name].visible = name === face;
    eye.scale.y = still ? 1 : Math.max(0.08, Math.abs(1 - 2 * b)) || 1;
    if (b >= 1) blinkAt = t + 2.2 + Math.random() * 4;
    disc.scale.y = size0.y * (1 - 0.55 * sad); disc.rotation.z = -0.32 * sad;
    // The eye slides along the visor, which curves back towards its ends.
    const x = face === 'dots' ? 0.45 * look : face === 'round' ? look * (1 - 0.3 * sad) : 0.8 * look;
    eye.position.x = x - 0.52; eye.position.y = 5.71 - 0.12 * sad; eye.position.z = -0.05 * (x * x - 0.27);
    faces.dots.children.forEach((dot, i) => {
      const p = still ? 0.5 : 0.5 + 0.5 * Math.sin(t * 5.5 - i * 1.1);
      dot.scale.setScalar(0.62 + 0.5 * p); dot.scale.z *= 0.6; dot.position.y = 0.05 * p;
      const at = x + dot.position.x; dot.position.z = -0.05 * (at * at - x * x);
    });
    const [wide, high] = { round: [0.92, 0.92 - 0.4 * sad], smile: [1.05, 0.85], line: [1.15, 0.55], dots: [1.7, 0.6] }[face];
    glow.scale.set(wide, high, 1);
    glow.material.opacity = clamp(Math.cos(bot.rotation.y) * 2 - 0.9, 0, 1) * eye.scale.y * (1 - 0.45 * sad);   // hidden once the face turns away
  }
  function draw() {
    if (quiet()) for (const name in feel) feel[name] = name === mood ? 1 : 0;
    pose(); renderer.render(scene, camera);
  }
  function frame(now) {
    raf = 0; if (!visible || document.hidden || quiet()) return;
    const dt = Math.min(0.05, (now - prev) / 1000 || 0.016); prev = now; t += dt;
    const heading = walk(dt);
    if (!dragging) {
      yaw += spin * dt; spin *= Math.exp(-3 * dt);
      if (t - released > 2.5) {                              // drift back to the logo's angle
        yaw += ((heading ?? nearest(REST_YAW)) - yaw) * (1 - Math.exp(-(heading === null ? 3 : 5) * dt));
      }
    }
    look += ((heading === null ? lookTo : 0) - look) * (1 - Math.exp(-9 * dt)); lean += ((heading === null ? leanTo : 0) - lean) * (1 - Math.exp(-4 * dt));
    for (const name in feel) feel[name] += ((name === mood ? 1 : 0) - feel[name]) * (1 - Math.exp(-5 * dt));
    if (mood === 'happy' && t > cheerAt && !dragging) { hopAt = t; cheerAt = t + (t - since < 4 ? 1.3 : 5 + Math.random() * 4); }
    if (t > twitchAt && goal === null) { if (!mood) wave(); twitchAt = t + 11 + Math.random() * 8; }
    draw(); start();
  }
  function start() { if (!raf && visible && !document.hidden && !quiet()) raf = requestAnimationFrame(frame); }
  function size() {
    range = Math.max(0, parseFloat(getComputedStyle(el).left) || 0); put();
    const w = el.clientWidth, hgt = el.clientHeight; if (!w || !hgt) return;
    renderer.setPixelRatio(Math.min(2, devicePixelRatio)); renderer.setSize(w, hgt, false);
    unit = hgt / 10.4;                                       // pixels, from the camera's distance and angle
    camera.aspect = w / hgt; camera.fov = 20 * Math.max(1, 0.94 / camera.aspect);
    camera.updateProjectionMatrix(); draw();
  }
  new ResizeObserver(size).observe(el);
  addEventListener('resize', size);
  new IntersectionObserver(([e]) => { visible = e.isIntersecting; prev = performance.now(); start(); }).observe(el);
  document.addEventListener('visibilitychange', () => { prev = performance.now(); start(); });
  calm.addEventListener('change', () => { draw(); start(); });
  size(); if (!range) waveAt = 0.4;
  start();
  return {
    play, wave, mood: setMood,
    walk: (to) => { goal = clamp(to, 0, 1); },
    rest: (on) => {
      resting = on;
      if (on) { goal = null; gait = turn = spin = lean = 0; yaw = nearest(REST_YAW); strollAt = t + 2; draw(); } else { prev = performance.now(); start(); }
    },
  };
}

for (const el of document.querySelectorAll('[data-labzero-mascot]')) {
  mount(el).then((api) => { el.mascot = api; el.dispatchEvent(new CustomEvent('mascot')); }).catch((e) => { console.warn('LabZero mascot:', e.message); });
}
