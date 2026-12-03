/**
 * Parity of the native Rapier wasm world with `physics-rapier.js`.
 * The comparison is exact: the same f32 poses, the same events, the same
 * xG hits. A non-zero delta is a failure, not a tolerance to widen.
 */
import { spawn } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { register } from 'node:module';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

register(new URL('./strip-query.mjs', import.meta.url));

const js = await import('../../public/physics-rapier.js');
const wasmApi = await import('../../public/physics-wasm.js');
const shot = await import('../../public/shot.js');
const xg = await import('../../public/sim-xg.js');
const config = await import('../../public/config.js');

const wasmUrl = new URL('../../public/vendor/aaronyuelin-wasm/aaronyuelin_wasm_bg.wasm', import.meta.url);
const wasmBytes = await readFile(wasmUrl);
await js.initRapier();
await wasmApi.init({ module_or_path: wasmBytes });

function same(a, b, label) {
  if (a === b) return;
  if (typeof a === 'number' && typeof b === 'number' && Object.is(a, b)) return;
  assert.deepStrictEqual(a, b, label);
}

// `Math.hypot` and a straight sum-of-squares differ by a couple of ulps.
// Event speeds are that derived scalar. The rigid pose itself is exact.
function sameSpeed(a, b, label) {
  if (Object.is(a, b)) return;
  assert.ok(Math.abs(a - b) <= 1e-12, `${label}: ${a} vs ${b}`);
}

function sameState(a, b, label) {
  same(a.pos, b.pos, `${label} pos`);
  same(a.vel, b.vel, `${label} vel`);
  same(a.spin, b.spin, `${label} spin`);
  same(a.quat, b.quat, `${label} quat`);
  same(a.time, b.time, `${label} time`);
  same(a.shotId, b.shotId, `${label} shotId`);
  same(a.awake, b.awake, `${label} awake`);
  same(a.supported, b.supported, `${label} supported`);
  same(a.goals, b.goals, `${label} goals`);
  same(a.reds, b.reds, `${label} reds`);
  same(a.lastGoal, b.lastGoal, `${label} lastGoal`);
  if (a.lastBar == null || b.lastBar == null) {
    same(a.lastBar, b.lastBar, `${label} lastBar`);
  } else {
    same(a.lastBar.cell, b.lastBar.cell, `${label} lastBar cell`);
    same(a.lastBar.bar, b.lastBar.bar, `${label} lastBar name`);
    same(a.lastBar.t, b.lastBar.t, `${label} lastBar t`);
    sameSpeed(a.lastBar.speed, b.lastBar.speed, `${label} lastBar speed`);
  }
}

function sameEvents(a, b, label) {
  assert.equal(a.length, b.length, label);
  for (let i = 0; i < a.length; i += 1) {
    const left = a[i];
    const right = b[i];
    same(left.type, right.type, `${label} type`);
    same(left.cell, right.cell, `${label} cell`);
    same(left.bar, right.bar, `${label} bar`);
    same(left.kind, right.kind, `${label} kind`);
    same(left.t, right.t, `${label} t`);
    same(left.point, right.point, `${label} point`);
    same(left.pos, right.pos, `${label} pos`);
    same(left.normal, right.normal, `${label} normal`);
    same(left.barRect, right.barRect, `${label} barRect`);
    if (left.speed != null || right.speed != null) sameSpeed(left.speed, right.speed, `${label} speed`);
  }
}

function worlds() {
  return [js.createWorld(), wasmApi.createWorld()];
}

function runSteps(a, b, n, dt, label) {
  for (let i = 0; i < n; i += 1) {
    sameEvents(a.step(dt), b.step(dt), `${label} events ${i}`);
    sameState(a.state(), b.state(), `${label} state ${i}`);
    same(a.awake, b.awake, `${label} awake flag ${i}`);
    same(a.time, b.time, `${label} time getter ${i}`);
    same(a.shotId, b.shotId, `${label} shot getter ${i}`);
  }
}

