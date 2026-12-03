/* tslint:disable */
/* eslint-disable */
export function constants(): Float64Array;
export function opening_rect(index: number): Float64Array;
export function launch_from_aim(px: number, py: number, pz: number, ax: number, ay: number, az: number, charge: number, release: number): Float64Array;
export function xg_start(spec_json: string): number;
export function xg_poll(chunk: number): Float64Array;
export function xg_cancel(id: number): void;
export function xg_dispose(): void;
/**
 * Runs the whole job on the isolated workspace world. `xg_cancel` is
 * observed between chunks when this call's progress hook is not used;
 * the worker should `xg_poll` so the event loop can deliver cancel.
 */
export function xg_run(spec_json: string): Float64Array;
export class WasmWorld {
  free(): void;
  release_hand(): void;
  constructor();
  book(): Float64Array;
  drag(x: number, z: number): void;
  hold(x: number, z: number): void;
  pose(): Float64Array;
  step(dt: number): Float64Array;
  time(): number;
  awake(): boolean;
  /**
   * Live `physics-rapier.js` `place` is `hold` and does not apply `y`.
   */
  place(x: number, y: number, z: number): void;
  reset(x: number, z: number): void;
  launch(vx: number, vy: number, vz: number): void;
  shot_id(): number;
  let_roll(): void;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_wasmworld_free: (a: number, b: number) => void;
  readonly constants: () => number;
  readonly launch_from_aim: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => number;
  readonly opening_rect: (a: number) => number;
  readonly wasmworld_awake: (a: number) => number;
  readonly wasmworld_book: (a: number) => number;
  readonly wasmworld_drag: (a: number, b: number, c: number) => void;
  readonly wasmworld_hold: (a: number, b: number, c: number) => void;
  readonly wasmworld_launch: (a: number, b: number, c: number, d: number) => void;
  readonly wasmworld_let_roll: (a: number) => void;
  readonly wasmworld_new: () => number;
  readonly wasmworld_place: (a: number, b: number, c: number, d: number) => void;
  readonly wasmworld_pose: (a: number) => number;
  readonly wasmworld_release_hand: (a: number) => void;
  readonly wasmworld_reset: (a: number, b: number, c: number) => void;
  readonly wasmworld_shot_id: (a: number) => number;
  readonly wasmworld_step: (a: number, b: number) => number;
  readonly wasmworld_time: (a: number) => number;
  readonly xg_cancel: (a: number) => void;
  readonly xg_dispose: () => void;
  readonly xg_poll: (a: number) => number;
  readonly xg_run: (a: number, b: number) => number;
  readonly xg_start: (a: number, b: number) => number;
  readonly __wbindgen_export_0: (a: number, b: number) => number;
  readonly __wbindgen_export_1: (a: number, b: number, c: number, d: number) => number;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;
/**
* Instantiates the given `module`, which can either be bytes or
* a precompiled `WebAssembly.Module`.
*
* @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
*
* @returns {InitOutput}
*/
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
* If `module_or_path` is {RequestInfo} or {URL}, makes a request and
* for everything else, calls `WebAssembly.instantiate` directly.
*
* @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
*
* @returns {Promise<InitOutput>}
*/
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
