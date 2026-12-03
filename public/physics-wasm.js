/**
 * Drop-in shape for `physics-rapier.js`: `init` / `createWorld`, then
 * `step`, `state`, `hold`, `drag`, `launch`, `letRoll`, `reset`.
 *
 * The live page still imports `physics-rapier.js`. This module is the
 * swap target. It does not load `vendor/rapier`, and nothing in the
 * current module graph imports it, so the site does not fetch two
 * physics engines.
 *
 * JavaScript keeps the frame clock, the camera, the DOM, and Three.js.
 * The wasm module owns the rigid body, the single Rapier step, launch
 * velocity, and the isolated xG job.
 */

import initWasm, {
  WasmWorld,
  constants as wasmConstants,
  launch_from_aim as wasmLaunchFromAim,
  xg_cancel,
  xg_dispose,
  xg_poll,
  xg_run,
  xg_start,
} from './vendor/aaronyuelin-wasm/aaronyuelin_wasm.js';
import {
  BALL_RADIUS,
  BAR,
  CELLS_X,
  CELLS_Y,
  GOAL,
  GOAL_HEIGHT,
  GOAL_WIDTH,
  OPENING,
  RESTING,
  ROOM,
  openingRect,
} from './config.js?v=2026.11.23-r10';

export {
  BALL_RADIUS,
  BAR,
  CELLS_X,
  CELLS_Y,
  GOAL,
  GOAL_HEIGHT,
  GOAL_WIDTH,
  OPENING,
  RESTING,
  ROOM,
  openingRect,
};

export const G = 9.81;
export const H = 1 / 120;
export const MASS = 0.43;
export const FRICTION = 0.55;
export const RESTITUTION = 0.80;

const BAR_NAME = [null, 'left', 'right', 'divider-v', 'bottom', 'top', 'divider-h'];
const WALL_KIND = [null, 'floor', 'ceil', 'left', 'right', 'front', 'back', 'bar'];

let ready = false;

function finiteOrNaN(value) {
  return Number.isFinite(value) ? value : NaN;
}

function vec(x, y, z) {
  return { x, y, z };
}

/**
 * Instantiate the prebuilt wasm. Pass `{ module_or_path }` to override
 * the same-origin fetch (Node tests hand the bytes in). A failed init
 * rejects; there is no fallback to `physics.js`.
 */
export async function init(input) {
  if (ready) return;
  await initWasm(input);
  ready = true;
}

export const initRapier = init;

export function wasmReady() {
  return ready;
}

function requireReady() {
  if (!ready) throw new Error('init() must be awaited before using the wasm world');
}

function readState(inner) {
  const pose = inner.pose();
  const px = pose[0];
  const py = pose[1];
  const pz = pose[2];
  const qx = pose[3];
  const qy = pose[4];
  const qz = pose[5];
  const qw = pose[6];
  const vx = pose[7];
  const vy = pose[8];
  const vz = pose[9];
  const sx = pose[10];
  const sy = pose[11];
  const sz = pose[12];
  const time = pose[13];
  const shotId = pose[14];
  const flags = pose[15];
  const book = inner.book();
  const goalCount = book[0];
  const goals = [];
  for (let i = 0; i < goalCount; i += 1) goals.push(book[1 + i]);
  const redCount = book[11];
  const reds = [];
  for (let i = 0; i < redCount; i += 1) reds.push(book[12 + i]);
  const lastGoal = book[22] < 0 ? null : { cell: book[22], t: book[23] };
  const lastBar = book[24] < 0 ? null : {
    cell: book[24],
    bar: BAR_NAME[book[25]] ?? null,
    t: book[26],
    speed: book[27],
  };
  return {
    pos: vec(px, py, pz),
    vel: vec(vx, vy, vz),
    spin: vec(sx, sy, sz),
    quat: { x: qx, y: qy, z: qz, w: qw },
    supported: (flags & 2) !== 0,
    time,
    goals,
    reds,
    lastGoal,
    lastBar,
    shotId,
    awake: (flags & 1) !== 0,
  };
}