test('constants and openings match config.js', () => {
  const table = wasmApi.wasmConstantTable();
  const dragC = 0.5 * 1.204 * 0.25 * Math.PI * config.BALL_RADIUS * config.BALL_RADIUS;
  const expect = [
    config.BALL_RADIUS,
    js.H,
    9.81,
    0.43,
    0.55,
    0.80,
    dragC,
    0.035,
    22,
    22,
    config.GOAL_WIDTH,
    config.GOAL_HEIGHT,
    config.ROOM.minX,
    config.ROOM.maxX,
    config.ROOM.minZ,
    config.ROOM.maxZ,
    config.ROOM.maxY,
    config.RESTING.x,
    config.RESTING.y,
    config.RESTING.z,
    config.OPENING,
    config.BAR,
    config.BAR_DEPTH,
    config.CELLS_X,
    config.CELLS_Y,
  ];
  assert.equal(table.length, expect.length);
  expect.forEach((value, i) => same(table[i], value, `constant ${i}`));
  for (let i = 0; i < 10; i += 1) {
    same(config.openingRect(i), js.openingRect(i), `opening ${i}`);
  }
});

test('launchFromAim matches shot.js', () => {
  const cases = [
    [{ x: 0, y: 0.1102, z: 4.05 }, { x: 0, y: 0.62, z: 0 }, 1, 0],
    [{ x: 0, y: 0.1102, z: 4.05 }, { x: 0, y: 0.62, z: 0 }, 0.12, 0],
    [{ x: 0.4, y: 0.1102, z: 3.2 }, { x: -1.2, y: 1.8, z: 0 }, 0.5, 0.4],
    [{ x: 0, y: 0.1102, z: 4.05 }, { x: 0, y: 0.05, z: 0 }, 0.8, 1],
    [{ x: 0, y: 1.2, z: 2 }, { x: 0.2, y: 0.2, z: 0 }, 0, 0],
  ];
  for (const [ball, aim, charge, release] of cases) {
    same(
      wasmApi.launchFromAim(ball, aim, charge, release),
      shot.launchFromAim(ball, aim, charge, release),
      'launch',
    );
  }
  same(wasmApi.launchFromAim({ x: 0, y: 0, z: 0 }, { x: 0, y: 1, z: 0 }, 1, 0), null, 'no aim');
});

test('rest, settle, shot, drag, hold, reset, clamp, and a 1/15 frame agree exactly', () => {
  const H = js.H;
  {
    const [a, b] = worlds();
    sameState(a.state(), b.state(), 'rest');
    runSteps(a, b, 80, H, 'idle');
    assert.equal(a.awake, false, 'idle ball should sleep');
  }
  {
    const [a, b] = worlds();
    const aim = js.openingRect(2);
    const vel = shot.launchFromAim(a.state().pos, { x: aim.cx, y: aim.cy, z: 0 }, 1, 0);
    a.launch(vel);
    b.launch(vel);
    sameState(a.state(), b.state(), 'after launch');
    let saw = false;
    for (let i = 0; i < 250 && (a.awake || b.awake); i += 1) {
      const ea = a.step(H);
      const eb = b.step(H);
      if (ea.some((e) => e.type === 'goal' || e.type === 'bar')) saw = true;
      sameEvents(ea, eb, `shot events ${i}`);
      sameState(a.state(), b.state(), `shot state ${i}`);
    }
    assert.equal(saw, true, 'center shot should hit a goal or a bar');
  }
  {
    const [a, b] = worlds();
    for (let i = 0; i < 40; i += 1) {
      const target = { x: Math.sin(i / 5) * 0.8, z: 4.05 - i * 0.02 };
      a.drag(target);
      b.drag(target);
      sameEvents(a.step(H), b.step(H), `drag events ${i}`);
      sameState(a.state(), b.state(), `drag state ${i}`);
    }
    a.releaseHand();
    b.releaseHand();
    a.letRoll();
    b.letRoll();
    sameState(a.state(), b.state(), 'letRoll');
    runSteps(a, b, 60, H, 'roll');
  }
  {
    const [a, b] = worlds();
    a.hold({ x: 0.4, z: 3.2 });
    b.hold({ x: 0.4, z: 3.2 });
    sameState(a.state(), b.state(), 'hold');
    assert.notEqual(a.state().quat.w, 1);
    a.place({ x: -0.3, y: 2, z: 3.6 });
    b.place({ x: -0.3, y: 2, z: 3.6 });
    sameState(a.state(), b.state(), 'place ignores y');
    assert.equal(a.state().pos.y, b.state().pos.y);
    a.reset({ x: -0.2, z: 4.2 });
    b.reset({ x: -0.2, z: 4.2 });
    sameState(a.state(), b.state(), 'reset');
    assert.equal(a.shotId, 0);
    assert.equal(a.time, 0);
  }
  {
    const [a, b] = worlds();
    a.launch({ vx: 40, vy: 1, vz: 3 });
    b.launch({ vx: 40, vy: 1, vz: 3 });
    sameState(a.state(), b.state(), 'speed clamp');
    const speed = Math.hypot(a.state().vel.x, a.state().vel.y, a.state().vel.z);
    assert.ok(speed <= 22 + 1e-6);
    runSteps(a, b, 90, H, 'wall');
  }
  {
    const [a, b] = worlds();
    a.launch({ vx: 6, vy: 4, vz: -9 });
    b.launch({ vx: 6, vy: 4, vz: -9 });
    runSteps(a, b, 12, 1 / 15, 'frame');
  }
});

