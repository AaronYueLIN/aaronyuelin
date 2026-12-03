/**
 * Isolated xG worker over the same `aaronyuelin-wasm` artifact as the
 * playable world. `sim-xg-client.js` loads this file. It does not import
 * the JS-compat Rapier build.
 *
 * Message protocol: init, run, cancel, dispose. A run that arrives before
 * init finishes waits on the same `init()` promise. Chunks yield so a
 * cancel message can land between trials.
 */
import { init, wasmReady, xgCancel, xgDispose, xgPoll, xgStart } from './physics-wasm.js?v=2026.11.23-r10';

let generation = 0;
let ready = null;

function ensureInit() {
  if (!ready) ready = init();
  return ready;
}

function yieldSlice() {
  return new Promise((resolve) => {
    setTimeout(resolve, 0);
  });
}

self.onmessage = async (event) => {
  const msg = event.data || {};
  if (msg.type === 'init') {
    try {
      await ensureInit();
      self.postMessage({ type: 'ready' });
    } catch (error) {
      self.postMessage({ type: 'init-error', message: String(error?.message ?? error) });
    }
    return;
  }
  if (msg.type === 'cancel') {
    generation += 1;
    if (wasmReady()) xgCancel(msg.id ?? 0);
    self.postMessage({ type: 'cancelled', id: msg.id ?? null });
    return;
  }
  if (msg.type === 'dispose') {
    generation += 1;
    xgDispose();
    self.postMessage({ type: 'disposed', id: msg.id ?? null });
    return;
  }
  if (msg.type !== 'run') return;
  const id = msg.id;
  const myGen = (generation += 1);
  const spec = { id, ...(msg.spec || {}) };
  try {
    await ensureInit();
    if (myGen !== generation) {
      self.postMessage({ type: 'cancelled', id });
      return;
    }
    xgStart(spec);
    const chunk = Math.max(1, Math.floor(spec.chunk ?? 8));
    let partial = null;
    while (myGen === generation) {
      partial = xgPoll(chunk);
      if (myGen !== generation || partial.cancelled) break;
      self.postMessage({
        type: 'progress',
        id,
        hits: partial.hits,
        trials: partial.trials,
        total: partial.total,
        probability: partial.probability,
        seed: partial.seed,
      });
      if (partial.done) break;
      await yieldSlice();
    }
    if (myGen !== generation || partial?.cancelled) {
      self.postMessage({ type: 'cancelled', id });
      return;
    }
    self.postMessage({
      type: 'done',
      id,
      result: {
        cancelled: false,
        hits: partial.hits,
        trials: partial.trials,
        probability: partial.probability,
        seed: partial.seed,
      },
    });
  } catch (error) {
    if (myGen !== generation) return;
    self.postMessage({
      type: 'error',
      id,
      message: String(error?.message ?? error),
    });
  }
};