function decodeEvents(raw) {
  const count = raw[0];
  const out = [];
  for (let i = 0; i < count; i += 1) {
    const o = 1 + i * 16;
    const type = raw[o];
    const cell = raw[o + 1];
    const t = raw[o + 2];
    const point = vec(raw[o + 3], raw[o + 4], raw[o + 5]);
    const speed = raw[o + 6];
    if (type === 1) {
      out.push({ type: 'goal', cell, t, point });
    } else if (type === 2) {
      out.push({
        type: 'bar',
        cell,
        bar: BAR_NAME[raw[o + 7]] ?? null,
        barRect: {
          minX: raw[o + 8],
          maxX: raw[o + 9],
          minY: raw[o + 10],
          maxY: raw[o + 11],
        },
        point,
        speed,
        normal: vec(0, 0, 0),
      });
    } else if (type === 3) {
      out.push({
        type: 'floor',
        speed,
        point,
        normal: vec(raw[o + 13], raw[o + 14], raw[o + 15]),
      });
    } else if (type === 4) {
      out.push({
        type: 'wall',
        kind: WALL_KIND[raw[o + 12]] ?? 'wall',
        speed,
        point,
        normal: vec(0, 0, 0),
      });
    } else if (type === 5) {
      out.push({ type: 'settled', pos: point });
    }
  }
  return out;
}

function decodeXg(raw) {
  return {
    id: raw[0],
    cancelled: raw[1] === 1,
    hits: raw[2],
    trials: raw[3],
    total: raw[4],
    probability: Number.isFinite(raw[5]) ? raw[5] : null,
    seed: raw[6] >>> 0,
    done: raw[7] === 1,
  };
}

export function createWorld() {
  requireReady();
  const inner = new WasmWorld();
  return {
    radius: BALL_RADIUS,
    mass: MASS,
    friction: FRICTION,
    get time() { return inner.time(); },
    get shotId() { return inner.shot_id(); },
    get awake() { return inner.awake(); },
    state() { return readState(inner); },
    step(dt = H) { return decodeEvents(inner.step(dt)); },
    hold(init = {}) {
      inner.hold(finiteOrNaN(init.x), finiteOrNaN(init.z));
      return readState(inner);
    },
    drag(init = {}) {
      inner.drag(finiteOrNaN(init.x), finiteOrNaN(init.z));
      return readState(inner);
    },
    releaseHand() { inner.release_hand(); },
    letRoll() {
      inner.let_roll();
      return readState(inner);
    },
    launch(l = {}) {
      inner.launch(Number(l.vx) || 0, Number(l.vy) || 0, Number(l.vz) || 0);
      return readState(inner);
    },
    reset(init = {}) {
      inner.reset(finiteOrNaN(init.x), finiteOrNaN(init.z));
      return readState(inner);
    },
    place(init = {}) {
      inner.place(Number(init.x) || 0, Number(init.y) || 0, Number(init.z) || 0);
      return readState(inner);
    },
    free() { inner.free(); },
  };
}

export function launchFromAim(ball, aim, charge, release = 0) {
  requireReady();
  if (!ball || !aim) return null;
  const out = wasmLaunchFromAim(ball.x, ball.y, ball.z, aim.x, aim.y, aim.z, charge, release);
  if (!out.length) return null;
  return { vx: out[0], vy: out[1], vz: out[2] };
}

export function wasmConstantTable() {
  requireReady();
  return wasmConstants();
}

export function xgStart(spec) {
  requireReady();
  return xg_start(JSON.stringify(spec));
}

export function xgPoll(chunk = 8) {
  requireReady();
  return decodeXg(xg_poll(chunk));
}

export function xgCancel(id) {
  requireReady();
  xg_cancel(id);
}

export function xgDispose() {
  if (!ready) return;
  xg_dispose();
}

export function xgRun(spec) {
  requireReady();
  return decodeXg(xg_run(JSON.stringify(spec)));
}