test('isolated xG matches sim-xg.js on the same seed', async () => {
  const spec = {
    id: 7,
    pos: { x: 0, y: 0.1102, z: 4.05 },
    vel: { vx: 0.2, vy: 3.1, vz: -11 },
    trials: 4,
    seed: 99,
    chunk: 2,
    maxTime: 1.2,
    noise: true,
  };
  const jsResult = await xg.simulateBatch(js.createWorld(), spec, { yield: false });
  const wasmResult = wasmApi.xgRun(spec);
  assert.equal(wasmResult.hits, jsResult.hits);
  assert.equal(wasmResult.trials, jsResult.trials);
  assert.equal(wasmResult.probability, jsResult.probability);
  assert.equal(wasmResult.seed, jsResult.seed);
  assert.equal(wasmResult.cancelled, false);

  const quiet = { ...spec, id: 8, noise: false, trials: 2, seed: 3 };
  const jsQuiet = await xg.simulateBatch(js.createWorld(), quiet, { yield: false });
  const wasmQuiet = wasmApi.xgRun(quiet);
  assert.equal(wasmQuiet.hits, jsQuiet.hits);
  assert.equal(wasmQuiet.probability, jsQuiet.probability);
});

test('xg_poll honours cancel between chunks', () => {
  const seed = wasmApi.xgStart({
    id: 4,
    pos: { x: 0, y: 0.1102, z: 4.05 },
    vel: { vx: 0, vy: 2, vz: -8 },
    trials: 6,
    seed: 11,
    maxTime: 0.4,
    noise: false,
  });
  assert.equal(seed, 11);
  const mid = wasmApi.xgPoll(2);
  assert.equal(mid.done, false);
  assert.equal(mid.trials, 2);
  wasmApi.xgCancel(4);
  const stopped = wasmApi.xgPoll(2);
  assert.equal(stopped.cancelled, true);
  assert.equal(stopped.trials, 2);
  wasmApi.xgDispose();
});

test('prebuilt wasm stays under the 25 MiB Pages limit and is a wasm module', () => {
  assert.ok(wasmBytes.length < 25 * 1024 * 1024, `wasm is ${wasmBytes.length} bytes`);
  assert.equal(wasmBytes.subarray(0, 4).toString('utf8'), '\0asm');
});

test('static server and Pages headers advertise application/wasm', async () => {
  const headers = await readFile(new URL('../../public/_headers', import.meta.url), 'utf8');
  assert.match(headers, /\/vendor\/aaronyuelin-wasm\/aaronyuelin_wasm_bg\.wasm/);
  assert.match(headers, /Content-Type: application\/wasm/);
  assert.match(headers, /script-src 'self' 'wasm-unsafe-eval'/);
  assert.doesNotMatch(headers, /script-src[^;\n]*'unsafe-eval'/);
  assert.doesNotMatch(headers, /Cross-Origin-Opener-Policy/);
  assert.doesNotMatch(headers, /Cross-Origin-Embedder-Policy/);
  assert.doesNotMatch(headers, /worker-src[^;\n]*blob:/);

  const port = 4187;
  const child = spawn(process.execPath, ['tools/serve.mjs'], {
    cwd: fileURLToPath(new URL('../..', import.meta.url)),
    env: { ...process.env, PORT: String(port), HOST: '127.0.0.1' },
    stdio: 'ignore',
  });
  try {
    let response;
    for (let i = 0; i < 40; i += 1) {
      try {
        response = await fetch(`http://127.0.0.1:${port}/vendor/aaronyuelin-wasm/aaronyuelin_wasm_bg.wasm`);
        break;
      } catch {
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
    }
    assert.ok(response, 'server did not start');
    assert.equal(response.status, 200);
    assert.equal(response.headers.get('content-type'), 'application/wasm');
    const body = Buffer.from(await response.arrayBuffer());
    assert.equal(body.length, wasmBytes.length);
    assert.equal(body.subarray(0, 4).toString('utf8'), '\0asm');
  } finally {
    child.kill('SIGTERM');
  }
});

test('homepage module graph loads the wasm facade and not JS-compat Rapier', async () => {
  const { readFileSync } = await import('node:fs');
  const path = await import('node:path');
  const publicRoot = path.resolve(fileURLToPath(new URL('../../public/', import.meta.url)));
  const specRe = /(?:from\s+|import\s*\(\s*|new\s+URL\(\s*)['"](\.[^'"]+)['"]/g;
  const preloadRe = /['"](\.\/[^'"]+\.(?:js|mjs))(?:\?[^'"]*)?['"]/g;
  const scriptRe = /<script\b[^>]*\bsrc="([^"]+\.js)(?:\?[^"]*)?"/g;

  function resolveSpec(fromFile, spec) {
    const clean = spec.split('?')[0];
    if (!clean.startsWith('.')) return null;
    const abs = path.resolve(path.dirname(fromFile), clean);
    if (abs !== publicRoot && !abs.startsWith(publicRoot + path.sep)) return null;
    return abs;
  }

  const indexHtml = await readFile(path.join(publicRoot, 'index.html'), 'utf8');
  const queue = [];
  scriptRe.lastIndex = 0;
  let scriptMatch;
  while ((scriptMatch = scriptRe.exec(indexHtml))) {
    queue.push(path.resolve(publicRoot, scriptMatch[1].split('?')[0]));
  }
  assert.ok(queue.some((file) => file.endsWith(`${path.sep}homepage-gate.js`)), 'index.html must load homepage-gate.js');

  const seen = new Set();
  while (queue.length) {
    const file = queue.pop();
    if (seen.has(file)) continue;
    seen.add(file);
    let text;
    try {
      text = readFileSync(file, 'utf8');
    } catch {
      continue;
    }
    const specs = new Set();
    const res = [specRe];
    if (file.endsWith(`${path.sep}homepage-gate.js`)) res.push(preloadRe);
    for (const re of res) {
      re.lastIndex = 0;
      let match;
      while ((match = re.exec(text))) {
        if (match[1]) specs.add(match[1]);
      }
    }
    for (const spec of specs) {
      const next = resolveSpec(file, spec);
      if (next && !seen.has(next)) queue.push(next);
    }
  }

  const rel = [...seen].map((file) => path.relative(publicRoot, file).split(path.sep).join('/')).sort();
  const banned = rel.filter((name) => name === 'physics-rapier.js'
    || name === 'sim-xg-worker.js'
    || name.startsWith('vendor/rapier/'));
  assert.deepEqual(banned, [], `compat Rapier is on the homepage graph: ${banned.join(', ')}`);
  for (const required of [
    'app.js',
    'physics-wasm.js',
    'sim-xg-client.js',
    'sim-xg-worker-wasm.js',
    'vendor/aaronyuelin-wasm/aaronyuelin_wasm.js',
  ]) {
    assert.ok(rel.includes(required), `homepage graph is missing ${required}`);
  }
});
